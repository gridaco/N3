//! What there is to draw.

mod bounds;
mod geometry;
mod light;
mod shape;
mod slots;
mod tables;

use std::ops::Range;
use std::sync::atomic::{AtomicU64, Ordering};

use glam::{Affine3A, DAffine3, DVec3, Vec3};

use crate::gpu::{Gpu, GrowingBuffer, storage_entries, uniform_entry};
use crate::trace::{Placement, Search, Tracer, rows};
use crate::{Error, SceneError};

pub use bounds::Bounds;
pub(crate) use geometry::{Geometry, Stored};
pub use light::RectangleLight;
#[cfg(test)]
pub(crate) use light::tests::arriving;
pub use shape::{Shape, Values};
pub(crate) use slots::Key;
use slots::Slots;
use tables::{LightRow, MaterialRow, ObjectRow, ShapeRow, SurroundingsRow};

/// The scene's part of every shader. Goes before everything that uses it.
pub(crate) const SHADER: &str = concat!(
    include_str!("../shaders/lights.wgsl"),
    include_str!("../shaders/scene.wgsl"),
    include_str!("../shaders/surface.wgsl"),
);

/// Names a shape. Names stay valid until their thing is removed, and mean nothing to
/// other scenes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ShapeId(Key);

/// Names a material, like [`ShapeId`] names a shape.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct MaterialId(Key);

/// Names a placed object, like [`ShapeId`] names a shape.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ObjectId(pub(crate) Key);

/// Names a light, like [`ShapeId`] names a shape.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct LightId(pub(crate) Key);

/// How a surface takes light in and gives it back. Matte and light gray, unless you say
/// otherwise.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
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

impl Default for BaseColor {
    fn default() -> Self {
        Self::Value(Vec3::splat(0.8))
    }
}

impl Material {
    fn check(&self) -> Result<(), SceneError> {
        match self.base_color {
            BaseColor::Value(color) if !color.is_finite() => Err(SceneError::NotFinite {
                what: "the material's colors",
            }),
            _ => Ok(()),
        }
    }
}

/// A shape placed in the world. Placing one shape many times costs almost nothing.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Object {
    pub shape: ShapeId,
    pub material: MaterialId,
    /// It may turn, stretch and mirror the shape, but not squeeze it flat.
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
/// Everything can be changed at any time, and only what changed is prepared again. Moving
/// an object never touches its shape. Pictures start over when a change can be seen, not
/// when it only prepares something or sets what was already so.
///
/// Places in the world have double precision. The graphics card only has single
/// precision, which is too coarse far from zero: a kilometer away, light would slip
/// through the edges of a room. So the card counts from an origin near the camera.
/// Moving it updates every object. That is why drawing two pictures in turns takes extra
/// time, when their cameras are more than a hundred meters apart and there are many
/// thousand objects.
#[derive(Debug)]
pub struct Scene {
    gpu: Gpu,
    /// Where the card's coordinates start. Unknown until the first camera looks.
    origin: Option<DVec3>,
    tracer: Tracer,
    /// The tracer does not know the latest places of all objects.
    moved: bool,
    geometry: Geometry,
    shapes: Table<Shared<Stored>, ShapeRow>,
    materials: Table<Shared<Material>, MaterialRow>,
    objects: Table<Object, ObjectRow>,
    lights: Slots<RectangleLight>,
    /// One for each light, without gaps, so that the card can pick one by its number.
    light_rows: GrowingBuffer<LightRow>,
    lights_changed: bool,
    sky: Sky,
    surroundings: wgpu::Buffer,
    layout: wgpu::BindGroupLayout,
    /// What the shaders read. Dropped when a change made it wrong.
    bound: Option<Bound>,
    version: u64,
}

/// Something that objects use, and how many do.
#[derive(Debug)]
struct Shared<T> {
    thing: T,
    users: usize,
}

/// How far the camera may move away from the origin before the scene is moved to it.
/// Moving costs an update of every object. At this distance rays start a fifth of a
/// millimeter off the surface they leave, to be sure to be clear of it.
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
            moved: true,
            geometry: Geometry::new(gpu),
            shapes: Table::new(gpu, "shapes"),
            materials: Table::new(gpu, "materials"),
            objects: Table::new(gpu, "objects"),
            lights: Slots::new(),
            light_rows: GrowingBuffer::new(gpu, "lights", wgpu::BufferUsages::empty()),
            lights_changed: true,
            sky: Sky::default(),
            surroundings: gpu.device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("surroundings"),
                size: size_of::<SurroundingsRow>() as u64,
                usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            }),
            layout: layout.clone(),
            bound: None,
            version: new_version(),
        }
    }

    /// Takes a copy of the shape. When this fails, the scene stays as it was.
    pub fn add_shape(&mut self, shape: &Shape) -> Result<ShapeId, Error> {
        let stored = self.store(shape, self.shapes.things.next_index())?;
        self.changed(false);
        Ok(ShapeId(self.shapes.add(Shared::new(stored))))
    }

    /// Changes the shape of every object that has it. When this fails, the scene stays as
    /// it was.
    pub fn set_shape(&mut self, id: ShapeId, shape: &Shape) -> Result<(), Error> {
        if self.shapes.things.get(id.0).is_none() {
            return Err(SceneError::Unknown("shape").into());
        }
        let stored = self.store(shape, id.0.index)?;
        let shared = self.shapes.change(id.0).expect("it was just there");
        let before = std::mem::replace(&mut shared.thing, stored);
        let used = shared.users > 0;
        self.moved |= used;
        self.geometry.remove(before);
        self.changed(used);
        Ok(())
    }

    pub fn remove_shape(&mut self, id: ShapeId) -> Result<(), SceneError> {
        let shape = self.shapes.remove_unused(id.0, "shape")?;
        self.geometry.remove(shape);
        self.tracer.remove_shape(id.0.index);
        self.changed(false);
        Ok(())
    }

    /// Puts a shape on the card, for the place `index` in the table.
    fn store(&mut self, shape: &Shape, index: u32) -> Result<Stored, Error> {
        shape.check()?;
        let stored = self.geometry.add(&self.gpu, shape)?;
        let Shape {
            points, triangles, ..
        } = shape;
        let known = self
            .tracer
            .set_shape(&self.gpu, index, &stored, points, triangles);
        if let Err(error) = known {
            self.geometry.remove(stored);
            return Err(error);
        }
        Ok(stored)
    }

    pub fn add_material(&mut self, material: Material) -> Result<MaterialId, SceneError> {
        material.check()?;
        self.changed(false);
        Ok(MaterialId(self.materials.add(Shared::new(material))))
    }

    /// Changes the material of every object that has it.
    pub fn set_material(&mut self, id: MaterialId, material: Material) -> Result<(), SceneError> {
        let before = *self.material(id).ok_or(SceneError::Unknown("material"))?;
        material.check()?;
        if before != material {
            let shared = self.materials.change(id.0).expect("it was just there");
            shared.thing = material;
            let used = shared.users > 0;
            self.changed(used);
        }
        Ok(())
    }

    pub fn material(&self, id: MaterialId) -> Option<&Material> {
        self.materials.things.get(id.0).map(|shared| &shared.thing)
    }

    pub fn remove_material(&mut self, id: MaterialId) -> Result<(), SceneError> {
        self.materials.remove_unused(id.0, "material")?;
        self.changed(false);
        Ok(())
    }

    pub fn add_object(&mut self, object: Object) -> Result<ObjectId, SceneError> {
        self.check(&object)?;
        self.count_users(&object, 1);
        self.moved = true;
        self.changed(true);
        Ok(ObjectId(self.objects.add(object)))
    }

    /// Moves an object, or gives it another shape or material. It keeps its name.
    pub fn set_object(&mut self, id: ObjectId, object: Object) -> Result<(), SceneError> {
        let before = *self.object(id).ok_or(SceneError::Unknown("object"))?;
        self.check(&object)?;
        if before != object {
            self.count_users(&object, 1);
            self.count_users(&before, -1);
            self.moved |= (before.shape, before.to_world) != (object.shape, object.to_world);
            *self.objects.change(id.0).expect("it was just there") = object;
            self.changed(true);
        }
        Ok(())
    }

    pub fn object(&self, id: ObjectId) -> Option<&Object> {
        self.objects.things.get(id.0)
    }

    pub fn remove_object(&mut self, id: ObjectId) -> Result<(), SceneError> {
        let gone = self.objects.things.remove(id.0);
        let object = gone.ok_or(SceneError::Unknown("object"))?;
        self.count_users(&object, -1);
        self.moved = true;
        self.changed(true);
        Ok(())
    }

    fn check(&self, object: &Object) -> Result<(), SceneError> {
        if self.shapes.things.get(object.shape.0).is_none() {
            return Err(SceneError::Unknown("shape"));
        }
        if self.materials.things.get(object.material.0).is_none() {
            return Err(SceneError::Unknown("material"));
        }
        // In the precision the card works with.
        let volume = object.to_world.matrix3.as_mat3().determinant();
        if !object.to_world.is_finite() || !volume.is_normal() {
            return Err(SceneError::Flattened);
        }
        Ok(())
    }

    fn count_users(&mut self, object: &Object, by: isize) {
        let shape = self.shapes.things.get_mut(object.shape.0);
        let material = self.materials.things.get_mut(object.material.0);
        for users in [
            shape.map(|shared| &mut shared.users),
            material.map(|shared| &mut shared.users),
        ] {
            let users = users.expect("what an object uses stays in the scene");
            *users = users.strict_add_signed(by);
        }
    }

    pub fn add_light(&mut self, light: RectangleLight) -> Result<LightId, SceneError> {
        light.check()?;
        self.lights_changed = true;
        self.changed(true);
        Ok(LightId(self.lights.add(light)))
    }

    pub fn set_light(&mut self, id: LightId, light: RectangleLight) -> Result<(), SceneError> {
        let known = self.lights.get_mut(id.0);
        let known = known.ok_or(SceneError::Unknown("light"))?;
        light.check()?;
        if *known != light {
            *known = light;
            self.lights_changed = true;
            self.changed(true);
        }
        Ok(())
    }

    pub fn light(&self, id: LightId) -> Option<&RectangleLight> {
        self.lights.get(id.0)
    }

    pub fn remove_light(&mut self, id: LightId) -> Result<(), SceneError> {
        let gone = self.lights.remove(id.0);
        gone.ok_or(SceneError::Unknown("light"))?;
        self.lights_changed = true;
        self.changed(true);
        Ok(())
    }

    /// Without one it is black.
    pub fn set_sky(&mut self, sky: Sky) -> Result<(), SceneError> {
        if !sky.light.is_finite() || !sky.backdrop.is_finite() {
            return Err(SceneError::NotFinite {
                what: "the colors of the sky",
            });
        }
        if self.sky != sky {
            self.sky = sky;
            self.changed(true);
        }
        Ok(())
    }

    /// Different after every change that can be seen, and in every scene. So pictures
    /// know when to start over.
    pub(crate) fn version(&self) -> u64 {
        self.version
    }

    /// Things can be prepared unseen, as long as no object uses them.
    fn changed(&mut self, seen: bool) {
        if seen {
            self.version = new_version();
        }
        self.bound = None;
    }

    /// Brings the graphics card's copy up to date, for a camera at `eye`.
    pub(crate) fn bind(&mut self, eye: DVec3) -> Result<Bound, Error> {
        let origin = match self.origin {
            Some(origin) if origin.distance(eye) <= FARTHEST_ORIGIN => origin,
            _ => {
                self.origin = Some(eye);
                self.objects.all_changed();
                self.moved = true;
                self.lights_changed = true;
                self.bound = None;
                eye
            }
        };
        if let Some(bound) = &self.bound {
            return Ok(bound.clone());
        }
        let gpu = &self.gpu;
        let to_world = |object: &Object| {
            let mut moved = object.to_world;
            moved.translation -= origin;
            Affine3A::from(moved.as_affine3())
        };
        if self.moved {
            let place = |(key, object): (Key, &Object)| Placement {
                object: key.index,
                shape: object.shape.0.index,
                to_world: to_world(object),
            };
            let placed: Vec<Placement> = self.objects.things.iter().map(place).collect();
            self.tracer.place(gpu, &self.geometry, &placed)?;
            self.moved = false;
        }
        self.shapes.upload(gpu, |_, shape| shape.thing.row)?;
        self.materials
            .upload(gpu, |_, material| MaterialRow::new(&material.thing))?;
        self.objects.upload(gpu, |key, object| {
            let to_world = to_world(object);
            ObjectRow {
                to_world: rows(&to_world),
                shape: object.shape.0.index,
                material: object.material.0.index,
                serial: key.serial,
                padding: 0,
            }
        })?;
        if self.lights_changed {
            let lights = self.lights.iter();
            let rows: Vec<_> = lights
                .map(|(key, light)| LightRow::new(key, light, origin))
                .collect();
            self.light_rows.replace(gpu, &rows)?;
            self.lights_changed = false;
        }
        let surroundings = SurroundingsRow {
            sky: self.sky.light.into(),
            light_count: self.lights.len() as u32,
            backdrop: self.sky.backdrop.into(),
            padding: 0,
        };
        gpu.queue
            .write_buffer(&self.surroundings, 0, bytemuck::bytes_of(&surroundings));
        let buffers = [
            self.geometry.points.buffer(),
            self.geometry.triangles.buffer(),
            self.geometry.words.buffer(),
            self.shapes.rows.buffer(),
            self.objects.rows.buffer(),
            self.materials.rows.buffer(),
            self.light_rows.buffer(),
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

/// A number no scene had before.
fn new_version() -> u64 {
    static LAST: AtomicU64 = AtomicU64::new(0);
    LAST.fetch_add(1, Ordering::Relaxed)
}

/// The bind group layout every scene shares.
pub(crate) fn layout(gpu: &Gpu) -> wgpu::BindGroupLayout {
    let mut entries = storage_entries(0..7, true);
    entries.push(uniform_entry(7));
    gpu.device
        .create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("scene"),
            entries: &entries,
        })
}

/// Things of one kind, and a row for each on the graphics card. The row has the index of
/// the thing's name.
#[derive(Debug)]
struct Table<T, Row> {
    things: Slots<T>,
    rows: GrowingBuffer<Row>,
    /// From the first row that is out of date to the last one.
    changed: Range<usize>,
}

impl<T, Row: bytemuck::NoUninit + bytemuck::Zeroable> Table<T, Row> {
    fn new(gpu: &Gpu, label: &'static str) -> Self {
        Self {
            things: Slots::new(),
            rows: GrowingBuffer::new(gpu, label, wgpu::BufferUsages::empty()),
            changed: 0..0,
        }
    }

    fn add(&mut self, thing: T) -> Key {
        let key = self.things.add(thing);
        self.has_changed(key);
        key
    }

    /// Something to write a change into.
    fn change(&mut self, key: Key) -> Option<&mut T> {
        self.things.get(key)?;
        self.has_changed(key);
        self.things.get_mut(key)
    }

    fn has_changed(&mut self, key: Key) {
        let index = key.index as usize;
        self.changed = if self.changed.is_empty() {
            index..index + 1
        } else {
            self.changed.start.min(index)..self.changed.end.max(index + 1)
        };
    }

    fn all_changed(&mut self) {
        self.changed = 0..self.things.places();
    }

    fn upload(&mut self, gpu: &Gpu, row: impl Fn(Key, &T) -> Row) -> Result<(), Error> {
        if self.changed.is_empty() {
            return Ok(());
        }
        self.rows.resize(gpu, self.things.places())?;
        // Nobody asks for the rows of empty places.
        let row = |index| {
            self.things
                .at(index)
                .map_or(Row::zeroed(), |(key, thing)| row(key, thing))
        };
        let rows: Vec<Row> = self.changed.clone().map(row).collect();
        self.rows.write(gpu, self.changed.start, &rows);
        self.changed = 0..0;
        Ok(())
    }
}

impl<T> Shared<T> {
    fn new(thing: T) -> Self {
        Self { thing, users: 0 }
    }
}

impl<T, Row> Table<Shared<T>, Row> {
    /// `what` completes the sentences "no such ..." and "objects still use the ...".
    fn remove_unused(&mut self, key: Key, what: &'static str) -> Result<T, SceneError> {
        match self.things.get(key) {
            None => Err(SceneError::Unknown(what)),
            Some(shared) if shared.users > 0 => Err(SceneError::InUse(what)),
            Some(_) => {
                let gone = self.things.remove(key).expect("it was just there");
                Ok(gone.thing)
            }
        }
    }
}

#[cfg(test)]
mod tests;
