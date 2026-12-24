use std::time::Duration;

use super::receipts::Measured;

/// About the longest the graphics card should be busy with one slice. The rest of the
/// computer draws its windows on the same card, and waits for it.
const LONGEST_SLICE: Duration = Duration::from_millis(30);

/// This much work ahead keeps the card busy while the processor prepares more.
pub(crate) const FULL_LOAD: Duration = LONGEST_SLICE.saturating_mul(2);

/// More would only cost memory: a card is fully busy long before.
pub(super) const MOST_PATHS: u32 = 1 << 19;

/// Smaller slices are hardly faster: most of their time goes into starting the programs.
const FEWEST_PATHS: u32 = 1 << 10;

const FIRST_SLICE: u32 = 1 << 12;

/// The camera may turn from an empty sky to a forest, where every path takes two hundred
/// times as long. So after a change no slice has more than this many paths, until one is
/// measured. In the forest they take twice as long as a slice should. Smaller ones would
/// be safer, but every slice takes time to start, and while things move every picture
/// comes after a change.
const AFTER_A_CHANGE: u32 = 1 << 18;

/// Until the first one is measured.
const FIRST_SLICES_AT_ONCE: usize = 2;

/// More would keep the processor busy, not the card.
const SLICES_AT_ONCE: usize = 8;

/// This much work is on its way before anybody notices such a change.
const PATHS_AT_ONCE: u32 = 2 * MOST_PATHS;

/// Decides how many paths a slice may follow.
///
/// Nobody knows beforehand how long a scene takes. So the first slice is small, and each
/// one that was measured allows the next to be four times as large, until they fill their
/// time.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Pace {
    allowed: u32,
    /// How long a slice takes to start its programs, however few paths it has.
    seconds_per_slice: f64,
    seconds_per_path: f64,
}

/// What the card has to do already.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(super) struct Load {
    pub slices: usize,
    pub paths: u32,
}

impl Pace {
    pub fn new() -> Self {
        Self {
            allowed: FIRST_SLICE,
            seconds_per_slice: 0.0,
            seconds_per_path: 0.0,
        }
    }

    /// Something else is drawn from now on.
    pub fn changed(&mut self) {
        self.allowed = self.allowed.min(AFTER_A_CHANGE);
    }

    /// How many paths to add to the load, when all of it should take no longer than
    /// `budget`. `None` when that is not worth a slice.
    pub fn next_slice(&self, load: Load, budget: Duration) -> Option<u32> {
        let left = budget.as_secs_f64() - self.seconds(load);
        let time = left.min(LONGEST_SLICE.as_secs_f64()) - self.seconds_per_slice;
        // An unknown speed divides by zero, which leaves `allowed` to decide.
        let fitting = (time.max(0.0) / self.seconds_per_path).min(f64::from(self.allowed)) as u32;
        if load.slices == 0 {
            // There is always some progress.
            return Some(fitting.max(FEWEST_PATHS));
        }
        let most_slices = if self.seconds_per_slice + self.seconds_per_path > 0.0 {
            SLICES_AT_ONCE
        } else {
            FIRST_SLICES_AT_ONCE
        };
        let paths = fitting.min(PATHS_AT_ONCE.saturating_sub(load.paths));
        let worth_it = paths >= FEWEST_PATHS && time >= self.seconds_per_slice;
        (load.slices < most_slices && worth_it).then_some(paths)
    }

    /// How long this many paths take in all after a change, as far as anybody knows yet.
    pub fn time_after_a_change(&self, paths: u32) -> Duration {
        let time = self.seconds_per_path * f64::from(paths);
        let slices = time / LONGEST_SLICE.as_secs_f64();
        let slices = slices.max(f64::from(paths) / f64::from(AFTER_A_CHANGE));
        Duration::from_secs_f64(slices.ceil() * self.seconds_per_slice + time)
    }

    pub fn measured(&mut self, slice: Measured) {
        let Measured {
            paths,
            took,
            is_outdated,
        } = slice;
        // At this size, starting the programs takes about as long as following the paths.
        const EVEN: f64 = (1 << 15) as f64;
        let expected = self.seconds(Load { slices: 1, paths });
        let took = took.as_secs_f64();
        // When it was faster than expected, that may have been luck.
        let now_expected = took.max(0.5 * (expected + took));
        // Of what is new, a small slice tells more about the start, and a large one more
        // about the paths. Neither takes less than no time.
        let paths_f64 = f64::from(paths);
        let size = paths_f64 / EVEN;
        let share = (now_expected - expected) / (1.0 + size * size);
        self.seconds_per_slice = (self.seconds_per_slice + share).clamp(0.0, now_expected);
        self.seconds_per_path = (now_expected - self.seconds_per_slice) / paths_f64;
        if !is_outdated {
            self.allowed = self.allowed.max((4 * paths).min(MOST_PATHS));
        }
    }

    fn seconds(&self, load: Load) -> f64 {
        self.seconds_per_slice * load.slices as f64 + self.seconds_per_path * f64::from(load.paths)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FRAME: Duration = Duration::from_millis(10);

    /// How long slices take in a scene. Both were measured on an M4 Pro.
    #[derive(Clone, Copy)]
    struct Scene {
        per_slice: Duration,
        per_path: Duration,
    }

    const SKY: Scene = Scene {
        per_slice: Duration::from_micros(400),
        per_path: Duration::from_nanos(1),
    };
    const FOREST: Scene = Scene {
        per_slice: Duration::from_micros(2400),
        per_path: Duration::from_nanos(228),
    };

    /// A slice of what is drawn now.
    fn slice(paths: u32, took: Duration) -> Measured {
        Measured {
            paths,
            took,
            is_outdated: false,
        }
    }

    /// Hands in work for one frame and waits for it. Returns how long each slice took.
    fn frame(pace: &mut Pace, scene: Scene) -> Vec<Duration> {
        let mut load = Load::default();
        let mut slices = Vec::new();
        while let Some(paths) = pace.next_slice(load, FRAME) {
            load.slices += 1;
            load.paths += paths;
            slices.push(paths);
        }
        assert!(load.slices <= SLICES_AT_ONCE && load.paths <= PATHS_AT_ONCE);
        let times = slices.iter().map(|&paths| {
            let took = scene.per_slice + scene.per_path * paths;
            pace.measured(slice(paths, took));
            took
        });
        times.collect()
    }

    #[test]
    fn slices_grow_only_after_a_measurement() {
        let mut pace = Pace::new();
        let mut paths = FIRST_SLICE;
        while paths < MOST_PATHS {
            for slices in 0..FIRST_SLICES_AT_ONCE {
                let load = Load { slices, paths: 0 };
                assert_eq!(pace.next_slice(load, FULL_LOAD), Some(paths));
            }
            pace.measured(slice(paths, Duration::from_nanos(1)));
            paths *= 4;
        }
        assert_eq!(
            pace.next_slice(Load::default(), FULL_LOAD),
            Some(MOST_PATHS)
        );
    }

    #[test]
    fn it_learns_how_long_a_scene_takes() {
        let mut pace = Pace::new();
        for scene in [FOREST, SKY, FOREST] {
            for _ in 0..20 {
                frame(&mut pace, scene);
            }
            let time: Duration = frame(&mut pace, scene).iter().sum();
            assert!(time < FRAME.mul_f64(1.1), "{time:?}");
            let full = scene.per_path * PATHS_AT_ONCE > FRAME;
            assert!(!full || time > FRAME.mul_f64(0.7), "{time:?}");
        }
    }

    /// Slices of one size cannot tell how long a larger one takes. But whoever hands in
    /// one for the expected time learns it.
    #[test]
    fn a_picture_soon_fits_into_the_time_expected_for_it() {
        const PICTURE: u32 = 1 << 16;
        let mut pace = Pace::new();
        for _ in 0..20 {
            frame(&mut pace, FOREST);
        }
        let mut frames = 0;
        loop {
            let expected = pace.time_after_a_change(PICTURE).mul_f64(1.1);
            let paths = pace.next_slice(Load::default(), expected).unwrap();
            if paths >= PICTURE {
                break;
            }
            let took = FOREST.per_slice + FOREST.per_path * paths;
            pace.measured(slice(paths, took));
            frames += 1;
        }
        assert!(frames < 5, "{frames}");
        assert!(pace.time_after_a_change(PICTURE) < Duration::from_millis(18));
    }

    #[test]
    fn a_sudden_forest_is_a_surprise_only_once() {
        let mut pace = Pace::new();
        for _ in 0..20 {
            frame(&mut pace, SKY);
        }
        pace.changed();
        // What is still on its way says nothing about the forest.
        pace.measured(Measured {
            is_outdated: true,
            ..slice(MOST_PATHS, SKY.per_slice + SKY.per_path * MOST_PATHS)
        });
        // Even then, everybody else soon gets their turn on the card.
        let longest = *frame(&mut pace, FOREST).iter().max().unwrap();
        assert!(longest < LONGEST_SLICE.mul_f64(2.1), "{longest:?}");
        let slices = frame(&mut pace, FOREST);
        assert!(slices.iter().sum::<Duration>() < 2 * FRAME, "{slices:?}");
    }

    /// Other programs use the card too, and the first slice may find it asleep.
    #[test]
    fn one_slow_slice_is_soon_forgotten() {
        for scene in [SKY, FOREST] {
            for paths in [FIRST_SLICE, 1 << 16] {
                let mut pace = Pace::new();
                pace.measured(slice(paths, Duration::from_millis(500)));
                for _ in 0..12 {
                    frame(&mut pace, scene);
                }
                let time: Duration = frame(&mut pace, scene).iter().sum();
                let full = scene.per_path * PATHS_AT_ONCE > FRAME;
                assert!(!full || time > FRAME.mul_f64(0.6), "{paths}: {time:?}");
                assert!(
                    full || time > scene.per_path * MOST_PATHS,
                    "{paths}: {time:?}"
                );
            }
        }
    }

    #[test]
    fn there_is_always_some_progress() {
        let mut pace = Pace::new();
        pace.measured(slice(FIRST_SLICE, Duration::from_secs(1)));
        assert_eq!(pace.next_slice(Load::default(), FRAME), Some(FEWEST_PATHS));
        let busy = Load {
            slices: 1,
            paths: FEWEST_PATHS,
        };
        assert_eq!(pace.next_slice(busy, FRAME), None);
    }
}
