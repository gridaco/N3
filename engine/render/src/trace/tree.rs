//! Box trees over triangles or placed shapes. A ray that misses a box misses all that is in
//! it, so it only looks at a few of them.
//!
//! However things lie, building a tree takes a time that grows with their number and hardly
//! faster: ten thousand copies in one place are nothing special, and neither is a long row.

use bytemuck::Zeroable;
use glam::{Affine3A, Vec3, Vec3A};

use crate::threads::{cut, each, share, sort, sum};

/// The smallest upright box around something.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Cuboid {
    pub low: Vec3A,
    pub high: Vec3A,
}

impl Cuboid {
    pub const NOTHING: Self = Self {
        low: Vec3A::INFINITY,
        high: Vec3A::NEG_INFINITY,
    };

    pub fn around(points: impl IntoIterator<Item = Vec3A>) -> Self {
        points.into_iter().fold(Self::NOTHING, |sum, point| Self {
            low: sum.low.min(point),
            high: sum.high.max(point),
        })
    }

    /// The box around this one after it was placed.
    pub fn placed(&self, to_world: &Affine3A) -> Self {
        /// By how much rounding could make it too small, as a share of the numbers on the way.
        const SLACK: f32 = 6.0 * f32::EPSILON;
        let lengths = to_world.matrix3.abs();
        let (middle, half) = (self.middle(), 0.5 * self.high - 0.5 * self.low);
        let numbers = lengths * (middle.abs() + half) + to_world.translation.abs();
        let middle = to_world.transform_point3a(middle);
        let half = lengths * half + SLACK * numbers;
        Self {
            low: middle - half,
            high: middle + half,
        }
    }

    pub fn with(self, other: Self) -> Self {
        Self {
            low: self.low.min(other.low),
            high: self.high.max(other.high),
        }
    }

    pub fn holds(&self, other: &Self) -> bool {
        (self.low.cmple(other.low) & self.high.cmpge(other.high)).all()
    }

    fn middle(&self) -> Vec3A {
        0.5 * self.low + 0.5 * self.high
    }

    /// Half its surface. The chance that a ray meets it grows with that.
    pub fn size(&self) -> f32 {
        let sides = self.high - self.low;
        sides.dot(Vec3A::new(sides.y, sides.z, sides.x))
    }
}

/// As small as it can be, because there are millions of them.
#[derive(Debug, Clone, Copy, Zeroable)]
pub(crate) struct TreeNode {
    low: Vec3,
    /// Leaf: how many items it holds. Zero: an inner node.
    pub count: u32,
    high: Vec3,
    /// Leaf: its first item. Inner node: the first of its two children, which are neighbors.
    pub first: u32,
}

impl TreeNode {
    fn new(cuboid: Cuboid, count: u32, first: usize) -> Self {
        Self {
            low: cuboid.low.into(),
            count,
            high: cuboid.high.into(),
            first: first as u32,
        }
    }

    pub fn cuboid(&self) -> Cuboid {
        Cuboid {
            low: self.low.into(),
            high: self.high.into(),
        }
    }

    pub fn is_leaf(&self) -> bool {
        self.count > 0
    }

    pub fn children(&self) -> [usize; 2] {
        [self.first as usize, self.first as usize + 1]
    }
}

#[derive(Debug, Clone, Copy)]
pub(crate) enum Below {
    Nodes([usize; 2]),
    Item(u32),
}

/// A box tree. The root is the first node. Leaves hold a range of `order`, which names the
/// items.
#[derive(Debug, Clone)]
pub(crate) struct Tree {
    pub nodes: Vec<TreeNode>,
    pub order: Vec<u32>,
}

impl Tree {
    /// For the triangles of a shape, with a few of them in each leaf. It is searched far more
    /// often than it is built, so it is worth some more work.
    pub fn over_triangles(items: &[Cuboid], per_leaf: u32) -> Self {
        let mut tree = Self::joined(items).packed(per_leaf);
        tree.improve();
        tree
    }

    /// With one item in each leaf, and no leaf deeper than `levels`. Children come after their
    /// parents.
    pub fn with_levels(items: &[Cuboid], levels: u32) -> Self {
        let tree = Self::joined(items);
        if tree.fits(0, levels) {
            tree
        } else {
            Self::balanced(items, 1)
        }
    }

    /// What is below a node of a tree with one item in each leaf.
    pub fn below(&self, node: usize) -> Below {
        let node = &self.nodes[node];
        if node.is_leaf() {
            Below::Item(self.order[node.first as usize])
        } else {
            Below::Nodes(node.children())
        }
    }

    /// For the objects of a scene, which is needed anew after every move, so it has to be quick.
    /// There is one in each leaf.
    ///
    /// Joins neighbors again and again until one box holds everything. Trees are best when
    /// only those are joined that prefer each other to all others nearby: "Parallel
    /// Locally-Ordered Clustering" by Meister and Bittner.
    pub fn joined(items: &[Cuboid]) -> Self {
        /// How many neighbors to look at on both sides. Real scenes gain nothing from more.
        const REACH: usize = 2;
        if items.is_empty() {
            // An inner node that is its own child. Only the empty order says what it is.
            return Self {
                nodes: vec![TreeNode::zeroed()],
                order: Vec::new(),
            };
        }
        let order = along_a_curve(items);
        let leaf = |place| TreeNode::new(items[order[place] as usize], 1, place);
        let mut row: Vec<TreeNode> = each(order.len(), leaf);
        // Filled from the end, so that children come after their parents.
        let mut nodes = vec![TreeNode::zeroed(); 2 * row.len() - 1];
        // Along the curve, direct neighbors are good enough for a start.
        let mut reach = 1;
        while row.len() > 1 {
            // What is in the row needs a place, and so does all that will be above it.
            let free = 2 * row.len() - 1;
            row = joined_with(&partners(&row, reach), &row, &mut nodes[..free]);
            reach = REACH;
        }
        nodes[0] = row[0];
        Self { nodes, order }
    }

    /// Makes one leaf of several where that is less work for a ray. Children have to come
    /// after their parents.
    fn packed(&self, per_leaf: u32) -> Self {
        /// A step from box to box takes as long as looking at so many items.
        const STEP: f32 = 3.0;
        // How many items there are below each node, how much work they are for all rays that
        // meet the box, and whether to make a leaf of them.
        let mut plans = vec![(0, 0.0, false); self.nodes.len()];
        for (at, node) in self.nodes.iter().enumerate().rev() {
            let size = node.cuboid().size();
            plans[at] = if node.is_leaf() {
                (node.count, size * node.count as f32, true)
            } else {
                let [one, two] = node.children().map(|child| plans[child]);
                let count = one.0 + two.0;
                let apart = STEP * size + one.1 + two.1;
                let together = size * count as f32;
                if count <= per_leaf && together <= apart {
                    (count, together, true)
                } else {
                    (count, apart, false)
                }
            };
        }
        let mut packed = Self {
            nodes: vec![self.nodes[0]],
            order: Vec::with_capacity(self.order.len()),
        };
        // Depth first, so that what belongs together lies close together.
        let mut todo = vec![(0, 0)];
        while let Some((from, to)) = todo.pop() {
            let (count, _, is_leaf) = plans[from];
            let cuboid = self.nodes[from].cuboid();
            if is_leaf {
                packed.nodes[to] = TreeNode::new(cuboid, count, packed.order.len());
                self.gather(from, &mut packed.order);
            } else {
                let [one, two] = self.nodes[from].children();
                let first = packed.nodes.len();
                packed.nodes[to] = TreeNode::new(cuboid, 0, first);
                packed.nodes.extend([TreeNode::zeroed(); 2]);
                todo.extend([(two, first + 1), (one, first)]);
            }
        }
        packed
    }

    /// All items below a node.
    fn gather(&self, node: usize, items: &mut Vec<u32>) {
        let mut todo = vec![node];
        while let Some(at) = todo.pop() {
            let node = &self.nodes[at];
            if node.is_leaf() {
                let first = node.first as usize;
                items.extend(&self.order[first..first + node.count as usize]);
            } else {
                todo.extend(node.children());
            }
        }
    }

    /// Takes the largest parts of the tree out, one by one, and puts each back where the boxes
    /// around it grow least: "Fast Insertion-Based Optimization of Bounding Volume
    /// Hierarchies" by Bittner, Hapala and Havran.
    fn improve(&mut self) {
        /// The largest nodes matter most. In the first round it is the turn of this share of all
        /// of them, and of fewer and fewer later on.
        const SHARE: f64 = 0.08;
        const ROUNDS: usize = 4;
        let mut parents = vec![0; self.nodes.len()];
        for (at, node) in self.nodes.iter().enumerate() {
            if !node.is_leaf() {
                for child in node.children() {
                    parents[child] = at as u32;
                }
            }
        }
        let most = (SHARE * self.nodes.len() as f64) as usize;
        if most == 0 {
            return;
        }
        let size = |nodes: &[TreeNode], at: u32| nodes[at as usize].cuboid().size();
        let mut largest: Vec<u32> = (1..self.nodes.len() as u32).collect();
        for round in 0..ROUNDS {
            let count = (most / (2 * round + 1)).max(1);
            let by_size =
                |a: &u32, b: &u32| size(&self.nodes, *b).total_cmp(&size(&self.nodes, *a));
            largest.select_nth_unstable_by(count - 1, by_size);
            largest[..count].sort_unstable_by(by_size);
            for &node in &largest[..count] {
                let node = node as usize;
                if let Some(to) = self.better_place(&parents, node) {
                    self.put(&mut parents, node, to);
                }
            }
        }
    }

    /// Next to which other node this one would make the boxes around it smaller.
    fn better_place(&self, parents: &[u32], node: usize) -> Option<usize> {
        /// Where everything overlaps, too many places could be better to look at all of them.
        const MOST_LOOKS: usize = 100;
        let size = |at: usize| self.nodes[at].cuboid().size();
        let own = self.nodes[node].cuboid();
        let own_size = own.size();
        let parent = parents[node] as usize;
        let sibling = sibling(node);
        let mut best = (0.0, None);
        // What all boxes on the way up save when the node leaves them.
        let mut saved = size(parent);
        // The box that is left there.
        let mut rest = self.nodes[sibling].cuboid();
        let mut looks = 0;
        let mut todo = Vec::with_capacity(64);
        let (mut beside, mut above) = (sibling, parent);
        loop {
            // Down again on the other side.
            todo.push((saved, beside));
            while let Some((saved, at)) = todo.pop() {
                // What is around both of them is at least as large as the node itself.
                if saved - own_size <= best.0 || looks > MOST_LOOKS {
                    continue;
                }
                looks += 1;
                let both = own.with(self.nodes[at].cuboid()).size();
                let gain = saved - both;
                if gain > best.0 {
                    best = (gain, Some(at));
                }
                if !self.nodes[at].is_leaf() {
                    let saved = gain + size(at);
                    todo.extend(self.nodes[at].children().map(|child| (saved, child)));
                }
            }
            if above != parent {
                rest = rest.with(self.nodes[beside].cuboid());
                saved += size(above) - rest.size();
            }
            if above == 0 || looks > MOST_LOOKS {
                break;
            }
            beside = self::sibling(above);
            above = parents[above] as usize;
        }
        best.1
    }

    /// Takes a node from its place and puts it beside another one.
    fn put(&mut self, parents: &mut [u32], node: usize, to: usize) {
        let sibling = sibling(node);
        let parent = parents[node] as usize;
        // The sibling takes the place of the parent. That leaves two free places, next to each
        // other: the node stays in one, and `to` moves into the other.
        let moved = self.nodes[to];
        self.nodes[parent] = self.nodes[sibling];
        self.nodes[sibling] = moved;
        self.nodes[to] = TreeNode::new(moved.cuboid(), 0, node.min(sibling));
        for at in [parent, sibling, to] {
            if !self.nodes[at].is_leaf() {
                for child in self.nodes[at].children() {
                    parents[child] = at as u32;
                }
            }
        }
        for start in [to, parent] {
            let mut at = start;
            loop {
                if !self.nodes[at].is_leaf() {
                    let children = self.nodes[at].children();
                    let [one, two] = children.map(|child| self.nodes[child].cuboid());
                    self.nodes[at] = TreeNode::new(one.with(two), 0, children[0]);
                }
                if at == 0 {
                    break;
                }
                at = parents[at] as usize;
            }
        }
    }

    /// Halves the items again and again. Slower to search than a good tree, but it
    /// never gets deep, whatever the items look like.
    pub fn balanced(items: &[Cuboid], per_leaf: u32) -> Self {
        let mut tree = Self {
            nodes: vec![TreeNode::zeroed()],
            order: (0..items.len() as u32).collect(),
        };
        let mut todo = vec![(0, 0..items.len())];
        while let Some((node, range)) = todo.pop() {
            let part = &mut tree.order[range.clone()];
            let around =
                (part.iter()).fold(Cuboid::NOTHING, |sum, item| sum.with(items[*item as usize]));
            if range.len() <= per_leaf as usize {
                tree.nodes[node] = TreeNode::new(around, range.len() as u32, range.start);
                continue;
            }
            let axis = (around.high - around.low).max_position();
            let middle = |item: &u32| items[*item as usize].middle()[axis];
            let half = range.len() / 2;
            part.select_nth_unstable_by(half, |a, b| middle(a).total_cmp(&middle(b)));
            let children = tree.nodes.len();
            tree.nodes[node] = TreeNode::new(around, 0, children);
            tree.nodes.extend([TreeNode::zeroed(); 2]);
            todo.push((children, range.start..range.start + half));
            todo.push((children + 1, range.start + half..range.end));
        }
        tree
    }

    /// Whether no leaf below a node lies deeper than `levels`.
    fn fits(&self, node: usize, levels: u32) -> bool {
        let node = &self.nodes[node];
        levels > 0
            && (node.is_leaf()
                || node
                    .children()
                    .iter()
                    .all(|child| self.fits(*child, levels - 1)))
    }
}

/// Children lie next to each other, behind the root.
fn sibling(node: usize) -> usize {
    ((node - 1) ^ 1) + 1
}

/// Waits for the next round.
const NOBODY: u32 = u32::MAX;

/// Who should be joined with whom.
fn partners(row: &[TreeNode], reach: usize) -> Vec<u32> {
    let size = |one: usize, two: usize| row[one].cuboid().with(row[two].cuboid()).size();
    // For each, the neighbor with which it makes the smallest box. Copies in a row are all
    // equally good, so they are counted off in twos.
    let favorites = each(row.len(), |one| {
        let first = if one ^ 1 < row.len() {
            one ^ 1
        } else {
            one - 1
        };
        let mut favorite = (size(one, first), first);
        for step in 1..=reach {
            let before = one.checked_sub(step);
            let behind = Some(one + step).filter(|two| *two < row.len());
            for two in before.into_iter().chain(behind) {
                let size = size(one, two);
                if size < favorite.0 {
                    favorite = (size, two);
                }
            }
        }
        favorite.1 as u32
    });
    let mut partners = each(row.len(), |one| {
        let two = favorites[one];
        if favorites[two as usize] == one as u32 {
            two
        } else {
            NOBODY
        }
    });
    // When each is larger than the one before, all prefer the one before, and only the first
    // two agree. To get on, it has to be enough that one of them wants to.
    let alone = partners.iter().filter(|two| **two == NOBODY).count();
    if alone > row.len() / 4 * 3 {
        for (one, &two) in favorites.iter().enumerate() {
            if partners[one] == NOBODY && partners[two as usize] == NOBODY {
                partners[one] = two;
                partners[two as usize] = one as u32;
            }
        }
    }
    partners
}

/// The row after this one, with one node for each pair of partners. The two that such a node leads to
/// go to the end of the free places.
fn joined_with(partners: &[u32], row: &[TreeNode], free: &mut [TreeNode]) -> Vec<TreeNode> {
    /// How much of the row a thread takes at a time.
    const PART: usize = 1 << 13;
    let is_first = |one: usize, two: u32| two != NOBODY && one < two as usize;
    let parts = row.len().div_ceil(PART);
    let within = |part: usize| part * PART..row.len().min((part + 1) * PART);
    // How many pairs begin in each part, and how many nodes there have nobody.
    let counts = share(0..parts, |part| {
        within(part).fold((0, 0), |(pairs, alone), one| {
            let two = partners[one];
            let is_pair = usize::from(is_first(one, two));
            (pairs + is_pair, alone + usize::from(two == NOBODY))
        })
    });
    let pairs = || counts.iter().map(|(pairs, _)| 2 * pairs);
    let nodes = || counts.iter().map(|(pairs, alone)| pairs + alone);
    let mut next = vec![TreeNode::zeroed(); nodes().sum()];
    let mut start = free.len() - pairs().sum::<usize>();
    let places = cut(&mut free[start..], pairs()).into_iter().map(|places| {
        let first = start;
        start += places.len();
        (first, places)
    });
    let jobs = (0..parts).zip(places).zip(cut(&mut next, nodes()));
    share(jobs, |((part, (first, places)), next)| {
        let mut places = (first..).step_by(2).zip(places.as_chunks_mut::<2>().0);
        let mut next = next.iter_mut();
        for one in within(part) {
            let two = partners[one];
            let node = if two == NOBODY {
                row[one]
            } else if is_first(one, two) {
                let (place, pair) = places.next().expect("they were counted");
                *pair = [row[one], row[two as usize]];
                let [one, two] = pair.map(|node| node.cuboid());
                TreeNode::new(one.with(two), 0, place)
            } else {
                continue;
            };
            *next.next().expect("they were counted") = node;
        }
    });
    next
}

/// The items in the order in which a curve meets their middles that stays in one
/// neighborhood for as long as it can.
fn along_a_curve(items: &[Cuboid]) -> Vec<u32> {
    let places = by_position(items.len(), |index| items[index].middle());
    each(items.len(), |i| places[i].1)
}

/// Morton order without having to keep every box in memory at once.
fn by_position(count: usize, center: impl Fn(usize) -> Vec3A + Sync) -> Vec<(u64, u32)> {
    let middle = |item: usize| Cuboid::around([center(item)]);
    let all = sum(count, middle, Cuboid::NOTHING, Cuboid::with);
    let steps = (1 << 21) as f32 / (all.high - all.low).max_element().max(f32::MIN_POSITIVE);
    let mut places: Vec<(u64, u32)> = each(count, |index| {
        let [x, y, z] = ((center(index) - all.low) * steps).to_array();
        let place = [x, y, z].map(|steps| spread((steps as u64).min((1 << 21) - 1)));
        (place[0] | place[1] << 1 | place[2] << 2, index as u32)
    });
    sort(&mut places);
    places
}

/// Break at cell boundaries. A fixed number of items per piece often joins
/// distant ends of neighboring cells, giving them large overlapping boxes.
pub(super) fn blocks(
    count: usize,
    center: impl Fn(usize) -> Vec3A + Sync,
) -> (Vec<u32>, Vec<std::ops::Range<usize>>) {
    fn divide(places: &[(u64, u32)], start: usize, parts: &mut Vec<std::ops::Range<usize>>) {
        if places.len() <= 65536 {
            parts.push(start..start + places.len());
            return;
        }
        let different = places[0].0 ^ places[places.len() - 1].0;
        let split = if different == 0 {
            places.len() / 2
        } else {
            let bit = 1u64 << (63 - different.leading_zeros());
            places.partition_point(|(key, _)| key & bit == 0)
        };
        divide(&places[..split], start, parts);
        divide(&places[split..], start + split, parts);
    }
    let places = by_position(count, center);
    let mut parts = Vec::new();
    divide(&places, 0, &mut parts);
    (each(count, |i| places[i].1), parts)
}

/// Leaves room for two more between any two of 21 bits.
fn spread(bits: u64) -> u64 {
    let bits = (bits | bits << 32) & 0x001f_0000_0000_ffff;
    let bits = (bits | bits << 16) & 0x001f_0000_ff00_00ff;
    let bits = (bits | bits << 8) & 0x100f_00f0_0f00_f00f;
    let bits = (bits | bits << 4) & 0x10c3_0c30_c30c_30c3;
    (bits | bits << 2) & 0x1249_2492_4924_9249
}

#[cfg(test)]
pub(super) mod testing {
    use super::*;

    /// Numbers from 0 to 1 that look like chance.
    pub fn chance(seed: u32) -> f32 {
        let mixed = (seed ^ seed >> 16).wrapping_mul(0x45d9_f3b5);
        (mixed ^ mixed >> 15).wrapping_mul(0x2c1b_3c6d) as f32 / u32::MAX as f32
    }

    pub fn at(middle: Vec3A, sides: Vec3A) -> Cuboid {
        Cuboid::around([middle - 0.5 * sides, middle + 0.5 * sides])
    }

    /// Things of very different sizes, crumbs and long planks, in all directions.
    pub fn things(count: u32) -> Vec<Cuboid> {
        let random = |i| Vec3A::new(chance(3 * i), chance(3 * i + 1), chance(3 * i + 2));
        (0..count)
            .map(|i| at(30.0 * random(2 * i), 10.0 * random(2 * i + 1).powf(9.0)))
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use glam::Mat3A;

    use super::testing::{at, chance, things};
    use super::*;

    const PER_LEAF: u32 = 8;

    /// Every item is in exactly one leaf, and every box is the smallest around all that is
    /// below it.
    fn check(tree: &Tree, items: &[Cuboid], per_leaf: u32) {
        let mut seen = vec![0; items.len()];
        let mut todo = vec![0];
        let mut nodes = 0;
        while let Some(index) = todo.pop() {
            let node: &TreeNode = &tree.nodes[index];
            nodes += 1;
            // This would never end if they led in a circle.
            assert!(nodes <= tree.nodes.len(), "a node that is found twice");
            let inside: Vec<Cuboid> = if node.is_leaf() {
                assert!(node.count <= per_leaf);
                let first = node.first as usize;
                let items_here = &tree.order[first..first + node.count as usize];
                items_here
                    .iter()
                    .map(|&item| {
                        seen[item as usize] += 1;
                        items[item as usize]
                    })
                    .collect()
            } else {
                todo.extend(node.children());
                node.children().map(|i| tree.nodes[i].cuboid()).to_vec()
            };
            let around = inside.into_iter().fold(Cuboid::NOTHING, Cuboid::with);
            assert_eq!(node.cuboid(), around);
        }
        assert_eq!(nodes, tree.nodes.len(), "a node that nobody finds");
        let once = seen.iter().all(|&times| times == 1);
        assert!(once, "lost or doubled items");
    }

    /// Boxes that a ray looks into on average when it meets the first one, and items.
    fn work(tree: &Tree) -> f32 {
        let all = tree.nodes[0].cuboid().size();
        let work = |node: &TreeNode| node.cuboid().size() / all * node.count.max(1) as f32;
        tree.nodes.iter().map(work).sum()
    }

    fn levels(tree: &Tree) -> u32 {
        (1..).find(|&levels| tree.fits(0, levels)).unwrap()
    }

    #[test]
    fn trees_hold_every_item() {
        // Several threads make the last one.
        for count in [1, 2, 3, 7, 100, 3000, 30_000] {
            let items = things(count);
            check(&Tree::joined(&items), &items, 1);
            check(&Tree::balanced(&items, 1), &items, 1);
            check(&Tree::over_triangles(&items, PER_LEAF), &items, PER_LEAF);
            check(&Tree::balanced(&items, PER_LEAF), &items, PER_LEAF);
        }
        let nothing = Tree::joined(&[]);
        assert_eq!((nothing.nodes.len(), nothing.nodes[0].count), (1, 0));
        assert!(nothing.order.is_empty());
    }

    /// So the same scene gives the same picture on every computer.
    #[test]
    fn trees_do_not_depend_on_how_many_threads_make_them() {
        let items = things(50_000);
        let alone = rayon::ThreadPoolBuilder::new().num_threads(1).build();
        let [one, many] = [
            alone.unwrap().install(|| Tree::joined(&items)),
            Tree::joined(&items),
        ];
        assert_eq!(one.order, many.order);
        let nodes = |tree: &Tree| -> Vec<_> {
            let nodes = tree.nodes.iter();
            nodes
                .map(|node| (node.cuboid(), node.count, node.first))
                .collect()
        };
        assert!(nodes(&one) == nodes(&many));
    }

    /// Also far away, where numbers are rounded to centimeters.
    #[test]
    fn a_placed_box_holds_what_is_in_it() {
        for (i, item) in (0..).zip(things(300)) {
            let random = |j| 2.0 * chance(1000 + 12 * i + j) - 1.0;
            let place = 10_f32.powi(i as i32 % 7) * Vec3A::new(random(9), random(10), random(11));
            let to_world = Affine3A {
                matrix3: Mat3A::from_cols_array(&std::array::from_fn(|j| random(j as u32))),
                translation: place,
            };
            let placed = item.placed(&to_world);
            let exact = glam::DAffine3 {
                matrix3: to_world.matrix3.as_dmat3(),
                translation: place.as_dvec3(),
            };
            let sides = [item.low, item.high];
            let mut around = [glam::DVec3::INFINITY, glam::DVec3::NEG_INFINITY];
            for corner in 0..8 {
                let corner = [0, 1, 2].map(|axis| f64::from(sides[corner >> axis & 1][axis]));
                let corner = exact.transform_point3(corner.into());
                around = [around[0].min(corner), around[1].max(corner)];
            }
            let [low, high] = [placed.low, placed.high].map(|side| side.as_dvec3());
            assert!(low.cmple(around[0]).all() && high.cmpge(around[1]).all());
            let numbers = place.abs().max_element() + item.high.abs().max_element();
            let most = 3e-6 * f64::from(numbers);
            assert!((around[0] - low).max_element() < most);
            assert!((high - around[1]).max_element() < most);
        }
    }

    #[test]
    fn each_step_makes_a_tree_better() {
        let items = things(20_000);
        let halved = Tree::balanced(&items, 1);
        let joined = Tree::joined(&items);
        assert!(work(&joined) < 0.8 * work(&halved));
        let mut improved = joined.clone();
        improved.improve();
        assert!(work(&improved) < 0.98 * work(&joined));
        let packed = joined.packed(PER_LEAF);
        assert!(packed.nodes.len() < joined.nodes.len() / 2);
    }

    /// Copies are often in one place or in a row. When only two of them are joined at a time,
    /// this test takes many minutes.
    #[test]
    fn copies_make_a_perfect_tree() {
        const COUNT: u32 = 1 << 17;
        let heap: Vec<Cuboid> = (0..COUNT).map(|_| at(Vec3A::ONE, Vec3A::ONE)).collect();
        let row: Vec<Cuboid> = (0..COUNT)
            .map(|i| at(Vec3A::new(1.5 * i as f32, 0.0, 0.0), Vec3A::ONE))
            .collect();
        let speck: Vec<Cuboid> = (0..COUNT).map(|_| at(Vec3A::ZERO, Vec3A::ZERO)).collect();
        let far: Vec<Cuboid> = (0..COUNT)
            .map(|i| at(Vec3A::splat(1e30 * i as f32), Vec3A::ONE))
            .collect();
        for items in [heap, row, speck, far] {
            let tree = Tree::joined(&items);
            check(&tree, &items, 1);
            assert_eq!(levels(&tree), 18);
        }
    }

    /// Here everybody prefers the neighbor before them.
    #[test]
    fn things_that_grow_are_joined_as_well() {
        let eased = |i| at(Vec3A::new((i * i) as f32 * 1e-3, 0.0, 0.0), Vec3A::ONE);
        let items: Vec<Cuboid> = (0..30_000).map(eased).collect();
        let tree = Tree::joined(&items);
        check(&tree, &items, 1);
        assert!(levels(&tree) < 25, "{}", levels(&tree));
    }

    #[test]
    fn no_items_make_a_deep_tree() {
        // Each lies within the next.
        let shell = |i| at(Vec3A::ZERO, Vec3A::splat(1.0 + 0.01 * i as f32));
        let shells: Vec<Cuboid> = (0..5000).map(shell).collect();
        // So many levels hold twice as many.
        let most = 14;
        assert!(levels(&Tree::joined(&shells)) > most, "not a hard case");
        let tree = Tree::with_levels(&shells, most);
        assert!(levels(&tree) <= most);
        check(&tree, &shells, 1);
    }
}
