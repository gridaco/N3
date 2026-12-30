//! Read-only feedback for a host's control mesh. Edges come from its polygon
//! loops. The triangles a host provides for fills can never become edges.
//! Picking and display share the very same projected points and first-hit depths.

mod points;
mod programs;
mod view;
pub use view::{Grid, InspectionView, Shading};

use glam::{DAffine3, UVec2, Vec3};
use std::sync::Arc;
use wgpu::util::DeviceExt;

use super::Renderer;
use crate::gpu::Gpu;
use crate::{Error, Picture, Projection, SceneError};

pub use points::PointMap;
pub(super) use programs::Programs;

const WHAT: &str = "control mesh";
const STORAGE: wgpu::BufferUsages = wgpu::BufferUsages::STORAGE;

/// A host's control mesh and one projection of it. It owns no scene geometry and
/// never changes the picture, sample count or masks.
#[derive(Debug)]
pub struct Inspection {
    gpu: Gpu,
    programs: Arc<Programs>,
    source: wgpu::Buffer,
    projected: wgpu::Buffer,
    edges: wgpu::Buffer,
    selected: wgpu::Buffer,
    filled: wgpu::Buffer,
    count: u32,
    lines: u32,
    triangles: u32,
    view: Option<(u64, DAffine3)>,
    hits: Option<PointMap>,
}

/// How feedback is drawn. Target size and marker size are in physical pixels.
#[derive(Clone, Copy, Debug)]
pub struct InspectionStyle {
    pub size: UVec2,
    pub pixels_per_point: f32,
    pub markers: bool,
    pub edges: bool,
    pub through: bool,
    pub rear_edges: bool,
    pub hover: Option<u32>,
}

fn data<T: bytemuck::Pod>(gpu: &Gpu, values: &[T], usage: wgpu::BufferUsages) -> wgpu::Buffer {
    gpu.device
        .create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some(WHAT),
            contents: bytemuck::cast_slice(values),
            usage,
        })
}

fn room(gpu: &Gpu, len: usize) -> Result<(), Error> {
    if len as u64 > gpu.largest_buffer() {
        return Err(Error::OutOfMemory { what: WHAT });
    }
    Ok(())
}

impl Renderer {
    /// Prepare an overlay on demand. Each face lists the indices of its points
    /// around the perimeter. Leave out a face by passing an empty loop.
    pub fn inspect_mesh(
        &mut self,
        points: &[Vec3],
        faces: &[Vec<u32>],
    ) -> Result<Inspection, Error> {
        if points.is_empty() {
            return Err(SceneError::Empty.into());
        }
        if points.iter().any(|v| !v.is_finite()) {
            return Err(SceneError::NotFinite {
                what: "control points".into(),
            }
            .into());
        }
        let gpu = &self.gpu;
        room(gpu, points.len().saturating_mul(16))?;
        let mut edges = Vec::new();
        for (face, corners) in faces.iter().enumerate() {
            for (&a, &b) in corners.iter().zip(corners.iter().cycle().skip(1)) {
                if a as usize >= points.len() {
                    return Err(SceneError::NoSuchPoint { triangle: face }.into());
                }
                if a != b {
                    edges.push([a.min(b), a.max(b)]);
                }
            }
        }
        edges.sort_unstable();
        edges.dedup();
        room(gpu, std::mem::size_of_val(&edges[..]))?;
        let programs = match &self.inspection {
            Some(programs) => programs.clone(),
            None => {
                let programs = Arc::new(gpu.checked(WHAT, || Programs::new(gpu))?);
                self.inspection = Some(programs.clone());
                programs
            }
        };
        gpu.checked(WHAT, || {
            let lines = edges.len() as u32;
            if edges.is_empty() {
                edges.push([0, 0]);
            }
            let positions: Vec<_> = points.iter().map(|p| p.extend(1.).to_array()).collect();
            let buffer = |size, usage| {
                gpu.device.create_buffer(&wgpu::BufferDescriptor {
                    label: Some(WHAT),
                    size,
                    usage: STORAGE | usage,
                    mapped_at_creation: false,
                })
            };
            Inspection {
                programs,
                gpu: gpu.clone(),
                source: data(gpu, &positions, STORAGE),
                projected: buffer(16 * points.len() as u64, wgpu::BufferUsages::COPY_SRC),
                selected: buffer(4 * points.len() as u64, wgpu::BufferUsages::COPY_DST),
                edges: data(gpu, &edges, STORAGE),
                filled: buffer(4, wgpu::BufferUsages::COPY_DST),
                count: points.len() as u32,
                lines,
                triangles: 0,
                view: None,
                hits: None,
            }
        })
    }
}

/// Shared by all projections. Transforming to eye coordinates in double
/// precision first preserves small details far from the origin.
#[derive(bytemuck::Pod, bytemuck::Zeroable, Clone, Copy)]
#[repr(C)]
struct Project {
    to_eye: [[f32; 4]; 4],
    low: [f32; 2],
    high: [f32; 2],
    size: [u32; 2],
    near: f32,
    far: f32,
    parallel: u32,
    count: u32,
    groups: u32,
    pad: u32,
}

#[derive(bytemuck::Pod, bytemuck::Zeroable, Clone, Copy)]
#[repr(C)]
struct Paint {
    target: [u32; 2],
    size: [u32; 2],
    scale: f32,
    pixel: f32,
    parallel: u32,
    hover: u32,
    through: u32,
    rear_edges: u32,
    pad: [u32; 2],
}

impl Inspection {
    /// Update the point flags and the fill triangles together. A host can
    /// provide its own tessellation, including concave polygons and holes.
    pub fn select(&mut self, selected: &[bool], fill: &[[u32; 3]]) -> Result<(), Error> {
        if selected.len() != self.count as usize {
            return Err(SceneError::WrongCount {
                what: "control point flags".into(),
                expected: self.count as usize,
                found: selected.len(),
            }
            .into());
        }
        if let Some(triangle) = fill.iter().position(|t| t.iter().any(|&i| i >= self.count)) {
            return Err(SceneError::NoSuchPoint { triangle }.into());
        }
        let gpu = &self.gpu;
        let size = std::mem::size_of_val(fill);
        room(gpu, size)?;
        if size as u64 > self.filled.size() {
            self.filled = gpu.checked(WHAT, || {
                data(gpu, fill, STORAGE | wgpu::BufferUsages::COPY_DST)
            })?;
        } else if size != 0 {
            gpu.queue
                .write_buffer(&self.filled, 0, bytemuck::cast_slice(fill));
        }
        self.triangles = fill.len() as u32;
        let bits: Vec<_> = selected.iter().map(|&yes| u32::from(yes)).collect();
        gpu.queue
            .write_buffer(&self.selected, 0, bytemuck::cast_slice(&bits));
        Ok(())
    }

    /// Project points once per pose using the picture's actual visibility.
    /// Repeated calls while only light samples change do no work.
    pub fn project(&mut self, picture: &Picture, to_world: DAffine3) -> Result<(), Error> {
        if !picture.is_from(&self.gpu) {
            return Err(Error::OtherRenderer);
        }
        if picture.samples() == 0 {
            return Err(Error::NotDrawnYet);
        }
        let key = (picture.edition(), to_world);
        if self.view == Some(key) {
            return Ok(());
        }
        let camera = picture.camera();
        let to_eye = (camera.to_world.inverse() * to_world).as_affine3();
        if !to_eye.is_finite() {
            return Err(SceneError::Flattened.into());
        }
        let groups = self.count.div_ceil(64);
        let width = groups.min(
            self.gpu
                .device
                .limits()
                .max_compute_workgroups_per_dimension,
        );
        let row = Project {
            to_eye: glam::Mat4::from(to_eye).to_cols_array_2d(),
            low: camera.window_low.into(),
            high: camera.window_high.into(),
            size: picture.size().into(),
            near: camera.near.max(0.),
            far: camera.far,
            parallel: (camera.projection == Projection::Parallel).into(),
            count: self.count,
            groups: width,
            pad: 0,
        };
        let row = data(&self.gpu, &[row], wgpu::BufferUsages::UNIFORM);
        self.programs.project(
            &self.gpu,
            [&row, &self.source, picture.first_hits(), &self.projected],
            width,
            groups.div_ceil(width),
        )?;
        self.view = Some(key);
        self.hits = None;
        Ok(())
    }

    /// The same point centers that will be painted. Only the first lookup
    /// for each pose reads the card. Pointer motion then uses a spatial index.
    pub fn points(&mut self, picture: &Picture) -> Result<&PointMap, Error> {
        if !self.matches(picture) {
            return Err(Error::NotDrawnYet);
        }
        if self.hits.is_none() {
            let values = self
                .gpu
                .read_part(&self.projected, 0..self.projected.size())?;
            self.hits = Some(PointMap::new(values, picture.size()));
        }
        Ok(self.hits.as_ref().unwrap())
    }

    fn matches(&self, picture: &Picture) -> bool {
        self.view
            .is_some_and(|(edition, _)| edition == picture.edition())
    }

    /// Draw premultiplied feedback to an RGBA8Unorm attachment with load
    /// semantics. Clear to transparent once before drawing the first mesh.
    pub fn paint(&self, picture: &Picture, style: InspectionStyle, pass: &mut wgpu::RenderPass) {
        if !self.matches(picture) || style.size.min_element() == 0 {
            return;
        }
        let camera = picture.camera();
        let pixel = (camera.window_high.x - camera.window_low.x).abs() / picture.size().x as f32;
        let row = Paint {
            target: style.size.into(),
            size: picture.size().into(),
            scale: style.pixels_per_point,
            pixel,
            parallel: (camera.projection == Projection::Parallel).into(),
            hover: style.hover.unwrap_or(u32::MAX),
            through: style.through.into(),
            rear_edges: style.rear_edges.into(),
            pad: [0; 2],
        };
        let row = data(&self.gpu, &[row], wgpu::BufferUsages::UNIFORM);
        let group = |indices| {
            self.programs.bind(
                &self.gpu,
                [
                    &row,
                    &self.projected,
                    picture.first_hits(),
                    &self.selected,
                    indices,
                ],
            )
        };
        if self.triangles > 0 {
            pass.set_pipeline(&self.programs.fill);
            pass.set_bind_group(0, &group(&self.filled), &[]);
            pass.draw(0..self.triangles * 3, 0..1);
        }
        pass.set_bind_group(0, &group(&self.edges), &[]);
        if style.edges {
            pass.set_pipeline(&self.programs.lines);
            pass.draw(0..6, 0..self.lines);
        }
        if style.markers {
            pass.set_pipeline(&self.programs.dots);
            if style.through {
                pass.draw(6..12, 0..self.count);
            }
            pass.draw(0..6, 0..self.count);
        }
    }
}
