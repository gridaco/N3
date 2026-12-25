use std::ops::Range;

use glam::Vec3;

use crate::Error;
use crate::gpu::{Gpu, GrowingBuffer, Pool, storage_entries};

use super::forks::{Fork, Forks, MOST_PLACES};
use super::tree::Cuboid;
use super::{Placement, put, rows};

/// Ray search in ordinary shader code. The processor builds the box trees, and
/// `trace_software.wgsl` walks them.
#[derive(Debug)]
pub(crate) struct Software {
    layout: wgpu::BindGroupLayout,
    shapes: Vec<Option<Shape>>,
    /// All trees. Every search begins at the first fork, so that is a copy of where the tree over
    /// the objects begins, wherever the rest of it is.
    forks: Pool<Fork>,
    object_tree: Range<usize>,
    placed: GrowingBuffer<PlacedShape>,
    leaf_triangles: Pool<LeafTriangle>,
}

#[derive(Debug)]
struct Shape {
    bounds: Cuboid,
    /// Its tree, which starts with the root.
    forks: Range<usize>,
    triangles: Range<usize>,
    /// See [`Forks::most_waiting`].
    most_waiting: u32,
}

/// Matches `PlacedShape` in `trace_software.wgsl`.
#[derive(Debug, Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
#[repr(C)]
struct PlacedShape {
    to_shape: [f32; 12],
    object: u32,
    root: u32,
    role: u32,
    place: u32,
}

/// Matches `LeafTriangle` in `trace_software.wgsl`.
#[derive(Debug, Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
#[repr(C)]
struct LeafTriangle {
    a: [f32; 3],
    index: u32,
    b: [f32; 3],
    padding_b: u32,
    c: [f32; 3],
    padding_c: u32,
}

/// Matches `STACK` in `trace_software.wgsl`: so many branches can wait for a ray, in the tree over
/// the objects and in that of a shape together.
const STACK: u32 = 160;
/// What is left when the shapes take as much as they may. It is always enough: with even trees,
/// [`MOST_PLACES`] objects need no more.
const LEFT_FOR_OBJECTS: u32 = 42;

/// Matches `LEAF` in `trace_software.wgsl`. With more, trees are a little smaller, but a ray has to
/// look at many triangles for nothing.
const TRIANGLES_PER_LEAF: u32 = 2;

/// More than a branch can name.
const TOO_MANY: Error = Error::OutOfMemory { what: "box trees" };

impl Software {
    pub fn new(gpu: &Gpu, layout: &wgpu::BindGroupLayout) -> Self {
        let none = wgpu::BufferUsages::empty();
        let mut forks = Pool::new(gpu, "box trees", none);
        let nothing = Forks::over_objects(&[], 0);
        let first = forks.add(gpu, &nothing.list);
        first.expect("there is room for a few");
        Self {
            layout: layout.clone(),
            shapes: Vec::new(),
            forks,
            object_tree: 0..0,
            placed: GrowingBuffer::new(gpu, "placed shapes", none),
            leaf_triangles: Pool::new(gpu, "leaf triangles", none),
        }
    }

    pub fn set_shape(
        &mut self,
        gpu: &Gpu,
        index: u32,
        points: &[Vec3],
        triangles: &[[u32; 3]],
    ) -> Result<(), Error> {
        if triangles.len() > MOST_PLACES {
            return Err(TOO_MANY);
        }
        let corners = |t: &[u32; 3]| t.map(|corner| points[corner as usize]);
        let bounds: Vec<Cuboid> = triangles
            .iter()
            .map(|t| Cuboid::around(corners(t).map(Into::into)))
            .collect();
        let tree = Forks::over_triangles(&bounds, TRIANGLES_PER_LEAF, STACK - LEFT_FOR_OBJECTS);
        let in_leaf_order: Vec<LeafTriangle> = tree
            .order
            .iter()
            .map(|&index| {
                let [a, b, c] = corners(&triangles[index as usize]).map(Into::into);
                LeafTriangle {
                    a,
                    index,
                    b,
                    padding_b: 0,
                    c,
                    padding_c: 0,
                }
            })
            .collect();
        let triangles = self.leaf_triangles.add(gpu, &in_leaf_order)?;
        let forks = match self.add_tree(gpu, &tree, triangles.start) {
            Ok(forks) => forks,
            Err(error) => {
                self.leaf_triangles.remove(triangles);
                return Err(error);
            }
        };
        let shape = Shape {
            bounds: tree.bounds,
            forks,
            triangles,
            most_waiting: tree.most_waiting(),
        };
        if let Some(before) = put(&mut self.shapes, index, shape) {
            self.forget(before);
        }
        Ok(())
    }

    /// For items that start at this place in their list.
    fn add_tree(
        &mut self,
        gpu: &Gpu,
        tree: &Forks,
        first_item: usize,
    ) -> Result<Range<usize>, Error> {
        let forks = self.forks.make_room(gpu, tree.list.len())?;
        if forks.end.max(first_item + tree.order.len()) > MOST_PLACES {
            self.forks.remove(forks);
            return Err(TOO_MANY);
        }
        let list = tree.placed(forks.start, first_item);
        self.forks.write(gpu, forks.start, &list);
        Ok(forks)
    }

    pub fn remove_shape(&mut self, index: u32) {
        if let Some(shape) = self.shapes[index as usize].take() {
            self.forget(shape);
        }
    }

    fn forget(&mut self, shape: Shape) {
        self.forks.remove(shape.forks);
        self.leaf_triangles.remove(shape.triangles);
    }

    fn shape(&self, index: u32) -> &Shape {
        let shape = &self.shapes[index as usize];
        shape.as_ref().expect("placed shapes are not removed")
    }

    pub fn place(&mut self, gpu: &Gpu, objects: &[Placement]) -> Result<(), Error> {
        if objects.len() > MOST_PLACES {
            return Err(TOO_MANY);
        }
        let shapes = objects.iter().map(|object| self.shape(object.shape));
        let taken = shapes.clone().map(|shape| shape.most_waiting).max();
        let bounds: Vec<Cuboid> = (objects.iter().zip(shapes))
            .map(|(object, shape)| shape.bounds.placed(&object.to_world))
            .collect();
        let tree = Forks::over_objects(&bounds, STACK - taken.unwrap_or(0));
        let mut in_leaf_order: Vec<PlacedShape> = tree
            .order
            .iter()
            .map(|&index| {
                let object = &objects[index as usize];
                PlacedShape {
                    to_shape: rows(&object.to_world.inverse()),
                    object: object.object,
                    root: self.shape(object.shape).forks.start as u32,
                    role: object.role,
                    place: 0,
                }
            })
            .collect();
        let numbers = in_leaf_order.iter().map(|row| row.object as usize);
        let numbers: Vec<usize> = numbers.collect();
        let rows = numbers.iter().max().map_or(0, |largest| largest + 1);
        in_leaf_order.resize(rows, bytemuck::Zeroable::zeroed());
        for (place, number) in numbers.into_iter().enumerate() {
            in_leaf_order[number].place = place as u32;
        }
        self.forks.remove(std::mem::take(&mut self.object_tree));
        self.object_tree = self.add_tree(gpu, &tree, 0)?;
        let root = &tree.placed(self.object_tree.start, 0)[..1];
        self.forks.write(gpu, 0, root);
        self.placed.replace(gpu, &in_leaf_order)
    }

    pub fn bind_group(&self, gpu: &Gpu) -> wgpu::BindGroup {
        let buffers = [
            self.forks.buffer(),
            self.placed.buffer(),
            self.leaf_triangles.buffer(),
        ];
        gpu.bind_group("ray search", &self.layout, &buffers)
    }
}

pub(super) fn layout(gpu: &Gpu) -> wgpu::BindGroupLayout {
    gpu.device
        .create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("ray search"),
            entries: &storage_entries(0..3, true),
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// If they were not, rays would write behind the end of their list, or leave out triangles.
    /// That shows only in huge scenes.
    #[test]
    fn limits_are_the_same_on_the_card() {
        let shader = include_str!("../shaders/trace_software.wgsl");
        for line in [
            format!("const STACK = {STACK}u;"),
            format!("const LEAF = {TRIANGLES_PER_LEAF}u;"),
            format!("const PLACE = {:#010x}u;", MOST_PLACES - 1),
        ] {
            assert!(shader.contains(&line), "{line}");
        }
    }

    /// See [`LEFT_FOR_OBJECTS`].
    #[test]
    fn there_is_room_for_as_many_objects_as_there_can_be() {
        // Each fork has four branches, and a ray goes on with one of them.
        let levels = MOST_PLACES.ilog(4);
        assert!(3 * levels <= LEFT_FOR_OBJECTS);
    }
}
