use std::ops::Range;

use bytemuck::Zeroable;
use glam::Vec3;

use crate::Error;
use crate::gpu::{Gpu, GrowingBuffer, Pool, in_pieces, storage_entries};
use crate::threads::each;

use super::forks::{Fork, Forks, MOST_PLACES, Outline};
use super::object_trees::{News, ObjectTrees};
use super::tree::Cuboid;
use super::{Placements, put, rows};

/// Ray search in ordinary shader code. The processor builds the box trees, and
/// `trace_software.wgsl` walks them.
#[derive(Debug)]
pub(crate) struct Software {
    layout: wgpu::BindGroupLayout,
    shapes: Vec<Option<Shape>>,
    /// All trees. Every search begins at the first fork, which leads to the objects wherever the
    /// rest of their trees is.
    forks: Pool<Fork>,
    /// The trees over the objects. Unknown until something is placed.
    trees: Option<ObjectTrees>,
    /// Where the card has these.
    large: Range<usize>,
    small: Range<usize>,
    placed: GrowingBuffer<PlacedShape>,
    /// The shape of each object, by its number.
    shape_of: Vec<u32>,
    /// Shapes that are not what they were when something was placed.
    reshaped: Vec<u32>,
    /// No tree of a shape that is placed has more branches that wait for a ray.
    most_in_shapes: u32,
    leaf_triangles: Pool<LeafTriangle>,
}

/// No shape has this index.
const NO_SHAPE: u32 = u32::MAX;

/// With fewer objects, new trees take no time that anybody could notice. So they always get the best.
const WORTH_KEEPING: usize = 1000;

#[derive(Debug)]
struct Shape {
    outline: Outline,
    /// Its tree, which starts with the root.
    forks: Range<usize>,
    triangles: Range<usize>,
    /// See [`Forks::most_waiting`].
    most_waiting: u32,
    /// How often it got other points or triangles.
    changes: u32,
    /// What has changed once may well do it again, and then its tree is of use.
    bends: Option<Bends>,
}

/// The tree of a shape that bends.
#[derive(Debug)]
struct Bends {
    tree: Forks,
    /// What it cost when it was new.
    cost: f64,
}

impl Bends {
    fn new(tree: Forks) -> Self {
        let cost = tree.cost();
        Self { tree, cost }
    }

    /// Fits the tree around the same number of triangles in other places. That takes far less time
    /// than a new one, but the more they have moved, the more the boxes overlap. `false` when that is
    /// too much, and the tree is of no use any more.
    fn fit(&mut self, triangles: &[Cuboid]) -> bool {
        /// Rays may look into so many times as many boxes as they had to.
        const WORSE: f64 = 1.5;
        if self.tree.order.len() != triangles.len() {
            return false;
        }
        self.tree.fit(triangles);
        // Never for a shape without a size, because its cost is not a number.
        self.tree.cost() <= WORSE * self.cost
    }
}

/// Whether a shape gets a new tree after so many changes, whatever its old one is like.
///
/// Something crumpled has a poor tree, and nothing tells that there could be a far better one as soon
/// as it unfolds. So all get new ones after 1, 8, 64 and 512 changes, and so on. That is often enough
/// for those that need it, and so rare that it costs nothing.
fn is_time_for_a_new_tree(changes: u32) -> bool {
    changes.is_power_of_two() && changes.trailing_zeros().is_multiple_of(3)
}

/// Matches `PlacedShape` in `trace_software.wgsl`.
#[derive(Debug, Clone, Copy, bytemuck::Pod, Zeroable)]
#[repr(C)]
struct PlacedShape {
    to_shape: [f32; 12],
    object: u32,
    root: u32,
    role: u32,
    place: u32,
}

/// Matches `LeafTriangle` in `trace_software.wgsl`.
#[derive(Debug, Clone, Copy, bytemuck::Pod, Zeroable)]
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
/// What is left when the shapes take as much as they may. It is always enough: with two even trees,
/// [`MOST_PLACES`] objects need no more.
const LEFT_FOR_OBJECTS: u32 = 43;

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
            trees: None,
            large: 0..0,
            small: 0..0,
            placed: GrowingBuffer::new(gpu, "placed shapes", none),
            shape_of: Vec::new(),
            reshaped: Vec::new(),
            most_in_shapes: 0,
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
        let corners = |triangle: &[u32; 3]| triangle.map(|corner| points[corner as usize]);
        let bounds = each(triangles.len(), |triangle| {
            Cuboid::around(corners(&triangles[triangle]).map(Into::into))
        });
        let in_leaf_order = |tree: &Forks| {
            each(tree.order.len(), |place| {
                let index = tree.order[place];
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
        };
        let before = self.shapes.get_mut(index as usize).and_then(Option::as_mut);
        let changes = before.as_ref().map_or(0, |shape| shape.changes + 1);
        if let Some(shape) = before
            && !is_time_for_a_new_tree(changes)
            && let Some(bends) = &mut shape.bends
            && bends.fit(&bounds)
        {
            // It fits into the room that it has, so nothing can go wrong.
            let first = shape.triangles.start;
            let forks = bends.tree.placed(shape.forks.start, first);
            self.forks.write(gpu, shape.forks.start, &forks);
            self.leaf_triangles
                .write(gpu, first, &in_leaf_order(&bends.tree));
            shape.outline = bends.tree.outline();
            shape.changes = changes;
            self.reshaped.push(index);
            return Ok(());
        }
        let tree = Forks::over_triangles(&bounds, TRIANGLES_PER_LEAF, STACK - LEFT_FOR_OBJECTS);
        let triangles = self.leaf_triangles.add(gpu, &in_leaf_order(&tree))?;
        let forks = match self.add_tree(gpu, &tree, triangles.start) {
            Ok(forks) => forks,
            Err(error) => {
                self.leaf_triangles.remove(triangles);
                return Err(error);
            }
        };
        let shape = Shape {
            outline: tree.outline(),
            forks,
            triangles,
            most_waiting: tree.most_waiting(),
            changes,
            bends: (changes > 0).then(|| Bends::new(tree)),
        };
        if let Some(before) = put(&mut self.shapes, index, shape) {
            self.forget(before);
            self.reshaped.push(index);
        }
        Ok(())
    }

    pub fn set_curves(
        &mut self,
        gpu: &Gpu,
        index: u32,
        first_point: u32,
        curves: &crate::Curves,
    ) -> Result<(), Error> {
        if first_point as usize + curves.points.len() > MOST_PLACES {
            return Err(TOO_MANY);
        }
        let tree = Forks::over_segments(curves, first_point as usize, STACK - LEFT_FOR_OBJECTS);
        let forks = self.make_room(gpu, tree.list.len())?;
        let shape = Shape {
            outline: tree.outline(),
            most_waiting: tree.most_waiting(),
            changes: 0,
            bends: None,
            triangles: 0..0,
            forks: forks.clone(),
        };
        // Only fork addresses need moving. Point addresses already name
        // the scene's shared point pool.
        let mut list = tree.list;
        crate::threads::share(list.chunks_mut(4096), |piece| {
            for fork in piece {
                *fork = fork.led(|i| i + forks.start, |i| i);
            }
        });
        self.forks.write(gpu, forks.start, &list);
        if let Some(before) = put(&mut self.shapes, index, shape) {
            self.forget(before);
            self.reshaped.push(index);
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
        if first_item + tree.order.len() > MOST_PLACES {
            return Err(TOO_MANY);
        }
        let forks = self.make_room(gpu, tree.list.len())?;
        let list = tree.placed(forks.start, first_item);
        self.forks.write(gpu, forks.start, &list);
        Ok(forks)
    }

    /// For forks that a branch can name.
    fn make_room(&mut self, gpu: &Gpu, forks: usize) -> Result<Range<usize>, Error> {
        let room = self.forks.make_room(gpu, forks)?;
        if room.end > MOST_PLACES {
            self.forks.remove(room);
            return Err(TOO_MANY);
        }
        Ok(room)
    }

    pub fn remove_shape(&mut self, index: u32) {
        if let Some(shape) = self.shapes[index as usize].take() {
            self.forget(shape);
        }
    }

    fn forget(&mut self, shape: Shape) {
        self.forks.remove(shape.forks);
        if !shape.triangles.is_empty() {
            self.leaf_triangles.remove(shape.triangles);
        }
    }

    fn shape(&self, index: u32) -> &Shape {
        let shape = &self.shapes[index as usize];
        shape.as_ref().expect("placed shapes are not removed")
    }

    pub fn place(
        &mut self,
        gpu: &Gpu,
        objects: &Placements,
        changed: Option<&[u32]>,
    ) -> Result<(), Error> {
        let nothing_changed = changed.is_some_and(|changed| changed.is_empty());
        if nothing_changed && self.reshaped.is_empty() && self.trees.is_some() {
            return Ok(());
        }
        // When something goes wrong, the next time begins from nothing.
        let known = self.trees.take();
        let known = known.filter(|trees| trees.list_len() >= WORTH_KEEPING);
        if let (Some(mut trees), Some(changed)) = (known, changed)
            && let Some(news) = self.follow(&mut trees, objects, changed)
        {
            self.send(gpu, &trees, objects, news)?;
            self.trees = Some(trees);
            return Ok(());
        }
        let count = objects.end as usize;
        let bounds = each(count, |number| {
            let placed = (objects.at)(number as u32);
            placed.map_or(Cuboid::NOTHING, |placed| {
                self.shape(placed.shape).outline.placed(&placed.to_world)
            })
        });
        self.shape_of = each(count, |number| {
            let placed = (objects.at)(number as u32);
            placed.map_or(NO_SHAPE, |placed| placed.shape)
        });
        let shapes = self.shape_of.iter().filter(|shape| **shape != NO_SHAPE);
        let waiting = shapes.map(|shape| self.shape(*shape).most_waiting);
        self.most_in_shapes = waiting.max().unwrap_or(0);
        let trees = ObjectTrees::over(bounds, self.left_for_objects());
        self.placed.shrink(0);
        self.forks.remove(std::mem::take(&mut self.large));
        self.large = self.make_room(gpu, trees.large_len())?;
        self.send(gpu, &trees, objects, trees.all_news())?;
        self.trees = Some(trees);
        self.reshaped.clear();
        Ok(())
    }

    /// `None` when it is time for new trees.
    fn follow(
        &mut self,
        trees: &mut ObjectTrees,
        objects: &Placements,
        changed: &[u32],
    ) -> Option<News> {
        let mut changed = changed.to_vec();
        if !self.reshaped.is_empty() {
            self.reshaped.sort_unstable();
            let is_reshaped = |shape: &u32| self.reshaped.binary_search(shape).is_ok();
            let all = (0..).zip(&self.shape_of);
            changed.extend(all.filter(|(_, shape)| is_reshaped(shape)).map(|(n, _)| n));
            changed.sort_unstable();
            changed.dedup();
            self.reshaped.clear();
        }
        for &number in &changed {
            let shape = (objects.at)(number).map(|placed| placed.shape);
            if let Some(shape) = shape {
                let waiting = self.shape(shape).most_waiting;
                self.most_in_shapes = self.most_in_shapes.max(waiting);
            }
            let end = self.shape_of.len().max(number as usize + 1);
            self.shape_of.resize(end, NO_SHAPE);
            self.shape_of[number as usize] = shape.unwrap_or(NO_SHAPE);
        }
        trees.follow(&changed, self.left_for_objects(), |number| {
            let placed = (objects.at)(number)?;
            let shape = self.shape(placed.shape);
            Some(shape.outline.placed(&placed.to_world))
        })
    }

    /// So many branches can wait in one of the trees over objects. Another one does when a ray goes
    /// through both of them.
    fn left_for_objects(&self) -> u32 {
        STACK - self.most_in_shapes - 1
    }

    fn send(
        &mut self,
        gpu: &Gpu,
        trees: &ObjectTrees,
        objects: &Placements,
        news: News,
    ) -> Result<(), Error> {
        for part in news.large.into_iter().flat_map(in_pieces) {
            let place = self.large.start + part.start;
            let forks: Vec<Fork> = trees.large(part, self.large.start).collect();
            self.forks.write(gpu, place, &forks);
        }
        if news.small {
            self.forks.remove(std::mem::take(&mut self.small));
            if trees.has_small() {
                self.small = self.make_room(gpu, trees.small_len())?;
                let forks: Vec<Fork> = trees.small(self.small.start).collect();
                self.forks.write(gpu, self.small.start, &forks);
            }
        }
        let first = trees.first_fork(self.large.start, self.small.start);
        self.forks.write(gpu, 0, &[first]);
        self.placed.resize(gpu, trees.list_len())?;
        for part in news.rows.into_iter().flat_map(in_pieces) {
            let first = part.start;
            let rows = each(part.len(), |row| {
                let (object, own) = trees.listed(first + row);
                let place = own.unwrap_or(0);
                let placed = object.and_then(|number| Some((number, (objects.at)(number)?)));
                let Some((object, placed)) = placed else {
                    let nothing = PlacedShape::zeroed();
                    return PlacedShape { place, ..nothing };
                };
                PlacedShape {
                    to_shape: rows(&placed.to_world.inverse()),
                    object,
                    root: self.shape(placed.shape).forks.start as u32,
                    role: placed.role,
                    place,
                }
            });
            self.placed.write(gpu, first, &rows);
        }
        Ok(())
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
    use glam::{Affine3A, vec3};

    use super::super::Placement;
    use super::super::tree::testing::chance;
    use super::*;
    use crate::gpu::testing::test_gpu;

    /// However often things move, the trees take no more room than at first. And a ray that has gone
    /// as deep as it can into a shape still has room for all that waits above.
    #[test]
    fn new_trees_take_the_room_of_old_ones() {
        const THINGS: u32 = 2000;
        let gpu = test_gpu();
        let mut tracer = Software::new(&gpu, &layout(&gpu));
        let stairs: Vec<Vec3> = (0..90)
            .map(|i| vec3(i as f32, (i % 3) as f32, 0.0))
            .collect();
        let steps: Vec<[u32; 3]> = (0..30).map(|i| [3 * i, 3 * i + 1, 3 * i + 2]).collect();
        tracer.set_shape(&gpu, 0, &stairs, &steps).unwrap();
        let some: Vec<u32> = (0..THINGS).step_by(40).collect();
        let mut room = 0;
        for round in 0..200 {
            let at = |number: u32| {
                let floor = if some.contains(&number) { round % 7 } else { 0 };
                let place = vec3(number as f32, 100.0 * floor as f32, 0.0);
                Some(Placement {
                    shape: 0,
                    to_world: Affine3A::from_translation(place),
                    role: 0,
                })
            };
            let objects = Placements {
                end: THINGS,
                at: &at,
            };
            // New trees over everything now and then, otherwise only over what has moved.
            let changed = (round % 10 != 0).then_some(&*some);
            tracer.place(&gpu, &objects, changed).unwrap();
            let taken = tracer.forks.buffer().size();
            if round < 20 {
                room = taken;
            }
            assert_eq!(taken, room, "after {round} rounds");
        }
        let in_shape = tracer.shape(0).most_waiting;
        assert!(in_shape > 0 && in_shape + tracer.left_for_objects() < STACK);
        // Nobody else wants what is still to be written.
        gpu.read::<u32>(tracer.forks.buffer()).unwrap();
    }

    /// What never changes has no tree here. One that bends is kept as long as it is good enough.
    #[test]
    fn a_shape_that_bends_keeps_its_tree() {
        let gpu = test_gpu();
        let mut tracer = Software::new(&gpu, &layout(&gpu));
        let row = |step: f32| -> Vec<Vec3> {
            let point = |i: u16| vec3(f32::from(i / 3), step * f32::from(i % 3), 0.0);
            (0..900).map(point).collect()
        };
        let triangles: Vec<[u32; 3]> = (0..300).map(|i| [3 * i, 3 * i + 1, 3 * i + 2]).collect();
        let mut set = |points: &[Vec3], triangles: &[[u32; 3]]| {
            tracer.set_shape(&gpu, 0, points, triangles).unwrap();
            let shape = tracer.shape(0);
            let first = shape.bends.as_ref().map(|bends| bends.tree.order.clone());
            (first, shape.forks.clone())
        };
        assert_eq!(set(&row(1.0), &triangles).0, None);
        let new = set(&row(1.0), &triangles);
        assert!(new.0.is_some());
        assert_eq!(set(&row(1.2), &triangles), new);
        assert_eq!(set(&row(0.8), &triangles), new);
        // Neighbors are far from each other now.
        let mut mixed = row(1.0);
        for (number, point) in mixed.iter_mut().enumerate() {
            point.x = (number / 3 * 77 % 300) as f32;
        }
        let other = set(&mixed, &triangles);
        assert_ne!(other.0, new.0);
        assert_eq!(set(&mixed, &triangles), other);
        let (fewer, _) = set(&mixed, &triangles[..200]);
        assert_eq!(fewer.map(|order| order.len()), Some(200));
        // Without a size, nobody knows how good a tree is.
        for _ in 0..3 {
            set(&[Vec3::ZERO; 900], &triangles);
        }
        gpu.read::<u32>(tracer.forks.buffer()).unwrap();
    }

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
        let at_first_fork = 1;
        assert!(at_first_fork + 3 * levels <= LEFT_FOR_OBJECTS);
    }
    #[test]
    fn what_was_crumpled_gets_a_good_tree_when_it_unfolds() {
        const SIDE: u32 = 40;
        const ACROSS: u32 = SIDE + 1;
        let triangles: Vec<[u32; 3]> = (0..SIDE * SIDE)
            .flat_map(|square| {
                let a = square / SIDE * ACROSS + square % SIDE;
                let [b, c, d] = [a + 1, a + ACROSS + 1, a + ACROSS];
                [[a, b, c], [a, c, d]]
            })
            .collect();
        let all = |place: fn(u32) -> Vec3| (0..ACROSS * ACROSS).map(place).collect::<Vec<_>>();
        let crumpled = all(|i| vec3(chance(3 * i), chance(3 * i + 1), chance(3 * i + 2)));
        let sheet = all(|i| vec3((i % ACROSS) as f32, (i / ACROSS) as f32, 0.0));

        let gpu = test_gpu();
        let mut tracer = Software::new(&gpu, &layout(&gpu));
        let mut costs = |points: &[Vec3], changes: usize| -> Vec<f64> {
            let costs = (0..changes).map(|_| {
                tracer.set_shape(&gpu, 0, points, &triangles).unwrap();
                let bends = tracer.shape(0).bends.as_ref();
                bends.map_or(f64::NAN, |bends| bends.tree.cost())
            });
            costs.collect()
        };
        let [.., before] = costs(&crumpled, 3)[..] else {
            panic!("it has changed twice");
        };
        let unfolded = costs(&sheet, 80);
        let best = unfolded[79];
        // The old tree is less work than it was, so it does not look bad. But it is.
        assert!(
            unfolded[0] < before && unfolded[0] > 2.0 * best,
            "{before} {unfolded:?}"
        );
        assert!(
            unfolded[6..].iter().all(|cost| *cost < 1.05 * best),
            "{unfolded:?}"
        );
    }

    #[test]
    fn new_trees_get_rare() {
        let times = (0..10_000).filter(|&changes| is_time_for_a_new_tree(changes));
        assert_eq!(times.collect::<Vec<_>>(), [1, 8, 64, 512, 4096]);
    }
}
