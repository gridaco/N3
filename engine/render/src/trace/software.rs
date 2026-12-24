use std::ops::Range;

use glam::Vec3;

use crate::Error;
use crate::gpu::{Gpu, GrowingBuffer, Pool, storage_entries};

use super::tree::{Cuboid, Tree, TreeNode};
use super::{Placement, put, rows};

/// Ray search in ordinary shader code. The processor builds the box trees, and
/// `trace_software.wgsl` walks them.
#[derive(Debug)]
pub(crate) struct Software {
    layout: wgpu::BindGroupLayout,
    shapes: Vec<Option<Shape>>,
    object_tree: GrowingBuffer<TreeNode>,
    placed: GrowingBuffer<PlacedShape>,
    shape_trees: Pool<TreeNode>,
    leaf_triangles: Pool<LeafTriangle>,
}

#[derive(Debug)]
struct Shape {
    bounds: Cuboid,
    /// Its tree, which starts with the root.
    nodes: Range<usize>,
    triangles: Range<usize>,
}

/// Matches `PlacedShape` in `trace_software.wgsl`.
#[derive(Debug, Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
#[repr(C)]
struct PlacedShape {
    to_shape: [f32; 12],
    object: u32,
    root: u32,
    padding: [u32; 2],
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

/// The deepest trees there is room for. Together they make `STACK` in
/// `trace_software.wgsl`.
const OBJECT_TREE_LEVELS: u32 = 40;
const SHAPE_TREE_LEVELS: u32 = 56;

/// Matches `LEAF` in `trace_software.wgsl`.
const TRIANGLES_PER_LEAF: u32 = 8;

impl Software {
    pub fn new(gpu: &Gpu, layout: &wgpu::BindGroupLayout) -> Self {
        let none = wgpu::BufferUsages::empty();
        Self {
            layout: layout.clone(),
            shapes: Vec::new(),
            object_tree: GrowingBuffer::new(gpu, "object tree", none),
            placed: GrowingBuffer::new(gpu, "placed shapes", none),
            shape_trees: Pool::new(gpu, "shape trees", none),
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
        let corners = |t: &[u32; 3]| t.map(|corner| points[corner as usize]);
        let bounds: Vec<Cuboid> = triangles
            .iter()
            .map(|t| Cuboid::around(corners(t).map(Into::into)))
            .collect();
        let tree = Tree::over_triangles(&bounds, TRIANGLES_PER_LEAF, SHAPE_TREE_LEVELS);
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
        let nodes = match self.shape_trees.make_room(gpu, tree.nodes.len()) {
            Ok(nodes) => nodes,
            Err(error) => {
                self.leaf_triangles.remove(triangles);
                return Err(error);
            }
        };
        let shifted = |node: &TreeNode| node.shifted(triangles.start, nodes.start);
        let in_pool: Vec<TreeNode> = tree.nodes.iter().map(shifted).collect();
        self.shape_trees.write(gpu, nodes.start, &in_pool);
        let shape = Shape {
            bounds: tree.nodes[0].cuboid(),
            nodes,
            triangles,
        };
        if let Some(before) = put(&mut self.shapes, index, shape) {
            self.forget(before);
        }
        Ok(())
    }

    pub fn remove_shape(&mut self, index: u32) {
        if let Some(shape) = self.shapes[index as usize].take() {
            self.forget(shape);
        }
    }

    fn forget(&mut self, shape: Shape) {
        self.shape_trees.remove(shape.nodes);
        self.leaf_triangles.remove(shape.triangles);
    }

    fn shape(&self, index: u32) -> &Shape {
        let shape = &self.shapes[index as usize];
        shape.as_ref().expect("placed shapes are not removed")
    }

    pub fn place(&mut self, gpu: &Gpu, objects: &[Placement]) -> Result<(), Error> {
        let bounds: Vec<Cuboid> = objects
            .iter()
            .map(|object| self.shape(object.shape).bounds.placed(&object.to_world))
            .collect();
        let tree = Tree::over_objects(&bounds, OBJECT_TREE_LEVELS);
        let in_leaf_order: Vec<PlacedShape> = tree
            .order
            .iter()
            .map(|&index| {
                let object = &objects[index as usize];
                PlacedShape {
                    to_shape: rows(&object.to_world.inverse()),
                    object: object.object,
                    root: self.shape(object.shape).nodes.start as u32,
                    padding: [0; 2],
                }
            })
            .collect();
        self.object_tree.replace(gpu, &tree.nodes)?;
        self.placed.replace(gpu, &in_leaf_order)
    }

    pub fn bind_group(&self, gpu: &Gpu) -> wgpu::BindGroup {
        let buffers = [
            self.object_tree.buffer(),
            self.placed.buffer(),
            self.shape_trees.buffer(),
            self.leaf_triangles.buffer(),
        ];
        gpu.bind_group("ray search", &self.layout, &buffers)
    }
}

pub(super) fn layout(gpu: &Gpu) -> wgpu::BindGroupLayout {
    gpu.device
        .create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("ray search"),
            entries: &storage_entries(0..4, true),
        })
}
