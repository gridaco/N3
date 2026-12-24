//! How noisy our picture is next to Cycles with as many samples.
//!
//! A renderer can be right and still need more samples than Cycles for an equally calm
//! picture. It then looks more different than Cycles does from itself, and whoever reads the
//! numbers should know why. The number is a hint and changes no verdict: a fine pattern in the
//! wrong place also changes from pixel to pixel, and must not pass as noise.

/// From here on ours is noisier than Cycles for sure. Chance moves the number by 2% at most,
/// measured in 58 pairings of real drawings that differed only in their random numbers.
pub const NOISIER: f64 = 1.1;

/// Side of the squares that have a vote, in pixels.
const SQUARE: usize = 16;

/// How many times as noisy ours is as Cycles drawn a second time. The three pictures are the
/// reference, ours and that one, the way a screen shows them. The reference has a little
/// noise of its own, which pulls the number towards 1: half the samples give 1.36, not 1.41.
///
/// Noise changes from one pixel to the next and a mistake in the light hardly does, so only
/// that change counts, between neighbors that show the same object. Every square of the
/// picture has one vote and the middle one wins: something that moved has no say then.
pub fn times_as_noisy([reference, ours, again]: [&[u8]; 3], shown: &[u32], width: usize) -> f64 {
    // The same color one pixel on is three numbers later.
    let change = |picture: &[u8], i: usize| {
        let off = |i: usize| i64::from(picture[i]) - i64::from(reference[i]);
        (off(i) - off(i + 3)).pow(2)
    };
    let starts = |length: usize| (0..length).step_by(SQUARE);
    let mut votes = Vec::new();
    for (top, left) in starts(shown.len() / width).flat_map(|y| starts(width).map(move |x| (y, x)))
    {
        let mut sums = [0, 0];
        for row in top..(top + SQUARE).min(shown.len() / width) {
            for pixel in row * width + left..row * width + (left + SQUARE).min(width - 1) {
                if shown[pixel] == shown[pixel + 1] {
                    for i in 3 * pixel..3 * pixel + 3 {
                        sums[0] += change(ours, i);
                        sums[1] += change(again, i);
                    }
                }
            }
        }
        if sums[1] > 0 {
            votes.push((sums[0] as f64 / sums[1] as f64).sqrt());
        }
    }
    votes.sort_by(f64::total_cmp);
    votes.get(votes.len() / 2).copied().unwrap_or(1.0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::Noise;

    const WIDTH: usize = 160;

    /// A gray picture with a lighter square whose left side is at `left`.
    fn picture(seed: u64, scatter: f64, left: usize) -> Vec<u8> {
        let mut noise = Noise::new(seed);
        let gray = |i: usize| match (left..left + 40).contains(&(i % WIDTH)) && i / WIDTH > 30 {
            true => 180.0,
            false => 110.0,
        };
        let pixels = (0..WIDTH * 100).flat_map(|i| {
            let grain: f64 =
                (0..12).map(|_| noise.around_one(1.0) - 1.0).sum::<f64>() / 12f64.sqrt();
            [(gray(i) + scatter * grain).round() as u8; 3]
        });
        pixels.collect()
    }

    fn times(scatter: f64, left: usize) -> f64 {
        let shown: Vec<u32> = (0..WIDTH * 100)
            .map(|i| u32::from((60..100).contains(&(i % WIDTH)) && i / WIDTH > 30))
            .collect();
        let [reference, ours, again] = [
            picture(1, 1.0, 60),
            picture(2, scatter, left),
            picture(3, 4.0, 60),
        ];
        times_as_noisy([&reference, &ours, &again], &shown, WIDTH)
    }

    #[test]
    fn as_many_samples_of_the_same_renderer_are_as_noisy() {
        assert!((times(4.0, 60) - 1.0).abs() < 0.05, "{}", times(4.0, 60));
    }

    #[test]
    fn twice_the_noise_is_seen() {
        assert!((times(8.0, 60) - 2.0).abs() < 0.15, "{}", times(8.0, 60));
    }

    #[test]
    fn a_square_that_moved_is_no_noise() {
        assert!((times(4.0, 62) - 1.0).abs() < 0.08, "{}", times(4.0, 62));
    }
}
