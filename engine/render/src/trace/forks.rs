//! Box trees as the card gets them, with up to four branches at every fork.
//!
//! A ray that looks at four boxes at once gets to the items in half as many steps as one that
//! looks at two. And all four take no more memory than two with exact sides, because theirs are
//! rounded to a grid.

use bytemuck::{Pod, Zeroable};
use glam::{Affine3A, Vec3A};

use crate::threads::{cut, share};

use super::tree::{Cuboid, Tree};

/// Up to four boxes, and what is in them. Matches `Fork` in `trace_software.wgsl`.
#[derive(Debug, Clone, Copy, PartialEq, Pod, Zeroable)]
#[repr(C)]
pub(super) struct Fork {
    /// Where the grid starts, and how far apart its lines are.
    corner: [f32; 3],
    low_x: [u8; 4],
    step: [f32; 3],
    low_y: [u8; 4],
    low_z: [u8; 4],
    high_x: [u8; 4],
    high_y: [u8; 4],
    high_z: [u8; 4],
    branches: [Branch; 4],
}

/// What is in a box: another fork, or items that follow each other. The upper four bits say how
/// many items, and zero is for a fork. The others say where it is, or the first of them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Pod, Zeroable)]
#[repr(transparent)]
pub(super) struct Branch(u32);

/// The grid of a fork has so many in each direction.
const STEPS: f64 = 255.0;

/// Lists of forks or items may not be longer, or a branch could not name all of them.
pub(super) const MOST_PLACES: usize = 1 << COUNT_SHIFT;
const COUNT_SHIFT: u32 = 28;

impl Branch {
    const NOTHING: Self = Self(u32::MAX);

    fn new(count: u32, place: usize) -> Self {
        Self(count << COUNT_SHIFT | place as u32)
    }

    fn count(self) -> u32 {
        self.0 >> COUNT_SHIFT
    }

    pub fn place(self) -> usize {
        self.0 as usize % MOST_PLACES
    }

    pub fn is_fork(self) -> bool {
        self.count() == 0
    }
}

/// A box tree. The root is the first fork.
#[derive(Debug, Clone)]
pub(super) struct Forks {
    pub list: Vec<Fork>,
    /// Which items the leaves hold, one leaf after the other.
    pub order: Vec<u32>,
    /// Around everything.
    pub bounds: Cuboid,
}

impl Forks {
    /// Over the triangles of a shape, with a few in each leaf. A ray that goes through the tree
    /// never has more than `most_waiting` branches to come back to.
    pub fn over_triangles(items: &[Cuboid], per_leaf: u32, most_waiting: u32) -> Self {
        let tree = Tree::over_triangles(items, per_leaf);
        Self::new(tree).or_even(items, per_leaf, most_waiting)
    }

    /// Build short pieces in parallel. A single temporary binary tree over
    /// millions of strand segments takes several times as much memory as the
    /// final four-way tree. Only the centers need to be sorted together.
    pub fn over_segments(curves: &crate::Curves, first_point: usize, room: u32) -> Self {
        let mut first = 0u32;
        let mut starts = Vec::with_capacity(curves.points.len() - curves.counts.len());
        for &count in curves.counts {
            starts.extend(first..first + count - 1);
            first += count;
        }
        let points = curves.points;
        let (order, ranges) = super::tree::blocks(starts.len(), |i| {
            let j = starts[i] as usize;
            ((points[j] + points[j + 1]) * 0.5).into()
        });
        let knot = |j: usize| {
            let p = Vec3A::from(points[j]);
            let r = curves.radii[j];
            Cuboid {
                low: p - r,
                high: p + r,
            }
        };
        let parts = share(ranges, |range| {
            let chunk = &order[range];
            let start = |i: u32| starts[chunk[i as usize] as usize] as usize;
            let boxes: Vec<_> = (0..chunk.len() as u32)
                .map(|i| {
                    let j = start(i);
                    knot(j).with(knot(j + 1))
                })
                .collect();
            let mut local = Self::over_objects(&boxes, room / 2);
            // Three in the count field identifies one curve segment. The
            // address is the first of two consecutive points, so no leaf
            // records, point copies or index buffer are needed.
            for fork in &mut local.list {
                for b in &mut fork.branches {
                    if *b != Branch::NOTHING && !b.is_fork() {
                        *b = Branch::new(3, first_point + start(local.order[b.place()]));
                    }
                }
            }
            (local.bounds, local.list)
        });
        drop(order);
        drop(starts);
        let bounds: Vec<_> = parts.iter().map(|(bounds, _)| *bounds).collect();
        let mut top = Self::over_objects(&bounds, room / 2);
        let mut next = top.list.len();
        let mut offsets = Vec::with_capacity(parts.len());
        for (_, list) in &parts {
            offsets.push(next);
            next += list.len();
        }
        for fork in &mut top.list {
            for b in &mut fork.branches {
                if *b != Branch::NOTHING && !b.is_fork() {
                    *b = Branch::new(0, offsets[top.order[b.place()] as usize]);
                }
            }
        }
        let first = top.list.len();
        top.list.resize(next, Fork::zeroed());
        let dest = cut(
            &mut top.list[first..],
            parts.iter().map(|(_, list)| list.len()),
        );
        share(
            dest.into_iter().zip(parts).zip(offsets),
            |((dest, (_, list)), offset)| {
                for (out, fork) in dest.iter_mut().zip(list) {
                    *out = fork.led(|i| i + offset, |j| j);
                }
            },
        );
        top.order.clear();
        top
    }

    /// Makes the boxes fit to the same items in other places.
    pub fn fit(&mut self, items: &[Cuboid]) {
        // Forks come before all that is below them.
        for place in (0..self.list.len()).rev() {
            let fitted = self.list[place].fitted(|branch| {
                Some(if branch.is_fork() {
                    self.list[branch.place()].bounds()
                } else {
                    let items_here = &self.order[branch.place()..][..branch.count() as usize];
                    let items_here = items_here.iter().map(|&item| items[item as usize]);
                    items_here.fold(Cuboid::NOTHING, Cuboid::with)
                })
            });
            self.list[place] = fitted;
        }
        self.bounds = items.iter().copied().fold(Cuboid::NOTHING, Cuboid::with);
    }

    /// Into how many boxes a ray looks that goes through all of this, on average.
    pub fn cost(&self) -> f64 {
        let sizes = self.list.iter().map(Fork::sizes);
        sizes.sum::<f64>() / f64::from(self.bounds.size())
    }

    /// Over the objects of a scene, with one in each leaf.
    pub fn over_objects(items: &[Cuboid], most_waiting: u32) -> Self {
        Self::new(Tree::joined(items)).or_even(items, 1, most_waiting)
    }

    fn or_even(self, items: &[Cuboid], per_leaf: u32, most_waiting: u32) -> Self {
        if self.most_waiting() <= most_waiting {
            return self;
        }
        let even = Self::even(items, per_leaf);
        assert!(even.most_waiting() <= most_waiting, "too many items");
        even
    }

    /// Divides the items into quarters again and again. Slower to search than a good tree, but
    /// never deep, whatever the items look like.
    fn even(items: &[Cuboid], per_leaf: u32) -> Self {
        Self::opened(Tree::balanced(items, per_leaf), |_, level| -(level as f32))
    }

    /// The larger a box is, the more rays look into it. So those are the ones to open.
    fn new(tree: Tree) -> Self {
        Self::opened(tree, |cuboid, _| cuboid.size())
    }

    /// Makes forks out of a tree with two branches everywhere: each starts with one node, which
    /// is opened, and then those of its boxes that are worth the most. That can depend on the
    /// box and on how many levels it lies below the fork.
    fn opened(tree: Tree, worth: impl Fn(Cuboid, u32) -> f32 + Sync) -> Self {
        /// Trees with fewer nodes are not worth the work of more than one thread.
        const LARGE: usize = 1 << 15;
        /// In the others, everything that is so many forks below the root is a part of its own.
        const LEVELS: u32 = 4;
        const ALL: u32 = u32::MAX;
        let levels = if tree.nodes.len() < LARGE {
            ALL
        } else {
            LEVELS
        };
        let (mut list, rest) = open(&tree, 0, levels, &worth);
        let parts = share(rest, |rest| (rest, open(&tree, rest.node, ALL, &worth).0));
        let mut starts = Vec::with_capacity(parts.len());
        let mut end = list.len();
        for (rest, part) in &parts {
            list[rest.fork].branches[rest.branch] = Branch::new(0, end);
            starts.push(end);
            end += part.len();
        }
        let top = list.len();
        list.resize(end, Fork::zeroed());
        let places = cut(&mut list[top..], parts.iter().map(|(_, part)| part.len()));
        share(
            starts.into_iter().zip(&parts).zip(places),
            |((start, (_, part)), places)| {
                for (place, fork) in places.iter_mut().zip(part) {
                    *place = fork.led(|below| start + below, |item| item);
                }
            },
        );
        Self {
            list,
            bounds: tree.nodes[0].cuboid(),
            order: tree.order,
        }
    }

    /// How many branches can wait for a ray at the same time. At each fork it goes on with one of
    /// them, and comes back for the others.
    pub fn most_waiting(&self) -> u32 {
        let mut waiting = vec![0; self.list.len()];
        // Forks come before all that is below them.
        for (place, fork) in self.list.iter().enumerate().rev() {
            let others = (fork.branches().count() as u32).saturating_sub(1);
            let forks = fork.branches().filter(|branch| branch.is_fork());
            waiting[place] = others + forks.map(|fork| waiting[fork.place()]).max().unwrap_or(0);
        }
        waiting[0]
    }

    pub fn outline(&self) -> Outline {
        let below = |(branch, sides): (Branch, _)| {
            if branch.is_fork() {
                let below = self.list[branch.place()].boxes();
                below.map(|(_, sides)| sides).collect()
            } else {
                vec![sides]
            }
        };
        let cuboid = |sides: [[f64; 2]; 3]| Cuboid {
            low: sides.map(|[low, _]| self::below(low)).into(),
            high: sides.map(|[_, high]| above(high)).into(),
        };
        Outline {
            whole: self.bounds,
            parts: self.list[0].boxes().flat_map(below).map(cuboid).collect(),
        }
    }

    /// The forks for a list in which others come before them, and whose items do too.
    pub fn placed(&self, first_fork: usize, first_item: usize) -> Vec<Fork> {
        let forks = self.list.iter();
        let placed = |fork: &Fork| fork.led(|place| first_fork + place, |item| first_item + item);
        forks.map(placed).collect()
    }
}

/// Where a shape is, and where not.
#[derive(Debug, Clone)]
pub(super) struct Outline {
    whole: Cuboid,
    /// Up to sixteen boxes that hold everything together.
    parts: Vec<Cuboid>,
}

impl Outline {
    /// The box around the shape after it was placed.
    ///
    /// The corners of a box stick out when it is turned, though there is nothing in them. In a jungle,
    /// rays would look into plants nearly half as often again.
    pub fn placed(&self, to_world: &Affine3A) -> Cuboid {
        let turned = to_world.matrix3;
        let sides = [turned.x_axis, turned.y_axis, turned.z_axis];
        let is_along_an_axis = |side: Vec3A| side.cmpne(Vec3A::ZERO).bitmask().count_ones() < 2;
        if sides.into_iter().all(is_along_an_axis) {
            return self.whole.placed(to_world);
        }
        let parts = self.parts.iter().map(|part| part.placed(to_world));
        parts.fold(Cuboid::NOTHING, Cuboid::with)
    }
}

/// What is left to do of a tree: the branch of a fork that should lead to this node.
#[derive(Debug, Clone, Copy)]
struct Rest {
    node: usize,
    fork: usize,
    branch: usize,
}

/// The forks from a node downwards, which itself is the first. What is so many levels further down is
/// left to others.
fn open(
    tree: &Tree,
    node: usize,
    levels: u32,
    worth: &impl Fn(Cuboid, u32) -> f32,
) -> (Vec<Fork>, Vec<Rest>) {
    let mut list: Vec<Fork> = Vec::new();
    let mut rest = Vec::new();
    // The nodes that become forks, the branches that lead to them, and how deep they are.
    let mut todo = vec![(node, None, 0)];
    while let Some((node, before, depth)) = todo.pop() {
        let place = list.len();
        if let Some((fork, branch)) = before {
            if depth == levels {
                rest.push(Rest { node, fork, branch });
                continue;
            }
            list[fork].branches[branch] = Branch::new(0, place);
        }
        // Its branches: the node itself, and then what is in the best of them, again and again.
        let mut open = Vec::with_capacity(4);
        if !tree.order.is_empty() {
            open.push((node, 0));
        }
        while (1..4).contains(&open.len()) {
            let inner = (0..open.len()).filter(|&i| !tree.nodes[open[i].0].is_leaf());
            let worth = |&i: &usize| worth(tree.nodes[open[i].0].cuboid(), open[i].1);
            let Some(best) = inner.max_by(|a, b| worth(a).total_cmp(&worth(b))) else {
                break;
            };
            let (node, level) = open[best];
            let [one, two] = tree.nodes[node].children();
            open[best] = (one, level + 1);
            open.insert(best + 1, (two, level + 1));
        }
        let mut boxes = [Cuboid::NOTHING; 4];
        for (cuboid, &(node, _)) in boxes.iter_mut().zip(&open) {
            *cuboid = tree.nodes[node].cuboid();
        }
        let mut fork = Fork::around(boxes);
        // From the last to the first, so that the first branch comes next in the list.
        for (branch, &(node, _)) in open.iter().enumerate().rev() {
            let node_here = &tree.nodes[node];
            if node_here.is_leaf() {
                let first = node_here.first as usize;
                fork.branches[branch] = Branch::new(node_here.count, first);
            } else {
                todo.push((node, Some((place, branch)), depth + 1));
            }
        }
        list.push(fork);
    }
    (list, rest)
}

impl Fork {
    pub fn branches(&self) -> impl Iterator<Item = Branch> {
        let branches = self.branches.into_iter();
        branches.filter(|branch| *branch != Branch::NOTHING)
    }

    /// Where each branch leads, and the sides of the box around that on each axis, computed exactly.
    pub fn boxes(&self) -> impl Iterator<Item = (Branch, [[f64; 2]; 3])> {
        let mut fork = *self;
        let sides = [0, 1, 2].map(|axis| {
            let (corner, step) = (f64::from(fork.corner[axis]), f64::from(fork.step[axis]));
            let (lows, highs) = fork.sides(axis);
            let on_grid = |sides: &[u8; 4]| sides.map(|side| corner + step * f64::from(side));
            [on_grid(lows), on_grid(highs)]
        });
        let branches =
            (0..4).map(move |i| (fork.branches[i], sides.map(|side| side.map(|s| s[i]))));
        branches.filter(|(branch, _)| *branch != Branch::NOTHING)
    }

    /// The sizes of all its boxes together.
    fn sizes(&self) -> f64 {
        let size = |(_, sides): (Branch, [[f64; 2]; 3])| {
            let [x, y, z] = sides.map(|[low, high]| high - low);
            x * y + y * z + z * x
        };
        self.boxes().map(size).sum()
    }

    pub fn leads_somewhere(&self) -> bool {
        self.branches().next().is_some()
    }

    /// The same boxes, but their branches lead to other forks and items.
    pub fn led(&self, fork: impl Fn(usize) -> usize, item: impl Fn(usize) -> usize) -> Self {
        let led = |branch: Branch| {
            if branch == Branch::NOTHING {
                branch
            } else if branch.is_fork() {
                Branch::new(0, fork(branch.place()))
            } else {
                Branch::new(branch.count(), item(branch.place()))
            }
        };
        Self {
            branches: self.branches.map(led),
            ..*self
        }
    }

    /// Leads to other forks, in these places and boxes.
    pub fn over<const N: usize>(others: [(usize, Cuboid); N]) -> Self {
        let mut fork = Self::around(others.map(|(_, cuboid)| cuboid));
        for (branch, (place, _)) in fork.branches.iter_mut().zip(others) {
            *branch = Branch::new(0, place);
        }
        fork
    }

    /// The same branches, with boxes that fit around where they lead now. Those that lead nowhere
    /// any more are gone.
    pub fn fitted(&self, bounds: impl Fn(Branch) -> Option<Cuboid>) -> Self {
        let mut branches = self.branches;
        let boxes = branches.each_mut().map(|branch| {
            let known = Some(*branch).filter(|branch| *branch != Branch::NOTHING);
            known.and_then(&bounds).unwrap_or_else(|| {
                *branch = Branch::NOTHING;
                Cuboid::NOTHING
            })
        });
        Self {
            branches,
            ..Self::around(boxes)
        }
    }

    /// Around all its boxes. Means nothing when it leads nowhere.
    pub fn bounds(&self) -> Cuboid {
        let high = |axis: usize| {
            let (corner, step) = (f64::from(self.corner[axis]), f64::from(self.step[axis]));
            above(corner + STEPS * step)
        };
        Cuboid {
            low: self.corner.into(),
            high: [0, 1, 2].map(high).into(),
        }
    }

    /// Boxes on the grid are a little larger than these, also when the card computes with
    /// rounded numbers. Leads nowhere yet.
    fn around<const N: usize>(boxes: [Cuboid; N]) -> Self {
        /// How much larger, as a share of the grid.
        const SLACK: f64 = 1e-6;
        let mut fork = Self::zeroed();
        fork.branches = [Branch::NOTHING; 4];
        let all = boxes.into_iter().fold(Cuboid::NOTHING, Cuboid::with);
        for axis in 0..3 {
            let (low, high) = (f64::from(all.low[axis]), f64::from(all.high[axis]));
            if low >= high {
                // Everything is in one plane, or there is nothing.
                fork.corner[axis] = if low == high { all.low[axis] } else { 0.0 };
                continue;
            }
            let slack = SLACK * (high - low);
            let corner = below(low - slack);
            let step = above((high + slack - f64::from(corner)) / STEPS);
            fork.corner[axis] = corner;
            fork.step[axis] = step;
            let steps = |place: f64| (place - f64::from(corner)) / f64::from(step);
            let (lows, highs) = fork.sides(axis);
            for (branch, cuboid) in boxes.into_iter().enumerate() {
                let low = steps(f64::from(cuboid.low[axis]) - slack).floor();
                let high = steps(f64::from(cuboid.high[axis]) + slack).ceil();
                // Out of range only by a rounding error of the last digits.
                lows[branch] = low.max(0.0) as u8;
                highs[branch] = high.min(STEPS) as u8;
            }
        }
        fork
    }

    fn sides(&mut self, axis: usize) -> (&mut [u8; 4], &mut [u8; 4]) {
        match axis {
            0 => (&mut self.low_x, &mut self.high_x),
            1 => (&mut self.low_y, &mut self.high_y),
            _ => (&mut self.low_z, &mut self.high_z),
        }
    }
}

/// The nearest number that is not larger.
fn below(exact: f64) -> f32 {
    let near = exact as f32;
    if f64::from(near) > exact {
        near.next_down()
    } else {
        near
    }
}

/// The nearest number that is not smaller.
fn above(exact: f64) -> f32 {
    -below(-exact)
}

#[cfg(test)]
mod tests {
    use glam::Quat;

    use super::super::tree::testing::{at, things};
    use super::*;

    const PER_LEAF: u32 = 8;

    /// Every item is in exactly one leaf, and in all boxes on the way there.
    fn check(forks: &Forks, items: &[Cuboid], per_leaf: u32) {
        let mut seen = vec![0; items.len()];
        let everywhere = [[f64::NEG_INFINITY, f64::INFINITY]; 3];
        let mut todo = vec![(0, everywhere)];
        let mut found = vec![false; forks.list.len()];
        while let Some((place, around)) = todo.pop() {
            // This would never end if they led in a circle.
            assert!(!found[place], "a fork that is found twice");
            found[place] = true;
            for (branch, own) in forks.list[place].boxes() {
                let both = std::array::from_fn(|axis| {
                    let ([low, high], [own_low, own_high]) = (around[axis], own[axis]);
                    [low.max(own_low), high.min(own_high)]
                });
                if branch.is_fork() {
                    todo.push((branch.place(), both));
                    continue;
                }
                assert!(branch.count() <= per_leaf);
                for &item in &forks.order[branch.place()..][..branch.count() as usize] {
                    seen[item as usize] += 1;
                    let Cuboid { low, high } = items[item as usize];
                    for axis in 0..3 {
                        let [from, to] = both[axis];
                        assert!(from <= f64::from(low[axis]) && f64::from(high[axis]) <= to);
                    }
                }
            }
        }
        assert!(found.iter().all(|&found| found), "a fork that nobody finds");
        let once = seen.iter().all(|&times| times == 1);
        assert!(once, "lost or doubled items");
    }

    #[test]
    fn forks_hold_every_item() {
        // Several threads make the last one.
        for count in [1, 2, 3, 4, 5, 7, 100, 3000, 30_000] {
            let items = things(count);
            check(&Forks::over_objects(&items, 40), &items, 1);
            check(
                &Forks::over_triangles(&items, PER_LEAF, 40),
                &items,
                PER_LEAF,
            );
            check(&Forks::even(&items, PER_LEAF), &items, PER_LEAF);
        }
        let nothing = Forks::over_objects(&[], 0);
        assert_eq!((nothing.list.len(), nothing.order.len()), (1, 0));
        assert_eq!(nothing.list[0].boxes().count(), 0);
    }

    #[test]
    fn forks_fit_around_items_that_have_moved() {
        for count in [1, 2, 7, 3000, 30_000] {
            let items = things(count);
            let mut forks = Forks::over_triangles(&items, PER_LEAF, 40);
            let cost = forks.cost();
            // Fitted boxes are a tiny bit larger, because they hold others that are on a grid.
            forks.fit(&items);
            check(&forks, &items, PER_LEAF);
            assert!(
                (1.0..1.05).contains(&(forks.cost() / cost)),
                "{count} items"
            );
            // The smaller something is, the farther it goes.
            let moved = |item: &Cuboid| {
                let way = Vec3A::new(3.0, -1.0, 0.5) / (1.0 + item.size());
                Cuboid {
                    low: item.low + way,
                    high: item.high + way,
                }
            };
            let items: Vec<Cuboid> = items.iter().map(moved).collect();
            forks.fit(&items);
            check(&forks, &items, PER_LEAF);
            let all = items.iter().copied().fold(Cuboid::NOTHING, Cuboid::with);
            assert_eq!(forks.bounds, all);
        }
    }

    /// Flat, tiny, huge and far away: the grid has to be right for numbers of all sizes.
    #[test]
    fn grids_fit_around_all_sizes() {
        for size in [0.0, 1e-30, 1e-3, 1.0, 1e18] {
            for place in [0.0, -1.0, 1e3, -1e9] {
                let middle = |i: u8| {
                    let i = f32::from(i);
                    Vec3A::splat(place) + size * Vec3A::new(i, 0.3 * i * i, 0.0)
                };
                let items: Vec<Cuboid> = (0..60)
                    .map(|i| at(middle(i), size * Vec3A::new(0.7, 0.0, 0.1)))
                    .collect();
                check(&Forks::over_objects(&items, 40), &items, 1);
            }
        }
    }

    /// Rays start right beside a box, in it or in front of it. As the card computes it, they do
    /// not leave it too early or get there too late.
    #[test]
    fn rounded_numbers_hide_nothing() {
        for four in things(400).as_chunks::<4>().0 {
            let mut fork = Fork::around(*four);
            for axis in 0..3 {
                let (corner, step) = (fork.corner[axis], fork.step[axis]);
                let (lows, highs) = fork.sides(axis);
                let sides = std::iter::zip(lows, highs).map(|(low, high)| [*low, *high]);
                for (item, on_grid) in std::iter::zip(four, sides) {
                    let sides = [item.low[axis], item.high[axis]];
                    for direction in [0.9_f32, 0.03, -0.9, -0.03] {
                        let inverse = 1.0 / direction;
                        for (away, end) in [(0.1, 0), (1e-3, 0), (1e-5, 0), (1e-3, 1), (1e-5, 1)] {
                            // The low side is the first one for a ray that goes up.
                            let i = if direction > 0.0 { end } else { 1 - end };
                            let origin = sides[i] - away * direction;
                            let line = f32::from(on_grid[i]);
                            let on_card = (corner - origin) * inverse + (step * inverse) * line;
                            let exact = f64::from(sides[i]) - f64::from(origin);
                            let exact = exact / f64::from(direction);
                            let off = f64::from(on_card) - exact;
                            assert!(if end == 0 { off <= 0.0 } else { off >= 0.0 }, "{off}");
                        }
                    }
                }
            }
        }
    }

    /// That is what they are for: a ray should look into half as many of them as in a tree with
    /// two branches. The chance that it looks into one grows with the size of its box.
    #[test]
    fn forks_halve_the_steps() {
        let items = things(20_000);
        let tree = Tree::joined(&items);
        let inner = tree.nodes.iter().filter(|node| !node.is_leaf());
        let steps: f32 = inner.map(|node| node.cuboid().size()).sum();
        let forks = Forks::over_objects(&items, 40).list;
        let around = |fork: &Fork| {
            let all = fork.boxes().fold(Cuboid::NOTHING, |all, (_, sides)| {
                let [low, high] = [0, 1].map(|end| Vec3A::from(sides.map(|s| s[end] as f32)));
                all.with(Cuboid { low, high })
            });
            all.size()
        };
        let fewer: f32 = forks.iter().map(around).sum();
        assert!(fewer < 0.5 * steps, "{fewer} instead of {steps}");
        assert!(3 * forks.len() < tree.nodes.len(), "too much memory");
    }

    /// A ray always has room for the branches that it has to come back to.
    #[test]
    fn no_items_make_a_deep_tree() {
        // Each lies within the next.
        let shell = |i| at(Vec3A::ZERO, Vec3A::splat(1.0 + 0.01 * i as f32));
        let shells: Vec<Cuboid> = (0..5000).map(shell).collect();
        let most = 21;
        let deep = Forks::new(Tree::joined(&shells));
        assert!(deep.most_waiting() > most, "not a hard case");
        let even = Forks::over_objects(&shells, most);
        check(&even, &shells, 1);
        // Seven levels of four are 16,384 items.
        assert!(even.most_waiting() <= 7 * 3);
    }

    /// However a shape is turned, all of it is in its box, and that is smaller than the one around
    /// a turned box.
    #[test]
    fn turned_shapes_have_boxes_that_fit() {
        // A ball made of small boxes.
        let on_ball = |i: u16| {
            let height = (f32::from(i) + 0.5) / 250.0 - 1.0;
            let (sin, cos) = (2.4 * f32::from(i)).sin_cos();
            let wide = (1.0 - height * height).sqrt();
            Vec3A::new(wide * cos, height, wide * sin)
        };
        let points: Vec<Vec3A> = (0..500).map(on_ball).collect();
        let items: Vec<Cuboid> = points.iter().map(|p| at(*p, Vec3A::splat(0.01))).collect();
        let place = Affine3A::from_translation(glam::vec3(3.0, -40.0, 5.0));
        for count in [1, 3, 500] {
            let outline = Forks::over_triangles(&items[..count], 2, 40).outline();
            assert!((1..=16).contains(&outline.parts.len()));
            // The last but one is a quarter.
            for turn in [0.0, 0.5, 0.8, std::f32::consts::FRAC_PI_2, 2.0] {
                let is_upright = turn == 0.0 || turn == std::f32::consts::FRAC_PI_2;
                let turn = Quat::from_rotation_z(turn) * Quat::from_rotation_x(turn);
                let to_world = place * Affine3A::from_quat(turn);
                let placed = outline.placed(&to_world);
                let turned = points[..count]
                    .iter()
                    .map(|p| to_world.transform_point3a(*p));
                assert!(placed.holds(&Cuboid::around(turned)), "{count} points");
                let simple = outline.whole.placed(&to_world).size();
                let most = if is_upright || count == 1 { 1.001 } else { 0.9 };
                assert!(placed.size() < most * simple, "{count} points: {placed:?}");
            }
        }
    }

    #[test]
    fn placed_forks_name_the_same_things() {
        let items = things(300);
        let forks = Forks::over_triangles(&items, PER_LEAF, 40);
        for (fork, placed) in forks.list.iter().zip(forks.placed(1000, 77)) {
            for ((branch, sides), (moved, same_sides)) in fork.boxes().zip(placed.boxes()) {
                let first = if branch.is_fork() { 1000 } else { 77 };
                assert_eq!(moved.place(), first + branch.place());
                assert_eq!((moved.count(), same_sides), (branch.count(), sides));
            }
            assert_eq!(fork.boxes().count(), placed.boxes().count());
        }
    }
}
