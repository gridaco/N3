//! Box trees over triangles or placed shapes. A ray that misses a box misses all that is in
//! it, so it only looks at a few of them.
//!
//! However things lie, building a tree takes a time that grows with their number and hardly
//! faster: ten thousand copies in one place are nothing special, and neither is a long row.

use bytemuck::{Pod, Zeroable};
use glam::{Affine3A, Vec3, Vec3A};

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
        let sides = [self.low, self.high];
        Self::around((0..8).map(|corner| {
            let [x, y, z] = [0, 1, 2].map(|axis| sides[corner >> axis & 1][axis]);
            to_world.transform_point3a(Vec3A::new(x, y, z))
        }))
    }

    pub fn with(self, other: Self) -> Self {
        Self {
            low: self.low.min(other.low),
            high: self.high.max(other.high),
        }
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

/// Matches `TreeNode` in `trace_software.wgsl`.
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
#[repr(C)]
pub(crate) struct TreeNode {
    low: Vec3,
    /// Leaf: how many items it holds. Zero: an inner node.
    count: u32,
    high: Vec3,
    /// Leaf: its first item. Inner node: the first of its two children, which are neighbors.
    first: u32,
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

    fn is_leaf(&self) -> bool {
        self.count > 0
    }

    fn children(&self) -> [usize; 2] {
        [self.first as usize, self.first as usize + 1]
    }

    /// The same node after items and nodes were moved to another place.
    pub fn shifted(self, items: usize, nodes: usize) -> Self {
        let shift = if self.is_leaf() { items } else { nodes };
        Self {
            first: self.first + shift as u32,
            ..self
        }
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
    /// often than it is built, so it is worth some more work. No leaf lies deeper than `levels`.
    pub fn over_triangles(items: &[Cuboid], per_leaf: u32, levels: u32) -> Self {
        let mut tree = Self::joined(items).packed(per_leaf);
        tree.improve();
        tree.or_balanced(items, per_leaf, levels)
    }

    /// For the objects of a scene, with one in each leaf. This happens after every move.
    /// Children come after their parents.
    pub fn over_objects(items: &[Cuboid], levels: u32) -> Self {
        Self::joined(items).or_balanced(items, 1, levels)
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

    fn or_balanced(self, items: &[Cuboid], per_leaf: u32, levels: u32) -> Self {
        if self.fits(0, levels) {
            self
        } else {
            Self::balanced(items, per_leaf)
        }
    }

    /// Joins neighbors again and again until one box holds everything. Trees are best when
    /// only those are joined that prefer each other to all others nearby: "Parallel
    /// Locally-Ordered Clustering" by Meister and Bittner.
    fn joined(items: &[Cuboid]) -> Self {
        /// How many neighbors to look at on both sides. Real scenes gain nothing from more.
        const REACH: usize = 2;
        if items.is_empty() {
            // An inner node that is its own child. The shader takes it as "nothing here".
            return Self {
                nodes: vec![TreeNode::zeroed()],
                order: Vec::new(),
            };
        }
        let order = along_a_curve(items);
        let mut row: Vec<TreeNode> = (order.iter().enumerate())
            .map(|(place, item)| TreeNode::new(items[*item as usize], 1, place))
            .collect();
        // Filled from the end, so that children come after their parents.
        let mut nodes = vec![TreeNode::zeroed(); 2 * row.len() - 1];
        let mut free = nodes.len();
        // Along the curve, direct neighbors are good enough for a start.
        let mut reach = 1;
        while row.len() > 1 {
            let partners = partners(&row, reach);
            let mut next = Vec::with_capacity(row.len());
            for (one, two) in partners.into_iter().enumerate() {
                if two == NOBODY {
                    next.push(row[one]);
                } else if one < two {
                    free -= 2;
                    nodes[free] = row[one];
                    nodes[free + 1] = row[two];
                    let both = row[one].cuboid().with(row[two].cuboid());
                    next.push(TreeNode::new(both, 0, free));
                }
            }
            row = next;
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
    fn balanced(items: &[Cuboid], per_leaf: u32) -> Self {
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
const NOBODY: usize = usize::MAX;

/// Who should be joined with whom.
fn partners(row: &[TreeNode], reach: usize) -> Vec<usize> {
    let size = |one: usize, two: usize| row[one].cuboid().with(row[two].cuboid()).size();
    // For each, the neighbor with which it makes the smallest box. Copies in a row are all
    // equally good, so they are counted off in twos.
    let mut favorites: Vec<(f32, usize)> = (0..row.len())
        .map(|one| {
            let two = if one ^ 1 < row.len() {
                one ^ 1
            } else {
                one - 1
            };
            (size(one, two), two)
        })
        .collect();
    for step in 1..=reach {
        for two in step..row.len() {
            let one = two - step;
            let size = size(one, two);
            if size < favorites[one].0 {
                favorites[one] = (size, two);
            }
            if size < favorites[two].0 {
                favorites[two] = (size, one);
            }
        }
    }
    let mut partners: Vec<usize> = (favorites.iter().enumerate())
        .map(|(one, &(_, two))| if favorites[two].1 == one { two } else { NOBODY })
        .collect();
    // When each is larger than the one before, all prefer the one before, and only the first
    // two agree. To get on, it has to be enough that one of them wants to.
    let alone = partners.iter().filter(|two| **two == NOBODY).count();
    if alone > row.len() / 4 * 3 {
        for (one, &(_, two)) in favorites.iter().enumerate() {
            if partners[one] == NOBODY && partners[two] == NOBODY {
                partners[one] = two;
                partners[two] = one;
            }
        }
    }
    partners
}

/// The items in the order in which a curve meets their middles that stays in one
/// neighborhood for as long as it can.
fn along_a_curve(items: &[Cuboid]) -> Vec<u32> {
    let all = Cuboid::around(items.iter().map(Cuboid::middle));
    let steps = (1 << 21) as f32 / (all.high - all.low).max_element().max(f32::MIN_POSITIVE);
    let mut places: Vec<(u64, u32)> = (items.iter().zip(0..))
        .map(|(item, index)| {
            let [x, y, z] = ((item.middle() - all.low) * steps).to_array();
            let place = [x, y, z].map(|steps| spread((steps as u64).min((1 << 21) - 1)));
            (place[0] | place[1] << 1 | place[2] << 2, index)
        })
        .collect();
    places.sort_unstable();
    places.into_iter().map(|(_, index)| index).collect()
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
mod tests {
    use super::*;

    const LEVELS: u32 = 40;
    const PER_LEAF: u32 = 8;

    /// Numbers from 0 to 1 that look like chance.
    fn chance(seed: u32) -> f32 {
        let mixed = (seed ^ seed >> 16).wrapping_mul(0x45d9_f3b5);
        (mixed ^ mixed >> 15).wrapping_mul(0x2c1b_3c6d) as f32 / u32::MAX as f32
    }

    fn at(middle: Vec3A, sides: Vec3A) -> Cuboid {
        Cuboid::around([middle - 0.5 * sides, middle + 0.5 * sides])
    }

    /// Things of very different sizes, crumbs and long planks, in all directions.
    fn things(count: u32) -> Vec<Cuboid> {
        let random = |i| Vec3A::new(chance(3 * i), chance(3 * i + 1), chance(3 * i + 2));
        (0..count)
            .map(|i| at(30.0 * random(2 * i), 10.0 * random(2 * i + 1).powf(9.0)))
            .collect()
    }

    /// Every item is in exactly one leaf, and every box is the smallest around all that is
    /// below it.
    fn check(tree: &Tree, items: &[Cuboid], per_leaf: u32) {
        let mut seen = vec![0; items.len()];
        let mut todo = vec![0];
        let mut nodes = 0;
        while let Some(index) = todo.pop() {
            let node: &TreeNode = &tree.nodes[index];
            nodes += 1;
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
        for count in [1, 2, 3, 7, 100, 3000] {
            let items = things(count);
            check(&Tree::over_objects(&items, LEVELS), &items, 1);
            check(&Tree::balanced(&items, 1), &items, 1);
            let tree = Tree::over_triangles(&items, PER_LEAF, LEVELS);
            check(&tree, &items, PER_LEAF);
            check(&Tree::balanced(&items, PER_LEAF), &items, PER_LEAF);
        }
        let nothing = Tree::over_objects(&[], LEVELS);
        assert_eq!((nothing.nodes.len(), nothing.nodes[0].count), (1, 0));
        assert!(nothing.order.is_empty());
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
            let tree = Tree::over_objects(&items, LEVELS);
            check(&tree, &items, 1);
            assert_eq!(levels(&tree), 18);
        }
    }

    /// Here everybody prefers the neighbor before them.
    #[test]
    fn things_that_grow_are_joined_as_well() {
        let eased = |i| at(Vec3A::new((i * i) as f32 * 1e-3, 0.0, 0.0), Vec3A::ONE);
        let items: Vec<Cuboid> = (0..30_000).map(eased).collect();
        let tree = Tree::over_objects(&items, LEVELS);
        check(&tree, &items, 1);
        assert!(levels(&tree) < 25, "{}", levels(&tree));
    }

    #[test]
    fn no_items_make_a_deep_tree() {
        // Each lies within the next.
        let shell = |i| at(Vec3A::ZERO, Vec3A::splat(1.0 + 0.01 * i as f32));
        let shells: Vec<Cuboid> = (0..5000).map(shell).collect();
        let mut deep = Tree::joined(&shells);
        deep.improve();
        assert!(!deep.fits(0, LEVELS), "not a hard case");
        let tree = Tree::over_triangles(&shells, PER_LEAF, LEVELS);
        assert!(tree.fits(0, 11), "5000 items need 11 levels");
        check(&tree, &shells, PER_LEAF);
    }
}
