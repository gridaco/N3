use std::ops::Range;

use bytemuck::Zeroable;
use glam::{Affine3A, Vec3, Vec3A};
use obvhs::BvhBuildParams;
use obvhs::aabb::Aabb;
use obvhs::bvh2::builder::build_bvh2;
use obvhs::bvh2::node::Bvh2Node;

use crate::Error;
use crate::gpu::{Gpu, GrowingBuffer, Pool, storage_entries};

use super::{Placement, put, rows};

/// Ray search in ordinary shader code. `obvhs` builds the box trees on the processor
/// and `trace_software.wgsl` walks them.
#[derive(Debug)]
pub(crate) struct Software {
    layout: wgpu::BindGroupLayout,
    shapes: Vec<Option<Shape>>,
    object_tree: GrowingBuffer<Bvh2Node>,
    placed: GrowingBuffer<PlacedShape>,
    shape_trees: Pool<Bvh2Node>,
    leaf_triangles: Pool<LeafTriangle>,
}

#[derive(Debug)]
struct Shape {
    bounds: Aabb,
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
        let bounds: Vec<Aabb> = triangles
            .iter()
            .map(|t| Aabb::from_points(&corners(t).map(Vec3A::from)))
            .collect();
        let params = BvhBuildParams::medium_build();
        let mut tree = Tree::over(&bounds, params, TRIANGLES_PER_LEAF, SHAPE_TREE_LEVELS);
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
        for node in &mut tree.nodes {
            let start = if node.is_leaf() { &triangles } else { &nodes }.start;
            node.first_index += start as u32;
        }
        self.shape_trees.write(gpu, nodes.start, &tree.nodes);
        let shape = Shape {
            bounds: *tree.nodes[0].aabb(),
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
        let bounds: Vec<Aabb> = objects
            .iter()
            .map(|object| placed_bounds(&self.shape(object.shape).bounds, &object.to_world))
            .collect();
        let tree = Tree::over(&bounds, BvhBuildParams::fast_build(), 1, OBJECT_TREE_LEVELS);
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

/// A box tree. Leaves hold a range of `order`, which names the items.
struct Tree {
    nodes: Vec<Bvh2Node>,
    order: Vec<u32>,
}

impl Tree {
    /// Builds a tree the shader can walk: with at most `per_leaf` items in a leaf, not
    /// deeper than `levels`, and with a root even when there are no items.
    fn over(bounds: &[Aabb], params: BvhBuildParams, per_leaf: u32, levels: u32) -> Self {
        if bounds.is_empty() {
            // An inner node that is its own child. The shader takes it as "nothing here".
            return Self {
                nodes: vec![Bvh2Node::zeroed()],
                order: Vec::new(),
            };
        }
        let params = BvhBuildParams {
            max_prims_per_leaf: per_leaf,
            ..params
        };
        let tree = build_bvh2(bounds, params, &mut Default::default());
        if fits(&tree.nodes, 0, levels) {
            Self {
                nodes: tree.nodes,
                order: tree.primitive_indices,
            }
        } else {
            Self::balanced(bounds, per_leaf)
        }
    }

    /// Halves the items again and again. Slower to search than a good tree, but it
    /// never gets deep, whatever the items look like.
    fn balanced(bounds: &[Aabb], per_leaf: u32) -> Self {
        let mut tree = Self {
            nodes: vec![Bvh2Node::zeroed()],
            order: (0..bounds.len() as u32).collect(),
        };
        let mut todo = vec![(0, 0..bounds.len())];
        while let Some((node, range)) = todo.pop() {
            let items = &mut tree.order[range.clone()];
            let around = items.iter().fold(Aabb::INVALID, |sum, item| {
                sum.union(&bounds[*item as usize])
            });
            if range.len() <= per_leaf as usize {
                tree.nodes[node] = Bvh2Node::new(around, range.len() as u32, range.start as u32);
                continue;
            }
            let axis = around.diagonal().max_position();
            let middle = |item: &u32| bounds[*item as usize].center()[axis];
            let half = range.len() / 2;
            items.select_nth_unstable_by(half, |a, b| middle(a).total_cmp(&middle(b)));
            let children = tree.nodes.len();
            tree.nodes[node] = Bvh2Node::new(around, 0, children as u32);
            tree.nodes.extend([Bvh2Node::zeroed(); 2]);
            todo.push((children, range.start..range.start + half));
            todo.push((children + 1, range.start + half..range.end));
        }
        tree
    }
}

/// Whether no leaf below `index` lies deeper than `levels`.
fn fits(nodes: &[Bvh2Node], index: u32, levels: u32) -> bool {
    let node = &nodes[index as usize];
    levels > 0
        && (node.is_leaf()
            || fits(nodes, node.first_index, levels - 1)
                && fits(nodes, node.first_index + 1, levels - 1))
}

/// The box around a shape's box after it was placed.
fn placed_bounds(bounds: &Aabb, to_world: &Affine3A) -> Aabb {
    let corners: [Vec3A; 8] = std::array::from_fn(|i| {
        to_world.transform_point3a(Vec3A::new(
            if i & 1 == 0 {
                bounds.min.x
            } else {
                bounds.max.x
            },
            if i & 2 == 0 {
                bounds.min.y
            } else {
                bounds.max.y
            },
            if i & 4 == 0 {
                bounds.min.z
            } else {
                bounds.max.z
            },
        ))
    });
    Aabb::from_points(&corners)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every item is in exactly one leaf, and every box holds all that is below it.
    fn check(tree: &Tree, bounds: &[Aabb], per_leaf: u32) {
        let mut seen = vec![0; bounds.len()];
        let mut todo = vec![0];
        while let Some(index) = todo.pop() {
            let node: &Bvh2Node = &tree.nodes[index as usize];
            let inside: Vec<Aabb> = if node.is_leaf() {
                assert!(node.prim_count <= per_leaf);
                let first = node.first_index as usize;
                let items = &tree.order[first..first + node.prim_count as usize];
                items
                    .iter()
                    .map(|&item| {
                        seen[item as usize] += 1;
                        bounds[item as usize]
                    })
                    .collect()
            } else {
                let children = [node.first_index, node.first_index + 1];
                todo.extend(children);
                children.map(|i| *tree.nodes[i as usize].aabb()).to_vec()
            };
            for child in inside {
                assert_eq!(node.aabb().union(&child), *node.aabb(), "sticks out");
            }
        }
        assert!(
            seen.iter().all(|&times| times == 1),
            "lost or doubled items"
        );
    }

    #[test]
    fn no_items_make_a_deep_tree() {
        // Every step is twice as far as all before it together. Joining neighbors, as
        // good trees do, puts each item one level deeper.
        let steps: Vec<Aabb> = (-100..100)
            .map(|i| {
                let place = Vec3A::splat(2f32.powi(i));
                Aabb::new(place, place)
            })
            .collect();
        let deep = build_bvh2(
            &steps,
            BvhBuildParams::fast_build(),
            &mut Default::default(),
        );
        assert!(!fits(&deep.nodes, 0, OBJECT_TREE_LEVELS), "not a hard case");
        let tree = Tree::over(&steps, BvhBuildParams::fast_build(), 1, OBJECT_TREE_LEVELS);
        assert!(fits(&tree.nodes, 0, 9), "200 items need 9 levels");
        check(&tree, &steps, 1);
    }

    #[test]
    fn trees_hold_every_item() {
        let boxes: Vec<Aabb> = (0..1000)
            .map(|i| {
                let place = Vec3A::new((i % 37) as f32, (i % 11) as f32, (i % 101) as f32);
                Aabb::new(place, place + 0.5)
            })
            .collect();
        for per_leaf in [1, TRIANGLES_PER_LEAF] {
            let tree = Tree::over(&boxes, BvhBuildParams::medium_build(), per_leaf, 40);
            check(&tree, &boxes, per_leaf);
            check(&Tree::balanced(&boxes, per_leaf), &boxes, per_leaf);
        }
    }
}
