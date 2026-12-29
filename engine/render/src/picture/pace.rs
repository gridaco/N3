use std::time::Duration;

use super::receipts::{Done, Outcome};

/// About the longest the graphics card should be busy with one slice. The rest of the
/// computer draws its windows on the same card, and waits for it.
const LONGEST_SLICE: Duration = Duration::from_millis(30);

/// The camera may turn from an empty sky to a forest, where every path takes two hundred
/// times as long. A slice that turns out to be so many times as much work as expected is given
/// up, and smaller ones do its work again.
const GIVEN_UP_AFTER: f64 = 1.5;

/// This much work ahead keeps the card busy while the processor prepares more.
pub(crate) const FULL_LOAD: Duration = LONGEST_SLICE.saturating_mul(2);

/// More would only cost memory: a card is fully busy long before.
pub(super) const MOST_PATHS: u32 = 1 << 19;
/// Every device can start 65,535 groups at once. The card itself says how many it needs, and hosts
/// may leave out wgpu's check of that. See `Needs::flags`.
const _: () = assert!(MOST_PATHS.div_ceil(ONE_GROUP) <= 65_535);

/// Smaller slices are hardly faster: most of their time goes into starting the programs.
const FEWEST_PATHS: u32 = 1 << 10;

/// Where thousands of things overlap, or a material takes thousands of steps, the card is
/// mostly waiting for a few slow threads. Then it may take this long for the paths.
const MOST_FOR_PATHS: Duration = Duration::from_millis(100);

/// The threads of one group. A slice this small is never given up, so that there is progress
/// even in the heaviest scene. It ends because each of its threads has an end.
const ONE_GROUP: u32 = 64;

/// Nobody knows what the first slice will meet. Those that come back allow more.
const FIRST_SLICE: u32 = 1 << 12;

/// Until the first one has come back.
const FIRST_SLICES_AT_ONCE: usize = 2;

/// More would keep the processor busy, not the card.
const SLICES_AT_ONCE: usize = 8;

/// This much work is on its way before anybody notices that it is more than expected.
const PATHS_AT_ONCE: u32 = 2 * MOST_PATHS;

/// Seconds that one unit of work takes on the card in whose time it is counted. See
/// `work.wgsl`.
const UNIT: f64 = 1e-10;

/// It takes this much to start a program that finds nothing to do. Measured like everything
/// else in `work.wgsl`.
const WORK_PER_PASS: f64 = 35_000.0;

/// So much could be done while all wait for one step of the slowest thread.
const WORK_PER_STEP: f64 = 6_000.0;

/// The card counts in 32 bits. What is on its way when a limit is reached must fit as well.
const MOST_WORK: f64 = (u32::MAX / 2) as f64;

/// What a slice takes of the card.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Toll {
    /// How many programs it starts.
    pub passes: u32,
    /// How many steps they had to wait for their slowest threads.
    pub waited: u32,
    /// What all threads did, in the unit of `work.wgsl`.
    pub work: u32,
}

impl Toll {
    /// What it would take with only a few paths, too.
    fn at_least(&self) -> f64 {
        WORK_PER_PASS * f64::from(self.passes) + WORK_PER_STEP * f64::from(self.waited)
    }

    pub fn all(&self) -> f64 {
        self.at_least() + f64::from(self.work)
    }
}

/// Decides how many paths a slice may follow.
///
/// The card counts how much work each slice is. That number does not depend on what other
/// programs do on the card at the same time, only its time does. So the count says what a path
/// takes, and the fastest slices say how fast the card is.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Pace {
    /// Slices with more paths have to wait until smaller ones have come back.
    allowed: u32,
    /// What a slice takes, however few paths it has.
    work_per_slice: f64,
    work_per_path: f64,
    /// How much longer this card takes for the same work than the one in whose time it is
    /// counted.
    slowness: f64,
    /// The least it ever was.
    least_slowness: f64,
}

/// What the card has to do already.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(super) struct Load {
    pub slices: usize,
    pub paths: u32,
}

impl Pace {
    pub fn new() -> Self {
        // As if this was an M3 in a heavy scene.
        const M3: f64 = 3.0;
        Self {
            allowed: FIRST_SLICE,
            work_per_slice: 1e7,
            work_per_path: 1000.0,
            slowness: M3,
            least_slowness: M3,
        }
    }

    /// How many paths to add to the load, when the card should need no longer than `budget`
    /// for all of it. `None` when that is not worth a slice.
    ///
    /// Time that the card spends on other programs does not count. Otherwise there would be
    /// ever less for a picture on a crowded card.
    pub fn next_slice(&self, load: Load, budget: Duration) -> Option<u32> {
        let [per_slice, per_path] = self.seconds();
        let longest = LONGEST_SLICE.as_secs_f64();
        let busy = per_slice * load.slices as f64 + per_path * f64::from(load.paths);
        let time = (budget.as_secs_f64() - busy).min(longest) - per_slice;
        let countable = whole_groups(MOST_WORK / (GIVEN_UP_AFTER * self.work_per_path));
        let most = self.allowed.min(countable);
        let paths_in = |time: f64| whole_groups(time / per_path).min(most);
        if load.slices == 0 {
            // There is always some progress. And a slice that takes long even for a few paths
            // should at least be good for many.
            let least = if per_slice > 0.25 * longest {
                paths_in(per_slice.min(MOST_FOR_PATHS.as_secs_f64()))
            } else {
                paths_in(longest).min(FEWEST_PATHS)
            };
            return Some(paths_in(time).max(least));
        }
        let most_slices = if self.allowed > FIRST_SLICE {
            SLICES_AT_ONCE
        } else {
            FIRST_SLICES_AT_ONCE
        };
        let paths = paths_in(time).min(PATHS_AT_ONCE.saturating_sub(load.paths));
        let worth_it = paths >= FEWEST_PATHS && time >= per_slice;
        (load.slices < most_slices && worth_it).then_some(paths)
    }

    /// Optical previews have expensive passes even for a few paths. Filling a gap
    /// behind another picture can double that cost. Wait for room to finish the
    /// sample, or for as large a slice as we could send on an idle card.
    pub fn preview_slice(&self, load: Load, budget: Duration, left: u32) -> Option<u32> {
        let paths = self.next_slice(load, budget)?;
        if load.slices > 0 && paths < left && paths < self.next_slice(Load::default(), budget)? {
            return None;
        }
        Some(paths)
    }

    /// The card gives up a slice of so many paths when it counts more work than this.
    pub fn most_work(&self, paths: u32) -> u32 {
        if paths <= ONE_GROUP {
            return u32::MAX;
        }
        let usual = LONGEST_SLICE.as_secs_f64() / (UNIT * self.slowness);
        let expected = usual.max(self.work_per_path * f64::from(paths));
        (GIVEN_UP_AFTER * expected).min(MOST_WORK) as u32
    }

    /// How long this many paths take in all after a change, as far as anybody knows yet.
    pub fn time_after_a_change(&self, paths: u32) -> Duration {
        let [per_slice, per_path] = self.seconds();
        let time = per_path * f64::from(paths);
        let slices = (time / LONGEST_SLICE.as_secs_f64().max(per_slice))
            .max(f64::from(paths) / f64::from(MOST_PATHS))
            .ceil();
        Duration::from_secs_f64(slices * per_slice + time)
    }

    /// Learns from a slice that has come back what the next ones will take. After a change,
    /// what the last one took is still the best guess.
    pub fn learn(&mut self, slice: &Done) {
        let paths = slice.part.cells;
        let work = f64::from(slice.toll.work) / f64::from(paths);
        match slice.outcome {
            Outcome::Drawn => {
                self.work_per_slice = slice.toll.at_least();
                // When it was less than expected, it may just have been an empty corner.
                self.work_per_path = work.max(0.5 * (work + self.work_per_path)).max(1.0);
                self.allowed = self.allowed.max(4 * paths).min(MOST_PATHS);
            }
            // Nobody knows how much was left. If this is still too little, it goes on.
            Outcome::GivenUp => {
                self.work_per_slice = self.work_per_slice.max(slice.toll.at_least());
                self.work_per_path = self.work_per_path.max(4.0 * work);
            }
            Outcome::NotStarted => {}
        }
    }

    /// Learns how fast the card is, from how long it was busy with some work.
    ///
    /// Other programs often come in between, but nothing makes it faster than it is. So
    /// the fastest slice counts, and only when that stays an exception, others do too.
    pub fn took(&mut self, work: f64, took: Duration) {
        /// Half of it is forgotten after about fifteen slices.
        const FORGOTTEN: f64 = 0.05;
        /// Large scenes take up to twice as long for the same work, because the card has to
        /// wait for its memory. More than that comes from other programs.
        const MOST: f64 = 3.0;
        let slowness = took.as_secs_f64() / (UNIT * work);
        if slowness < self.slowness {
            // Clocks can be wrong, too.
            self.slowness = slowness.max(0.25 * self.slowness);
            self.least_slowness = self.least_slowness.min(self.slowness);
        } else {
            let slower = 1.0 + FORGOTTEN * (1.0 - self.slowness / slowness);
            self.slowness = (slower * self.slowness).min(MOST * self.least_slowness);
        }
    }

    /// For each slice, and for each path.
    fn seconds(&self) -> [f64; 2] {
        [self.work_per_slice, self.work_per_path].map(|work| UNIT * self.slowness * work)
    }
}

/// At least one group of threads.
fn whole_groups(paths: f64) -> u32 {
    let groups = (paths / f64::from(ONE_GROUP)).max(1.0);
    groups.min(f64::from(u32::MAX / ONE_GROUP)) as u32 * ONE_GROUP
}

#[cfg(test)]
mod tests {
    use super::super::{Part, Picture};
    use super::*;

    const FRAME: Duration = Duration::from_millis(10);

    /// What a camera looks at. The numbers were measured.
    #[derive(Debug, Clone, Copy)]
    struct Sight {
        work_per_path: u32,
        /// How many steps the slowest threads of all rounds do together.
        waited: u32,
    }

    const SKY: Sight = Sight {
        work_per_path: 10,
        waited: 10,
    };
    const FOREST: Sight = Sight {
        work_per_path: 2280,
        waited: 2000,
    };
    /// Two thousand things in one place.
    const HEAP: Sight = Sight {
        work_per_path: 8_900,
        waited: 72_000,
    };

    const PASSES: u32 = 73;

    /// A card for tests.
    #[derive(Clone, Copy)]
    struct Card {
        slowness: f64,
        /// What other programs do in between, for each slice.
        others: Duration,
    }

    const QUIET: Card = Card {
        slowness: 1.0,
        others: Duration::ZERO,
    };

    impl Card {
        /// Works on slices for one frame. Returns how long the card was busy with each of
        /// them, and how many paths have come to their end.
        fn frame(&self, pace: &mut Pace, sight: Sight) -> (Vec<Duration>, u32) {
            let mut load = Load::default();
            let mut slices = Vec::new();
            while let Some(paths) = pace.next_slice(load, FRAME) {
                assert!(paths > 0 && paths % ONE_GROUP == 0, "{paths}");
                load.slices += 1;
                load.paths += paths;
                slices.push((paths, pace.most_work(paths)));
            }
            assert!(load.slices <= SLICES_AT_ONCE && load.paths <= PATHS_AT_ONCE);
            let mut finished = 0;
            let mut times = Vec::new();
            for (paths, most_work) in slices {
                let work = f64::from(sight.work_per_path) * f64::from(paths);
                let share = (f64::from(most_work) / work).min(1.0);
                let outcome = if share == 1.0 {
                    Outcome::Drawn
                } else {
                    Outcome::GivenUp
                };
                let toll = Toll {
                    passes: PASSES,
                    waited: (share * f64::from(sight.waited)) as u32,
                    work: (share * work) as u32,
                };
                pace.learn(&slice(paths, toll, outcome));
                let work = toll.all();
                let busy = Duration::from_secs_f64(UNIT * self.slowness * work);
                times.push(busy);
                if outcome == Outcome::GivenUp {
                    // The rest is not even started.
                    break;
                }
                pace.took(work, busy + self.others);
                finished += paths;
            }
            (times, finished)
        }
    }

    fn slice(paths: u32, toll: Toll, outcome: Outcome) -> Done {
        Done {
            part: Part {
                first_cell: 0,
                cells: paths,
                sample: 0,
            },
            toll,
            outcome,
            is_outdated: false,
        }
    }

    /// After it has drawn for a while.
    fn pace_for(card: Card, sight: Sight) -> Pace {
        let mut pace = Pace::new();
        for _ in 0..40 {
            card.frame(&mut pace, sight);
        }
        pace
    }

    impl Picture {
        /// Start a one-slice comparison with the same estimate on a busy card as on a quiet one.
        /// Only the history is simulated. The next slice still has its ordinary work limit.
        pub(crate) fn use_pace_after_sky(&mut self) {
            let card = Card {
                slowness: Pace::new().slowness,
                ..QUIET
            };
            self.pace = pace_for(card, SKY);
        }
    }

    #[test]
    fn slices_grow_only_after_one_has_come_back() {
        let mut pace = Pace::new();
        let mut paths = FIRST_SLICE;
        while paths < MOST_PATHS {
            for slices in 0..FIRST_SLICES_AT_ONCE {
                let load = Load { slices, paths: 0 };
                assert_eq!(pace.next_slice(load, FULL_LOAD), Some(paths));
            }
            let toll = Toll {
                passes: PASSES,
                waited: 0,
                work: paths,
            };
            pace.learn(&slice(paths, toll, Outcome::Drawn));
            pace.took(1e8, Duration::from_millis(1));
            pace.work_per_path = 1.0;
            paths *= 4;
        }
        assert_eq!(
            pace.next_slice(Load::default(), FULL_LOAD),
            Some(MOST_PATHS)
        );
    }

    #[test]
    fn it_learns_how_much_work_a_scene_is() {
        for slowness in [0.2, 1.0, 6.0] {
            let card = Card { slowness, ..QUIET };
            let mut pace = Pace::new();
            for sight in [FOREST, SKY, FOREST] {
                for _ in 0..60 {
                    card.frame(&mut pace, sight);
                }
                let (times, finished) = card.frame(&mut pace, sight);
                let time: Duration = times.iter().sum();
                let case = format!("{slowness}, {sight:?}: {time:?}, {finished} paths");
                // On a slow card, half of a frame is not enough for the waiting.
                let waiting = Duration::from_secs_f64(pace.seconds()[0]);
                assert!(time < FRAME.max(2 * waiting).mul_f64(1.1), "{case}");
                let is_full = time > FRAME.mul_f64(0.7) || finished >= MOST_PATHS;
                assert!(is_full, "{case}");
            }
        }
    }

    /// Others must not make our own work smaller, or there would soon be nothing left of it.
    #[test]
    fn a_crowded_card_gets_its_slices_as_well() {
        let mut pace = Pace::new();
        // Now and then nobody comes in between.
        for i in 0..200 {
            let others = Duration::from_millis(i % 13 * 3);
            let card = Card { others, ..QUIET };
            let (times, _) = card.frame(&mut pace, FOREST);
            let time: Duration = times.iter().sum();
            assert!(i < 40 || time > FRAME.mul_f64(0.6), "{i}: {time:?}");
        }
    }

    /// However much time there is. The windows of the computer have to wait for each one.
    #[test]
    fn no_slice_takes_longer_than_two_steps_of_a_screen() {
        let pace = pace_for(QUIET, FOREST);
        let paths = pace.next_slice(Load::default(), Duration::MAX).unwrap();
        let toll = Toll {
            passes: PASSES,
            waited: FOREST.waited,
            work: FOREST.work_per_path * paths,
        };
        let time = UNIT * toll.all();
        assert!((0.02..0.034).contains(&time), "{time} s for {paths} paths");
    }

    #[test]
    fn a_preview_waits_for_room_but_an_idle_card_always_makes_progress() {
        let pace = pace_for(QUIET, SKY);
        let cells = 960 * 544;
        let busy = Load {
            slices: 2,
            paths: 2 * cells,
        };
        let remaining = PATHS_AT_ONCE - busy.paths;
        assert_eq!(pace.next_slice(busy, FULL_LOAD), Some(remaining));
        assert_eq!(pace.preview_slice(busy, FULL_LOAD, cells), None);
        let idle = Load::default();
        assert!(pace.preview_slice(idle, FULL_LOAD, cells) >= Some(cells));
        // Even a picture needing two slices would need a third if it took
        // this small one. But the same room can finish a picture in progress.
        assert_eq!(pace.preview_slice(busy, FULL_LOAD, 2 * cells), None);
        assert_eq!(
            pace.preview_slice(busy, FULL_LOAD, remaining),
            Some(remaining)
        );
        // When a large frame cannot fit, the next full slice can still
        // queue behind the first.
        let half = Load {
            slices: 1,
            paths: MOST_PATHS,
        };
        assert_eq!(
            pace.preview_slice(half, FULL_LOAD, 2 * cells),
            Some(MOST_PATHS)
        );
        // Even the smallest budget on an idle card still makes progress.
        assert_eq!(
            pace.preview_slice(idle, Duration::ZERO, cells),
            Some(FEWEST_PATHS)
        );
        assert_eq!(
            pace.preview_slice(idle, Duration::ZERO, 2 * cells),
            Some(FEWEST_PATHS)
        );
    }

    #[test]
    fn a_picture_fits_into_the_time_expected_for_it() {
        const PICTURE: u32 = 1 << 16;
        let pace = pace_for(QUIET, FOREST);
        let expected = pace.time_after_a_change(PICTURE);
        assert!(expected < Duration::from_millis(17), "{expected:?}");
        let budget = expected.mul_f64(1.1);
        assert!(pace.next_slice(Load::default(), budget) >= Some(PICTURE));
    }

    /// Nobody can know what comes after a change. But even then, everybody else soon gets their
    /// turn on the card, and the picture goes on.
    #[test]
    fn a_surprise_ends_soon() {
        let endless = Sight {
            work_per_path: 100 * FOREST.work_per_path,
            ..FOREST
        };
        for sight in [FOREST, endless] {
            let mut pace = pace_for(QUIET, SKY);
            let mut lost = Duration::ZERO;
            let mut frames = 0;
            loop {
                let (times, finished) = QUIET.frame(&mut pace, sight);
                let longest = times.iter().max().unwrap();
                assert!(*longest < 2 * LONGEST_SLICE, "{longest:?}");
                if finished > 0 {
                    break;
                }
                lost += times.iter().sum::<Duration>();
                frames += 1;
            }
            assert!(frames <= 4, "{sight:?}: {frames} frames");
            assert!(lost < 5 * LONGEST_SLICE, "{sight:?}: {lost:?}");
        }
    }

    /// Here a slice takes more than its share even when it has only a few paths. Small ones
    /// would never get anywhere.
    #[test]
    fn long_slices_are_good_for_many_paths() {
        for start in [Pace::new(), pace_for(QUIET, SKY)] {
            let mut pace = start;
            for _ in 0..40 {
                QUIET.frame(&mut pace, HEAP);
            }
            let (times, finished) = QUIET.frame(&mut pace, HEAP);
            assert_eq!(times.len(), 1);
            let for_paths = UNIT * f64::from(HEAP.work_per_path) * f64::from(finished);
            let share = for_paths / times[0].as_secs_f64();
            assert!(share > 0.45, "{share}: {finished} paths in {times:?}");
        }
    }

    /// Here a single group of threads is more work than a slice should be.
    #[test]
    fn there_is_always_some_progress() {
        let mut pace = Pace::new();
        let mut paths = u32::MAX;
        while paths > ONE_GROUP {
            let smaller = pace.next_slice(Load::default(), FRAME).unwrap();
            assert!(smaller < paths, "{smaller}");
            paths = smaller;
            let toll = Toll {
                passes: PASSES,
                waited: 0,
                work: pace.most_work(paths),
            };
            pace.learn(&slice(paths, toll, Outcome::GivenUp));
        }
        assert_eq!(pace.most_work(ONE_GROUP), u32::MAX);
        let busy = Load {
            slices: 1,
            paths: ONE_GROUP,
        };
        assert_eq!(pace.next_slice(busy, FRAME), None);
        // No budget is no reason to stand still either.
        let pace = pace_for(QUIET, SKY);
        let least = pace.next_slice(Load::default(), Duration::ZERO);
        assert_eq!(least, Some(FEWEST_PATHS));
    }

    #[test]
    fn a_wrong_clock_does_no_harm() {
        let mut pace = pace_for(QUIET, FOREST);
        pace.took(1e8, Duration::ZERO);
        assert!(pace.slowness > 0.2);
        for _ in 0..40 {
            QUIET.frame(&mut pace, FOREST);
        }
        assert!(pace.slowness > 0.7, "{}", pace.slowness);
    }
}
