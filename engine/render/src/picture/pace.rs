use std::time::Duration;

/// The longest the graphics card may be busy with one slice. The rest of the computer
/// draws its windows on the same card and waits this long at worst.
const LONGEST_SLICE: Duration = Duration::from_millis(30);

/// More would only cost memory: a card is fully busy long before.
pub(crate) const MOST_PATHS: u32 = 1 << 19;

const FIRST_SLICE: u32 = 4096;

/// Decides how many paths one slice may follow.
///
/// Nobody knows beforehand how long a scene takes. So the first slice is tiny, and every
/// measured one allows the next to be twice as large, until slices fill their time.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Pace {
    allowed: u32,
    seconds_per_path: f64,
}

impl Pace {
    pub fn new() -> Self {
        Self {
            allowed: FIRST_SLICE,
            seconds_per_path: 0.0,
        }
    }

    /// How many paths to follow next, when they should take no longer than `time`.
    pub fn paths_within(&self, time: Duration) -> u32 {
        let fitting = time.min(LONGEST_SLICE).as_secs_f64() / self.seconds_per_path;
        // An unknown speed divides by zero, which leaves `allowed` to decide.
        (fitting.min(f64::from(self.allowed)) as u32).max(1)
    }

    pub fn expected(&self, paths: u32) -> Duration {
        Duration::from_secs_f64(self.seconds_per_path * f64::from(paths))
    }

    pub fn measured(&mut self, paths: u32, took: Duration) {
        // Some parts of a picture take longer than others. A fast slice lowers the
        // expectation only slowly, so a slow part that follows does not take us by surprise.
        let seconds = took.as_secs_f64() / f64::from(paths);
        self.seconds_per_path = seconds.max(0.8 * self.seconds_per_path);
        self.allowed = self.allowed.max((2 * paths).min(MOST_PATHS));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MICROSECOND: Duration = Duration::from_micros(1);

    #[test]
    fn slices_grow_only_after_a_measurement() {
        let mut pace = Pace::new();
        assert_eq!(pace.paths_within(LONGEST_SLICE), FIRST_SLICE);
        assert_eq!(pace.paths_within(LONGEST_SLICE), FIRST_SLICE);
        pace.measured(FIRST_SLICE, MICROSECOND);
        assert_eq!(pace.paths_within(LONGEST_SLICE), 2 * FIRST_SLICE);
        for _ in 0..20 {
            let paths = pace.paths_within(LONGEST_SLICE);
            pace.measured(paths, MICROSECOND);
        }
        assert_eq!(pace.paths_within(LONGEST_SLICE), MOST_PATHS);
    }

    #[test]
    fn a_slow_scene_keeps_slices_short() {
        let mut pace = Pace::new();
        // Eight microseconds for each path.
        pace.measured(FIRST_SLICE, FIRST_SLICE * 8 * MICROSECOND);
        assert_eq!(pace.paths_within(LONGEST_SLICE), 3750);
        assert_eq!(pace.paths_within(Duration::from_millis(1)), 125);
        // One fast slice does not make it careless.
        pace.measured(3000, MICROSECOND);
        assert_eq!(pace.paths_within(LONGEST_SLICE), 4687);
        // There is always some progress.
        assert_eq!(pace.paths_within(Duration::ZERO), 1);
    }
}
