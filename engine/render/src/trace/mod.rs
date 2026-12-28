//! Ray search: what does a ray meet first, and is anything in its way?
//!
//! There are two ways to answer, with the same shader functions: ordinary shader code, and the
//! graphics card's ray hardware. `closest_hit` and `any_hit` answer for a single ray. Whoever has
//! many calls `begin_walk` and `walk_on`, and can go on with the next ray as soon as one is done.

mod forks;
mod hardware;
mod object_trees;
mod software;
mod tree;

use glam::{Affine3A, Mat4, Vec3};

use crate::Error;
use crate::gpu::Gpu;
use crate::scene::{Geometry, Stored};

pub(crate) use tree::{Below, Cuboid, Tree};

/// Shader types both searches share. Goes before [`Search::shader`].
pub(crate) const RAY_SHADER: &str = concat!(
    include_str!("../shaders/ray.wgsl"),
    include_str!("../shaders/roles.wgsl"),
);

/// Goes with every search, unless the program knows about holes itself.
pub(crate) const WHOLE_SHADER: &str = include_str!("../shaders/whole.wgsl");

/// How the renderer looks for what a ray meets.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum RaySearch {
    /// A search written in ordinary shader code. Works everywhere.
    #[default]
    Software,
    /// The graphics card's ray hardware. Needs a device with
    /// [`wgpu::Features::EXPERIMENTAL_RAY_QUERY`].
    ///
    /// Not safe yet. It should be faster, but in December 2026 it hung an
    /// M4 Pro under macOS 26.6, which disturbs every program on the computer, and the
    /// cause is not known.
    ///
    /// It also does less than the other one: pictures still show what they should
    /// [leave out](crate::Picture::leave_out). And nobody has seen yet whether it finds things in the
    /// same place in the right [order](crate::Role::order). That is only written down.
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
            RaySearch::Software => (
                "",
                concat!(
                    include_str!("../shaders/trace.wgsl"),
                    include_str!("../shaders/places.wgsl"),
                    include_str!("../shaders/round_curves.wgsl"),
                    include_str!("../shaders/trace_software.wgsl")
                ),
            ),
            RaySearch::Hardware => (
                "enable wgpu_ray_query;",
                concat!(
                    include_str!("../shaders/trace.wgsl"),
                    include_str!("../shaders/places.wgsl"),
                    include_str!("../shaders/trace_hardware.wgsl")
                ),
            ),
        }
    }
}

/// Where the objects of a scene are.
pub(crate) struct Placements<'a> {
    /// All objects have smaller numbers. Hits report these.
    pub end: u32,
    /// `None` when no object has this number.
    pub at: &'a (dyn Fn(u32) -> Option<Placement> + Sync),
}

impl Placements<'_> {
    fn all(&self) -> impl Iterator<Item = (u32, Placement)> {
        (0..self.end).filter_map(|number| Some((number, (self.at)(number)?)))
    }
}

/// A shape placed in the world.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Placement {
    /// The index the shape was given.
    pub shape: u32,
    pub to_world: Affine3A,
    /// Who sees it, and what it is in front of. `roles.wgsl` knows what the bits mean.
    pub role: u32,
}

/// Holds the search structures for all shapes and all placed objects.
#[derive(Debug)]
pub(crate) enum Tracer {
    Software(Box<software::Software>),
    Hardware(hardware::Hardware),
}

impl Tracer {
    pub fn new(gpu: &Gpu, search: &Search) -> Self {
        match search.how {
            RaySearch::Software => {
                Self::Software(Box::new(software::Software::new(gpu, search.layout())))
            }
            RaySearch::Hardware => Self::Hardware(hardware::Hardware::new(gpu, search.layout())),
        }
    }

    /// Prepares a shape for searching, and forgets what was at this index before. Needed
    /// once, however often the shape is placed. When it fails, nothing has changed.
    pub fn set_shape(
        &mut self,
        gpu: &Gpu,
        index: u32,
        stored: &Stored,
        points: &[Vec3],
        triangles: &[[u32; 3]],
    ) -> Result<(), Error> {
        match self {
            Self::Software(tracer) => tracer.set_shape(gpu, index, points, triangles),
            Self::Hardware(tracer) => tracer.set_shape(gpu, index, stored),
        }
    }

    pub fn set_curves(
        &mut self,
        gpu: &Gpu,
        index: u32,
        stored: &Stored,
        curves: &crate::Curves,
    ) -> Result<(), Error> {
        match self {
            Self::Software(tracer) => {
                tracer.set_curves(gpu, index, stored.points.start as u32, curves)
            }
            Self::Hardware(_) => Err(crate::SceneError::OutOfRange {
                what: "the search for round curves",
                allowed: "the software search",
            }
            .into()),
        }
    }

    /// Nothing may be placed with it any more.
    pub fn remove_shape(&mut self, index: u32) {
        match self {
            Self::Software(tracer) => tracer.remove_shape(index),
            Self::Hardware(tracer) => tracer.remove_shape(index),
        }
    }

    /// Prepares all shapes once more, the next time that something is placed. For when the card
    /// may have done it without the right points.
    pub fn prepare_again(&mut self) {
        match self {
            // The processor has prepared them, and what it wrote is written again.
            Self::Software(_) => {}
            Self::Hardware(tracer) => tracer.build_again(),
        }
    }

    /// Follows what has changed since the last time: shapes, and the placements of these objects.
    /// Each is named once, and `None` stands for all of them.
    pub fn place(
        &mut self,
        gpu: &Gpu,
        geometry: &Geometry,
        objects: &Placements,
        changed: Option<&[u32]>,
    ) -> Result<(), Error> {
        match self {
            Self::Software(tracer) => tracer.place(gpu, objects, changed),
            Self::Hardware(tracer) => tracer.place(gpu, geometry, objects, changed),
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

    /// Changes with every [`Self::set_shape`] and [`Self::place`].
    pub fn bind_group(&self, gpu: &Gpu) -> wgpu::BindGroup {
        match self {
            Self::Software(tracer) => tracer.bind_group(gpu),
            Self::Hardware(tracer) => tracer.bind_group(gpu),
        }
    }
}

/// Puts `item` at a place in the list, which grows when it has to. Returns what was there.
fn put<T>(list: &mut Vec<Option<T>>, index: u32, item: T) -> Option<T> {
    let index = index as usize;
    if index >= list.len() {
        list.resize_with(index + 1, || None);
    }
    list[index].replace(item)
}

/// The first three rows of a transform's matrix.
pub(crate) fn rows(transform: &Affine3A) -> [f32; 12] {
    let [x, y, z, _] = Mat4::from(*transform).transpose().to_cols_array_2d();
    bytemuck::cast([x, y, z])
}

#[cfg(test)]
mod tests;
