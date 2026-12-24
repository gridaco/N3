//! What there is to draw.

mod geometry;
mod light;
mod shape;
mod tables;

use glam::{Affine3A, DAffine3, DVec3, Vec3};

use crate::gpu::{Gpu, GrowingBuffer, storage_entries};
use crate::trace::{Placement, Search, Tracer, rows};
use crate::{Error, SceneError};

pub(crate) use geometry::{Geometry, ShapeRange};
pub use light::RectangleLight;
#[cfg(test)]
pub(crate) use light::tests::arriving;
pub use shape::{Shape, Values};
use tables::{AttributeRow, LightRow, MaterialRow, ObjectRow, ShapeRow, SurroundingsRow};

/// The scene's part of every shader. Goes before everything that uses it.
pub(crate) const SHADER: &str = concat!(
    include_str!("../shaders/lights.wgsl"),
    include_str!("../shaders/scene.wgsl"),
    include_str!("../shaders/surface.wgsl"),
);

/// Names a shape in the scene that gave it out.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ShapeId(u32);

/// Names a material in the scene that gave it out.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct MaterialId(u32);

/// Names a placed object in the scene that gave it out. [`crate::FirstHit`] reports it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ObjectId(pub(crate) u32);

impl ObjectId {
    /// Counts objects from zero in the order they were added.
    pub fn index(self) -> usize {
        self.0 as usize
    }
}

/// How a surface takes light in and gives it back.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Material {
    pub base_color: BaseColor,
}

/// The share of light a matte surface sends back, for red, green and blue.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum BaseColor {
    Value(Vec3),
    /// The color that came with the shape, or white.
    Shape,
}

/// A shape placed in the world. Placing one shape many times costs almost nothing.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Object {
    pub shape: ShapeId,
    pub material: MaterialId,
    /// A mirrored copy keeps its outside outside.
    pub to_world: DAffine3,
}

/// What there is where nothing else is. The same in every direction.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Sky {
    /// What it gives to surfaces.
    pub light: Vec3,
    /// What the camera sees there.
    pub backdrop: Vec3,
}

impl Sky {
    /// A sky that looks as bright as it is.
    pub fn even(radiance: Vec3) -> Self {
        Self {
            light: radiance,
            backdrop: radiance,
        }
    }
}

/// Everything there is to draw, kept on the graphics card.
///
/// Lengths are meters, coordinates are right-handed and Y is up. Colors are linear with
/// Rec. 709 primaries, and light is measured in nits.
///
/// Places in the world have double precision. The graphics card only has single
/// precision, which is too coarse far from zero: a kilometer away, light would slip
/// through the edges of a room. So the card counts from an origin near the camera.
#[derive(Debug)]
pub struct Scene {
    gpu: Gpu,
    /// Where the card's coordinates start. Unknown until the first camera looks.
    origin: Option<DVec3>,
    tracer: Tracer,
    geometry: Geometry,
    shapes: GrowingBuffer<ShapeRow>,
    materials: Table<Material, MaterialRow>,
    objects: Table<Object, ObjectRow>,
    lights: Table<RectangleLight, LightRow>,
    sky: Sky,
    surroundings: wgpu::Buffer,
    layout: wgpu::BindGroupLayout,
    /// What the shaders read. Dropped when a change made it wrong.
    bound: Option<Bound>,
    version: u64,
}

/// How far the camera may move away from the origin before the scene is moved to it.
/// Moving costs an update of every object, and at this distance the card still tells
/// apart places a hundredth of a millimeter from each other.
const FARTHEST_ORIGIN: f64 = 100.0;

/// The scene as the shaders see it.
#[derive(Debug, Clone)]
pub(crate) struct Bound {
    /// Where the shaders' coordinates start.
    pub origin: DVec3,
    pub search: wgpu::BindGroup,
    pub tables: wgpu::BindGroup,
}

impl Scene {
    pub(crate) fn new(gpu: &Gpu, search: &Search, layout: &wgpu::BindGroupLayout) -> Self {
        Self {
            gpu: gpu.clone(),
            origin: None,
            tracer: Tracer::new(gpu, search),
            geometry: Geometry::new(gpu),
            shapes: GrowingBuffer::new(gpu, "shapes", wgpu::BufferUsages::empty()),
            materials: Table::new(gpu, "materials"),
            objects: Table::new(gpu, "objects"),
            lights: Table::new(gpu, "lights"),
            sky: Sky::default(),
            surroundings: gpu.device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("surroundings"),
                size: size_of::<SurroundingsRow>() as u64,
                usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            }),
            layout: layout.clone(),
            bound: None,
            version: 0,
        }
    }

    /// Takes a copy of the shape. When this fails, the scene stays as it was.
    pub fn add_shape(&mut self, shape: &Shape) -> Result<ShapeId, Error> {
        shape.check()?;
        let gpu = &self.gpu;
        let range = self.geometry.add(gpu, shape.points, shape.triangles)?;
        let words = &mut self.geometry.words;
        let normals = match &shape.normals {
            Some(values) => {
                let packed = values.as_slice().iter().map(|n| tables::pack_direction(*n));
                let first = words.extend(gpu, &packed.collect::<Vec<u32>>())?;
                AttributeRow::new(first, values)
            }
            None => AttributeRow::NONE,
        };
        let colors = match &shape.colors {
            Some(values) => {
                let first = words.extend(gpu, bytemuck::cast_slice(values.as_slice()))?;
                AttributeRow::new(first, values)
            }
            None => AttributeRow::NONE,
        };
        let row = ShapeRow {
            first_point: range.first_point,
            first_triangle: range.first_triangle,
            normals,
            colors,
            padding: [0; 2],
        };
        // Both count shapes, so either both take this one or neither does.
        self.shapes.reserve(gpu, 1)?;
        self.tracer
            .add_shape(gpu, range, shape.points, shape.triangles)?;
        let index = self.shapes.extend(gpu, &[row])?;
        self.changed();
        Ok(ShapeId(index as u32))
    }

    pub fn add_material(&mut self, material: Material) -> MaterialId {
        self.changed();
        MaterialId(self.materials.push(material))
    }

    pub fn add_object(&mut self, object: Object) -> Result<ObjectId, SceneError> {
        // In the precision the card works with.
        let volume = object.to_world.matrix3.as_mat3().determinant();
        if !object.to_world.is_finite() || !volume.is_normal() {
            return Err(SceneError::Flattened);
        }
        self.changed();
        Ok(ObjectId(self.objects.push(object)))
    }

    pub fn add_light(&mut self, light: RectangleLight) -> Result<(), SceneError> {
        light.check()?;
        self.changed();
        self.lights.push(light);
        Ok(())
    }

    /// Without one it is black.
    pub fn set_sky(&mut self, sky: Sky) {
        self.changed();
        self.sky = sky;
    }

    /// Different after every change, so pictures know when to start over.
    pub(crate) fn version(&self) -> u64 {
        self.version
    }

    fn changed(&mut self) {
        self.version += 1;
        self.bound = None;
    }

    /// Brings the graphics card's copy up to date, for a camera at `eye`.
    pub(crate) fn bind(&mut self, eye: DVec3) -> Result<Bound, Error> {
        let origin = match self.origin {
            Some(origin) if origin.distance(eye) <= FARTHEST_ORIGIN => origin,
            _ => {
                self.origin = Some(eye);
                self.objects.stale = true;
                self.lights.stale = true;
                self.bound = None;
                eye
            }
        };
        if let Some(bound) = &self.bound {
            return Ok(bound.clone());
        }
        let gpu = &self.gpu;
        self.materials.upload(gpu, MaterialRow::new)?;
        self.lights
            .upload(gpu, |light| LightRow::new(light, origin))?;
        let to_world = |object: &Object| {
            let mut moved = object.to_world;
            moved.translation -= origin;
            Affine3A::from(moved.as_affine3())
        };
        if self.objects.stale {
            let place = |object: &Object| Placement {
                shape: object.shape.0 as usize,
                to_world: to_world(object),
            };
            let placed: Vec<Placement> = self.objects.items.iter().map(place).collect();
            self.tracer.place(gpu, &self.geometry, &placed)?;
        }
        self.objects.upload(gpu, |object| {
            let to_world = to_world(object);
            ObjectRow {
                to_world: rows(&to_world),
                shape: object.shape.0,
                material: object.material.0,
                handedness: to_world.matrix3.determinant().signum(),
                padding: 0,
            }
        })?;
        let surroundings = SurroundingsRow {
            sky: self.sky.light.into(),
            light_count: self.lights.items.len() as u32,
            backdrop: self.sky.backdrop.into(),
            padding: 0,
        };
        gpu.queue
            .write_buffer(&self.surroundings, 0, bytemuck::bytes_of(&surroundings));
        let buffers = [
            self.geometry.points.buffer(),
            self.geometry.triangles.buffer(),
            self.geometry.words.buffer(),
            self.shapes.buffer(),
            self.objects.rows.buffer(),
            self.materials.rows.buffer(),
            self.lights.rows.buffer(),
            &self.surroundings,
        ];
        let bound = Bound {
            origin,
            search: self.tracer.bind_group(gpu),
            tables: gpu.bind_group("scene", &self.layout, &buffers),
        };
        self.bound = Some(bound.clone());
        Ok(bound)
    }

    /// Finishes [`Self::bind`]. The next pass in `encoder` has to be one that searches.
    pub(crate) fn record_changes(&mut self, encoder: &mut wgpu::CommandEncoder) {
        self.tracer.record_changes(encoder);
    }
}

/// The bind group layout every scene shares.
pub(crate) fn layout(gpu: &Gpu) -> wgpu::BindGroupLayout {
    let mut entries = storage_entries(0..7, true);
    entries.push(wgpu::BindGroupLayoutEntry {
        binding: 7,
        visibility: wgpu::ShaderStages::COMPUTE,
        ty: wgpu::BindingType::Buffer {
            ty: wgpu::BufferBindingType::Uniform,
            has_dynamic_offset: false,
            min_binding_size: None,
        },
        count: None,
    });
    gpu.device
        .create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("scene"),
            entries: &entries,
        })
}

/// Things of one kind, and their rows on the graphics card.
#[derive(Debug)]
struct Table<T, Row> {
    items: Vec<T>,
    rows: GrowingBuffer<Row>,
    stale: bool,
}

impl<T, Row: bytemuck::NoUninit> Table<T, Row> {
    fn new(gpu: &Gpu, label: &'static str) -> Self {
        Self {
            items: Vec::new(),
            rows: GrowingBuffer::new(gpu, label, wgpu::BufferUsages::empty()),
            stale: true,
        }
    }

    fn push(&mut self, item: T) -> u32 {
        self.items.push(item);
        self.stale = true;
        self.items.len() as u32 - 1
    }

    fn upload(&mut self, gpu: &Gpu, row: impl Fn(&T) -> Row) -> Result<(), Error> {
        if self.stale {
            let rows: Vec<Row> = self.items.iter().map(row).collect();
            self.rows.replace(gpu, &rows)?;
            self.stale = false;
        }
        Ok(())
    }
}
