//! How far a sample may land from the middle of its pixel.
//!
//! Every sample counts the same, and the filter's shape decides where samples land. The
//! shape is Cycles' default, a Blackman-Harris window that reaches 1.5 pixels to each side,
//! so both renderers blur edges alike.

/// Half the window's width, in pixels.
const REACH: f64 = 1.5;

const STEPS: usize = 1024;

/// Turns an even random number into a distance from the middle of the pixel: entry
/// `i` belongs to the number `i / STEPS`.
pub(crate) fn table() -> Vec<f32> {
    let fine = 64 * STEPS;
    let place = |i: usize| REACH * (2.0 * i as f64 / fine as f64 - 1.0);
    let mut sum = 0.0;
    let mut sums = vec![0.0];
    for i in 0..fine {
        sum += 0.5 * (window(place(i)) + window(place(i + 1)));
        sums.push(sum);
    }
    let mut table = Vec::with_capacity(STEPS + 1);
    let mut i = 0;
    for step in 0..=STEPS {
        let wanted = sum * step as f64 / STEPS as f64;
        while i + 1 < fine && sums[i + 1] < wanted {
            i += 1;
        }
        let share = ((wanted - sums[i]) / (sums[i + 1] - sums[i])).clamp(0.0, 1.0);
        table.push((place(i) + share * (place(i + 1) - place(i))) as f32);
    }
    table
}

/// How much a place counts that is `x` pixels from the middle.
pub(crate) fn window(x: f64) -> f64 {
    let v = std::f64::consts::TAU * (x / (2.0 * REACH) + 0.5);
    0.35875 - 0.48829 * v.cos() + 0.14128 * (2.0 * v).cos() - 0.01168 * (3.0 * v).cos()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn samples_land_where_the_window_says() {
        let table = table();
        assert_eq!(table.len(), STEPS + 1);
        assert!(table.is_sorted(), "larger numbers land further right");
        assert_eq!(table[0], -REACH as f32);
        assert_eq!(table[STEPS], REACH as f32);
        assert!(table[STEPS / 2].abs() < 1e-6, "the middle stays the middle");
        for (i, x) in table.iter().enumerate() {
            let mirrored = table[STEPS - i];
            assert!((x + mirrored).abs() < 1e-5, "both sides are alike");
        }
        // The share of samples closer than half a pixel, counted and integrated.
        let counted = table.iter().filter(|x| x.abs() < 0.5).count() as f64 / STEPS as f64;
        let integral = |from: f64, to: f64| {
            let steps = 10_000;
            let width = (to - from) / steps as f64;
            (0..steps)
                .map(|i| window(from + (i as f64 + 0.5) * width) * width)
                .sum::<f64>()
        };
        let share = integral(-0.5, 0.5) / integral(-REACH, REACH);
        assert!((counted - share).abs() < 0.002, "{counted} and {share}");
    }
}
