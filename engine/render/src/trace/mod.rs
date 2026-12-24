//! Ray search: what does a ray meet first, and is anything in its way?
//!
//! There are two ways to answer, with the same shader functions `closest_hit` and
//! `any_hit`: ordinary shader code, and the graphics card's ray hardware.

mod hardware;
mod software;

use glam::{Affine3A, Mat4, Vec3};

use crate::Error;
use crate::gpu::Gpu;
use crate::scene::{Geometry, ShapeRange};

/// Shader types both searches share. Goes before [`Search::shader`].
pub(crate) const RAY_SHADER: &str = include_str!("../shaders/ray.wgsl");

/// How the renderer looks for what a ray meets.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum RaySearch {
    /// A search written in ordinary shader code. Works everywhere.
    #[default]
    Software,
    /// The graphics card's ray hardware. Needs a device with
    /// [`wgpu::Features::EXPERIMENTAL_RAY_QUERY`].
    ///
    /// Not safe yet. It should be several times faster, but in December 2026 it hung an
    /// M4 Pro under macOS 26.6, which disturbs every program on the computer, and the
    /// cause is not known.
    Hardware,
}

/// The way of searching that all scenes of one renderer share.
#[derive(Debug)]
pub(crate) struct Search {
    how: RaySearch,
    layout: wgpu::BindGroupLayout,
}

impl Search {
    pub fn new(gpu: &Gpu, how: RaySearch) -> Self {
        Self {
            how,
            layout: match how {
                RaySearch::Software => software::layout(gpu),
                RaySearch::Hardware => hardware::layout(gpu),
            },
        }
    }

    pub fn layout(&self) -> &wgpu::BindGroupLayout {
        &self.layout
    }

    /// What goes at the very top of a module, and the search functions themselves.
    pub fn shader(&self) -> (&'static str, &'static str) {
        match self.how {
            RaySearch::Software => ("", include_str!("../shaders/trace_software.wgsl")),
            RaySearch::Hardware => (
                "enable wgpu_ray_query;",
                include_str!("../shaders/trace_hardware.wgsl"),
            ),
        }
    }
}

/// A shape placed in the world.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Placement {
    /// Counted in the order shapes were added.
    pub shape: usize,
    pub to_world: Affine3A,
}

/// Holds the search structures for all shapes and all placed objects.
#[derive(Debug)]
pub(crate) enum Tracer {
    Software(software::Software),
    Hardware(hardware::Hardware),
}

impl Tracer {
    pub fn new(gpu: &Gpu, search: &Search) -> Self {
        match search.how {
            RaySearch::Software => Self::Software(software::Software::new(gpu, search.layout())),
            RaySearch::Hardware => Self::Hardware(hardware::Hardware::new(gpu, search.layout())),
        }
    }

    /// Prepares a shape for searching. Needed once, however often it is placed. When
    /// that fails, the shape does not count.
    pub fn add_shape(
        &mut self,
        gpu: &Gpu,
        range: ShapeRange,
        points: &[Vec3],
        triangles: &[[u32; 3]],
    ) -> Result<(), Error> {
        match self {
            Self::Software(tracer) => tracer.add_shape(gpu, points, triangles),
            Self::Hardware(tracer) => tracer.add_shape(gpu, range),
        }
    }

    /// Replaces all placed objects. Hits count objects in this order.
    pub fn place(
        &mut self,
        gpu: &Gpu,
        geometry: &Geometry,
        objects: &[Placement],
    ) -> Result<(), Error> {
        match self {
            Self::Software(tracer) => tracer.place(gpu, objects),
            Self::Hardware(tracer) => tracer.place(gpu, geometry, objects),
        }
    }

    /// Brings the search structures up to date. The next pass in `encoder` has to be one
    /// that searches.
    pub fn record_changes(&mut self, encoder: &mut wgpu::CommandEncoder) {
        match self {
            Self::Software(_) => {}
            Self::Hardware(tracer) => tracer.record_changes(encoder),
        }
    }

    /// Changes with every [`Self::add_shape`] and [`Self::place`].
    pub fn bind_group(&self, gpu: &Gpu) -> wgpu::BindGroup {
        match self {
            Self::Software(tracer) => tracer.bind_group(gpu),
            Self::Hardware(tracer) => tracer.bind_group(gpu),
        }
    }
}

/// The first three rows of a transform's matrix.
pub(crate) fn rows(transform: &Affine3A) -> [f32; 12] {
    let [x, y, z, _] = Mat4::from(*transform).transpose().to_cols_array_2d();
    bytemuck::cast([x, y, z])
}

#[cfg(test)]
mod tests;
