//! The trees over the objects of a scene, and what the graphics card has to hear when some of
//! them change.
//!
//! A new tree over a million objects takes a tenth of a second. That is too long while somebody
//! moves one of them. So the large tree stays, and only the boxes around what moved change. What
//! goes further away, and what is new, is in a second tree. That is small, and made again each
//! time.

use std::ops::Range;

use crate::gpu::parts;
use crate::marks::Marks;

use super::forks::{Fork, Forks};
use super::tree::Cuboid;

/// Each object has a row in the card's list of placed objects, and keeps it when it moves.
#[derive(Debug)]
pub(super) struct ObjectTrees {
    /// The large tree. Each of its leaves leads to one row.
    large: Vec<Fork>,
    /// The fork above each of these. It comes earlier in the list. The root names itself.
    above: Vec<u32>,
    /// See [`Forks::most_waiting`].
    large_waiting: u32,
    /// The small tree. Each of its leaves leads to one of `loose`.
    small: Forks,
    /// The rows of the objects in the small tree.
    loose: Vec<u32>,
    rows: Vec<Row>,
    /// Those of them that no object has.
    free: Vec<u32>,
    /// The row of each object, by its number. [`NONE`] when there is no such object.
    row_of: Vec<u32>,
    /// How many objects came, went, or left the large tree since that was new.
    strays: usize,
}

#[derive(Debug, Clone, Copy)]
struct Row {
    /// [`NONE`] when the row is free.
    object: u32,
    /// The fork of the large tree that leads here. [`NONE`] when none does.
    holder: u32,
}

const NONE: u32 = u32::MAX;

/// What the card does not have yet.
#[derive(Debug, PartialEq)]
pub(super) struct News {
    /// Parts of the large tree.
    pub large: Vec<Range<usize>>,
    /// The small tree is another one.
    pub small: bool,
    pub rows: Vec<Range<usize>>,
}

/// The large tree stays as long as there are so many rows for each stray. A few more, and rays are a
/// tenth slower, because they have to go through both trees.
const ROWS_PER_STRAY: usize = 8;

/// When more than one in so many changes at once, new trees take less time than mending these.
const ROWS_PER_CHANGE: usize = 5;

impl ObjectTrees {
    /// For all objects of a scene, with their numbers and in order. Neither tree will ever have more
    /// than `most_waiting` branches that wait for a ray.
    pub fn over(objects: impl Iterator<Item = (u32, Cuboid)>, most_waiting: u32) -> Self {
        // With millions of them, it matters that these lists never have to move.
        let most = objects.size_hint().1.unwrap_or(0);
        let mut both = (Vec::with_capacity(most), Vec::with_capacity(most));
        both.extend(objects);
        let (numbers, bounds) = both;
        let tree = Forks::over_objects(&bounds, most_waiting);
        drop(bounds);
        let rows = tree.order.iter().map(|&place| Row {
            object: numbers[place as usize],
            holder: NONE,
        });
        let mut rows: Vec<Row> = rows.collect();
        let mut above = vec![0; tree.list.len()];
        for (place, fork) in (0..).zip(&tree.list) {
            for branch in fork.branches() {
                if branch.is_fork() {
                    above[branch.place()] = place;
                } else {
                    rows[branch.place()].holder = place;
                }
            }
        }
        let mut row_of = vec![NONE; numbers.last().map_or(0, |last| *last as usize + 1)];
        for (place, row) in (0..).zip(&rows) {
            row_of[row.object as usize] = place;
        }
        Self {
            large_waiting: tree.most_waiting(),
            large: tree.list,
            above,
            small: Forks::over_objects(&[], 0),
            loose: Vec::new(),
            rows,
            free: Vec::new(),
            row_of,
            strays: 0,
        }
    }

    /// Follows the changes of these objects, each of which is named once. `bounds` says where an
    /// object is now, or that it is gone.
    ///
    /// `None` when it is time for new trees. These are of no use any more then.
    pub fn follow(
        &mut self,
        changed: &[u32],
        most_waiting: u32,
        bounds: impl Fn(u32) -> Option<Cuboid>,
    ) -> Option<News> {
        if self.large_waiting > most_waiting || ROWS_PER_CHANGE * changed.len() > self.rows.len() {
            return None;
        }
        let mut wrong = Marks::default();
        let mut small = false;
        let mut rows = Marks::default();
        let mut free = Vec::new();
        for &object in changed {
            let row = self.row_of.get(object as usize).copied().unwrap_or(NONE);
            let bounds = bounds(object);
            if row == NONE {
                if bounds.is_some() {
                    // The one with the number of the object says where its own row is.
                    rows.add(self.add(object));
                    rows.add(object);
                    self.strays += 1;
                    small = true;
                }
                continue;
            }
            rows.add(row);
            let holder = self.rows[row as usize].holder;
            // So the boxes further up never grow, however often something moves.
            let stays = |bounds: Cuboid| {
                let further_up = self.above[holder as usize];
                self.large[further_up as usize].bounds().holds(&bounds)
            };
            if holder == NONE {
                small = true;
            } else {
                wrong.add(holder);
                if !bounds.is_some_and(stays) {
                    self.rows[row as usize].holder = NONE;
                    self.strays += 1;
                    if bounds.is_some() {
                        self.loose.push(row);
                        small = true;
                    }
                }
            }
            if bounds.is_none() {
                self.rows[row as usize].object = NONE;
                self.row_of[object as usize] = NONE;
                free.push(row);
            }
        }
        if ROWS_PER_STRAY * self.strays > self.rows.len() {
            return None;
        }
        let large = self.mend(wrong, &bounds);
        if small {
            self.loose
                .retain(|row| self.rows[*row as usize].object != NONE);
            let loose = self.loose.iter().map(|&row| self.bounds_in(row, &bounds));
            self.small = Forks::over_objects(&loose.collect::<Vec<_>>(), most_waiting);
        }
        self.free.append(&mut free);
        Some(News {
            large: parts(large.into_iter().rev()),
            small,
            rows: parts(rows.take_all()),
        })
    }

    fn add(&mut self, object: u32) -> u32 {
        let new = Row {
            object,
            holder: NONE,
        };
        let row = self.free.pop().unwrap_or(self.rows.len() as u32);
        match self.rows.get_mut(row as usize) {
            Some(free) => *free = new,
            None => self.rows.push(new),
        }
        if self.row_of.len() <= object as usize {
            self.row_of.resize(object as usize + 1, NONE);
        }
        self.row_of[object as usize] = row;
        self.loose.push(row);
        row
    }

    fn bounds_in(&self, row: u32, bounds: &impl Fn(u32) -> Option<Cuboid>) -> Cuboid {
        let object = self.rows[row as usize].object;
        bounds(object).expect("what is gone has no row")
    }

    /// Makes boxes of the large tree fit again, from these forks up to the root. Returns which
    /// forks are not what they were, the last first.
    fn mend(&mut self, mut wrong: Marks, bounds: &impl Fn(u32) -> Option<Cuboid>) -> Vec<u32> {
        let mut changed = Vec::new();
        // So all that is below a fork is right when its turn comes.
        while let Some(place) = wrong.take_last() {
            let before = self.large[place as usize];
            let mended = before.fitted(|branch| {
                if branch.is_fork() {
                    let below = &self.large[branch.place()];
                    return below.leads_somewhere().then(|| below.bounds());
                }
                let row = branch.place();
                let stays = self.rows[row].holder == place;
                stays.then(|| self.bounds_in(row as u32, bounds))
            });
            if mended != before {
                self.large[place as usize] = mended;
                changed.push(place);
                if place > 0 {
                    wrong.add(self.above[place as usize]);
                }
            }
        }
        changed
    }

    /// For a card that knows nothing yet.
    pub fn all_news(&self) -> News {
        News {
            large: std::iter::once(0..self.large.len()).collect(),
            small: true,
            rows: std::iter::once(0..self.list_len()).collect(),
        }
    }

    pub fn large_len(&self) -> usize {
        self.large.len()
    }

    /// A part of the large tree, for a list in which its root is at `first`.
    pub fn large(&self, part: Range<usize>, first: usize) -> impl Iterator<Item = Fork> {
        let forks = self.large[part].iter();
        forks.map(move |fork| fork.led(|place| first + place, |row| row))
    }

    pub fn has_small(&self) -> bool {
        !self.loose.is_empty()
    }

    pub fn small_len(&self) -> usize {
        self.small.list.len()
    }

    /// The small tree, for a list in which its root is at `first`.
    pub fn small(&self, first: usize) -> impl Iterator<Item = Fork> {
        let row = |leaf: usize| self.loose[self.small.order[leaf] as usize] as usize;
        let forks = self.small.list.iter();
        forks.map(move |fork| fork.led(|place| first + place, row))
    }

    /// Where every search begins, when the roots of the trees are in these places.
    pub fn first_fork(&self, large: usize, small: usize) -> Fork {
        if self.has_small() {
            return Fork::over([(large, self.large[0].bounds()), (small, self.small.bounds)]);
        }
        self.large(0..1, large)
            .next()
            .expect("every tree has a root")
    }

    /// How long the card's list has to be. It has all rows, and in the row with the number of each
    /// object is where that object really is.
    pub fn list_len(&self) -> usize {
        self.rows.len().max(self.row_of.len())
    }

    /// The object in a row of the card's list, and the row of the object with this number.
    pub fn listed(&self, row: usize) -> (Option<u32>, Option<u32>) {
        let known = |number: u32| (number != NONE).then_some(number);
        let object = self.rows.get(row).and_then(|row| known(row.object));
        let own = self.row_of.get(row).and_then(|&row| known(row));
        (object, own)
    }
}

#[cfg(test)]
mod tests {
    use glam::Vec3A;

    use super::super::tree::testing::{at, chance, things};
    use super::*;

    /// A stack deep enough for all trees here.
    const DEEP: u32 = 40;
    const LARGE_AT: usize = 1000;
    const SMALL_AT: usize = 9000;

    /// Objects, their trees, and what a card has that only hears the news.
    struct World {
        objects: Vec<Option<Cuboid>>,
        trees: ObjectTrees,
        large: Vec<Fork>,
        small: Vec<Fork>,
        rows: Vec<(Option<u32>, Option<u32>)>,
        new_trees: usize,
    }

    impl World {
        fn new(objects: Vec<Cuboid>) -> Self {
            let objects: Vec<_> = objects.into_iter().map(Some).collect();
            let mut world = Self {
                trees: ObjectTrees::over(std::iter::empty(), DEEP),
                objects,
                large: Vec::new(),
                small: Vec::new(),
                rows: Vec::new(),
                new_trees: 0,
            };
            world.start_over();
            world
        }

        fn start_over(&mut self) {
            let objects = (0..).zip(&self.objects);
            let objects = objects.filter_map(|(number, bounds)| Some((number, (*bounds)?)));
            self.trees = ObjectTrees::over(objects, DEEP);
            let trees = &self.trees;
            self.large = trees.large(0..trees.large_len(), LARGE_AT).collect();
            self.small.clear();
            self.rows = (0..trees.list_len()).map(|row| trees.listed(row)).collect();
            self.new_trees += 1;
        }

        fn change(&mut self, changes: &[(u32, Option<Cuboid>)]) {
            for &(object, bounds) in changes {
                let object = object as usize;
                if object >= self.objects.len() {
                    self.objects.resize(object + 1, None);
                }
                self.objects[object] = bounds;
            }
            let mut changed: Vec<u32> = changes.iter().map(|(object, _)| *object).collect();
            changed.sort_unstable();
            changed.dedup();
            let bounds = |object: u32| self.objects[object as usize];
            let news = self.trees.follow(&changed, DEEP, bounds);
            let Some(news) = news else {
                return self.start_over();
            };
            for part in news.large {
                let forks = self.trees.large(part.clone(), LARGE_AT);
                self.large.splice(part, forks);
            }
            if news.small {
                self.small = self.trees.small(SMALL_AT).collect();
            }
            self.rows.resize(self.trees.list_len(), (None, None));
            for row in news.rows.into_iter().flatten() {
                self.rows[row] = self.trees.listed(row);
            }
        }

        /// Every object is in exactly one leaf, in all boxes on the way there, and in the row that
        /// the card asks for it.
        fn check(&self) {
            let mut found = vec![0; self.objects.len()];
            let everywhere = [[f64::NEG_INFINITY, f64::INFINITY]; 3];
            let mut todo = vec![(self.trees.first_fork(LARGE_AT, SMALL_AT), everywhere)];
            let mut forks = 0;
            while let Some((fork, around)) = todo.pop() {
                forks += 1;
                for (branch, own) in fork.boxes() {
                    let both = std::array::from_fn(|axis| {
                        let ([low, high], [own_low, own_high]) = (around[axis], own[axis]);
                        [low.max(own_low), high.min(own_high)]
                    });
                    if branch.is_fork() {
                        let place = branch.place();
                        let small = place.checked_sub(SMALL_AT).map(|place| self.small[place]);
                        let fork = small.unwrap_or_else(|| self.large[place - LARGE_AT]);
                        assert!(fork.leads_somewhere(), "rays look here for nothing");
                        todo.push((fork, both));
                        continue;
                    }
                    let object = self.rows[branch.place()]
                        .0
                        .expect("a leaf without an object");
                    found[object as usize] += 1;
                    let own_row = self.rows[object as usize].1;
                    assert_eq!(own_row, Some(branch.place() as u32));
                    let bounds = self.objects[object as usize].expect("it is gone");
                    for axis in 0..3 {
                        let [from, to] = both[axis];
                        let (low, high) = (bounds.low[axis], bounds.high[axis]);
                        assert!(from <= f64::from(low) && f64::from(high) <= to);
                    }
                }
            }
            for (number, (found, object)) in found.iter().zip(&self.objects).enumerate() {
                assert_eq!(*found, i32::from(object.is_some()), "object {number}");
            }
            let all = self.trees.large_len() + self.small.len();
            assert!(forks <= all + 1, "{forks} of {all}");
        }
    }

    fn somewhere(seed: u32) -> Cuboid {
        let random = |i| Vec3A::new(chance(3 * i), chance(3 * i + 1), chance(3 * i + 2));
        at(30.0 * random(2 * seed), 3.0 * random(2 * seed + 1))
    }

    fn moved_by(bounds: Cuboid, way: Vec3A) -> Cuboid {
        Cuboid {
            low: bounds.low + way,
            high: bounds.high + way,
        }
    }

    #[test]
    fn trees_follow_any_changes() {
        for count in [0, 1, 2, 5, 30, 1000] {
            let mut world = World::new(things(count));
            world.check();
            for step in 0..200 {
                let seed = |i: u32| 100_000 + 50 * step + i;
                let changes = (0..step % 9).map(|i| {
                    let places = world.objects.len() as f32 + 3.0;
                    let object = (chance(seed(4 * i)) * places) as u32;
                    let before = world.objects.get(object as usize).copied().flatten();
                    let way = Vec3A::splat(0.1 * chance(seed(4 * i + 1)));
                    let now = match (step / 9 + i) % 4 {
                        0 => None,
                        1 => Some(somewhere(seed(4 * i + 2))),
                        _ => before.map(|bounds| moved_by(bounds, way)),
                    };
                    (object, now)
                });
                world.change(&changes.collect::<Vec<_>>());
                world.check();
            }
            if count == 1000 {
                let (new, strays) = (world.new_trees, world.trees.strays);
                assert!(new <= 5 && strays > 10, "{new} new trees, {strays} strays");
            }
        }
    }

    /// Nothing that stays may get a larger box because others come and go.
    #[test]
    fn a_tree_is_as_good_as_before_when_all_is_back() {
        let mut world = World::new(things(300));
        let size = |world: &World| -> f32 {
            let forks = world.large.iter();
            forks.map(|fork| fork.bounds().size()).sum()
        };
        let before = size(&world);
        let home = world.objects[7].unwrap();
        let way = |step: u32| Vec3A::splat(1e-3 * (step % 100) as f32);
        for step in 0..500 {
            world.change(&[(7, Some(moved_by(home, way(step))))]);
        }
        world.change(&[(7, Some(home))]);
        world.check();
        assert_eq!((world.new_trees, world.trees.strays), (1, 0));
        let ratio = size(&world) / before;
        assert!((ratio - 1.0).abs() < 1e-4, "{ratio}");
    }

    /// One that goes a long way is loose after the first steps, and little happens from then on.
    #[test]
    fn one_that_goes_far_away_takes_little_work() {
        let mut world = World::new(things(1000));
        let start = world.objects[500].unwrap();
        for step in 0..1000 {
            let bounds = moved_by(start, Vec3A::new(step as f32, 0.0, 0.0));
            world.objects[500] = Some(bounds);
            let bounds = |object: u32| world.objects[object as usize];
            let news = world.trees.follow(&[500], DEEP, bounds);
            let news = news.expect("one thing is not much");
            assert_eq!(news.rows.iter().map(Range::len).sum::<usize>(), 1);
            if step > 100 {
                assert_eq!((news.large, news.small), (Vec::new(), true));
            }
        }
        assert_eq!((world.trees.strays, world.trees.small_len()), (1, 1));
    }

    #[test]
    fn new_trees_come_when_there_are_many_strays() {
        let far = |i: u32| moved_by(somewhere(i), Vec3A::splat(1000.0));
        let mut world = World::new(things(800));
        world.change(&Vec::from_iter((0..100).map(|i| (i, Some(far(i))))));
        assert_eq!((world.new_trees, world.trees.strays), (1, 100));
        world.change(&[(3, Some(far(1000)))]);
        assert_eq!(world.new_trees, 1, "it was loose before");
        world.change(&[(100, Some(far(100)))]);
        assert_eq!((world.new_trees, world.trees.strays), (2, 0));
        world.check();
        // Also when things only come, or only go.
        world.change(&Vec::from_iter((800..950).map(|i| (i, Some(far(i))))));
        assert_eq!(world.new_trees, 3);
        world.change(&Vec::from_iter((0..150).map(|i| (i, None))));
        assert_eq!(world.new_trees, 4);
        world.check();
        world.change(&Vec::from_iter((0..950).map(|i| (i, None))));
        assert_eq!(world.new_trees, 5);
        world.check();
    }

    #[test]
    fn new_trees_come_when_much_changes_at_once() {
        let mut world = World::new(things(1000));
        for (count, new_trees) in [(200, 1), (201, 2)] {
            let same = (0..count).map(|i| (i, world.objects[i as usize]));
            world.change(&same.collect::<Vec<_>>());
            assert_eq!((world.new_trees, world.trees.strays), (new_trees, 0));
        }
    }

    #[test]
    fn a_tree_that_is_too_deep_does_not_stay() {
        let mut world = World::new(things(1000));
        let bounds = |object: u32| world.objects[object as usize];
        let most = world.trees.large_waiting;
        let trees = &mut world.trees;
        assert!(trees.follow(&[1], most, bounds).is_some());
        assert!(trees.follow(&[1], most - 1, bounds).is_none());
    }
}
