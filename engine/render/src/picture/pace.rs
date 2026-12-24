use std::time::Duration;

/// The longest the graphics card may be busy with one slice. The rest of the computer
/// draws its windows on the same card and waits this long at worst.
const LONGEST_SLICE: Duration = Duration::from_millis(30);

/// This much work ahead keeps the card busy while the processor prepares more.
pub(crate) const FULL_LOAD: Duration = LONGEST_SLICE.saturating_mul(2);

/// More would only cost memory: a card is fully busy long before.
pub(super) const MOST_PATHS: u32 = 1 << 19;

/// Smaller slices are hardly faster: most of their time goes into starting the programs.
const FEWEST_PATHS: u32 = 1 << 10;

const FIRST_SLICE: u32 = 1 << 12;

/// Until the first one is measured.
const FIRST_SLICES_AT_ONCE: usize = 2;

/// More would keep the processor busy, not the card.
const SLICES_AT_ONCE: usize = 8;

/// The camera may turn from an empty sky to a forest, where every path takes a hundred
/// times as long. This much work is on its way before anybody notices.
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

    /// How long this many paths take in all, as far as anybody knows yet.
    pub fn time_for(&self, paths: u32) -> Duration {
        let time = self.seconds_per_path * f64::from(paths);
        let slices = (time / LONGEST_SLICE.as_secs_f64()).ceil().max(1.0);
        Duration::from_secs_f64(slices * self.seconds_per_slice + time)
    }

    pub fn measured(&mut self, paths: u32, took: Duration) {
        // A small slice mostly tells how long the start takes, a large one how long the
        // paths take. At this size, both take about as long.
        let size = f64::from(paths) / f64::from(1 << 15);
        let mut surprise = took.as_secs_f64() - self.seconds(Load { slices: 1, paths });
        if surprise < 0.0 {
            // It may have been luck.
            surprise *= 0.5;
        }
        let share = surprise / (1.0 + size * size);
        self.seconds_per_slice = (self.seconds_per_slice + share).max(0.0);
        self.seconds_per_path =
            (self.seconds_per_path + share * size / f64::from(1 << 15)).max(0.0);
        self.allowed = self.allowed.max((4 * paths).min(MOST_PATHS));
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
            pace.measured(paths, took);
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
            pace.measured(paths, Duration::from_nanos(1));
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
            let expected = pace.time_for(PICTURE).mul_f64(1.1);
            let paths = pace.next_slice(Load::default(), expected).unwrap();
            if paths >= PICTURE {
                break;
            }
            pace.measured(paths, FOREST.per_slice + FOREST.per_path * paths);
            frames += 1;
        }
        assert!(frames < 5, "{frames}");
        assert!(pace.time_for(PICTURE) < Duration::from_millis(18));
    }

    #[test]
    fn a_sudden_forest_is_a_surprise_only_once() {
        let mut pace = Pace::new();
        for _ in 0..20 {
            frame(&mut pace, SKY);
        }
        frame(&mut pace, FOREST);
        let slices = frame(&mut pace, FOREST);
        assert!(slices.iter().sum::<Duration>() < 2 * FRAME, "{slices:?}");
    }

    #[test]
    fn there_is_always_some_progress() {
        let mut pace = Pace::new();
        pace.measured(FIRST_SLICE, Duration::from_secs(1));
        assert_eq!(pace.next_slice(Load::default(), FRAME), Some(FEWEST_PATHS));
        let busy = Load {
            slices: 1,
            paths: FEWEST_PATHS,
        };
        assert_eq!(pace.next_slice(busy, FRAME), None);
    }
}
