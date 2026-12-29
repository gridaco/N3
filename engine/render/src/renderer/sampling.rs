//! The random numbers of the shaders. All of it is in `sampling.wgsl`, and here are its
//! tests.

/// Goes before every shader that rolls dice.
pub(super) const SHADER: &str = include_str!("../shaders/sampling.wgsl");

#[cfg(test)]
mod tests {
    use glam::{Vec2, Vec3, Vec4, vec3};

    use super::SHADER;
    use crate::gpu::testing::{ask, test_gpu};

    /// The numbers that the first samples get in each place: a pixel and a purpose.
    fn rolls_of(places: &[(u32, u32)], samples: u32) -> Vec<Vec2> {
        let question = "
struct Question { sample: u32, pixel: u32, purpose: u32, padding: u32 }
alias Answer = vec2f;

fn answer(q: Question) -> Answer {
    return roll(Dice(q.sample, mix_bits(q.pixel)), q.purpose);
}
";
        let questions: Vec<[u32; 4]> = places
            .iter()
            .flat_map(|&(pixel, purpose)| (0..samples).map(move |s| [s, pixel, purpose, 0]))
            .collect();
        ask(
            &test_gpu(),
            &[SHADER, question],
            [None; 3],
            |_| {},
            &questions,
        )
    }

    /// What makes these numbers better than chance: cut the square into 256 equal
    /// boxes, in any of nine ways, and 256 samples put exactly one point in each.
    #[test]
    fn samples_spread_evenly() {
        for (pixel, purpose) in [(0, 0), (1, 0), (12345, 7), (921_599, 51)] {
            let points = rolls_of(&[(pixel, purpose)], 256);
            assert!(
                points
                    .iter()
                    .all(|p| p.min_element() >= 0.0 && p.max_element() < 1.0)
            );
            for across in 0..=8 {
                let (columns, rows) = (1 << across, 1 << (8 - across));
                let mut filled = [false; 256];
                for p in &points {
                    let column = (p.x * columns as f32) as usize;
                    let row = (p.y * rows as f32) as usize;
                    filled[row * columns + column] = true;
                }
                let empty = filled.iter().filter(|filled| !**filled).count();
                assert_eq!(empty, 0, "pixel {pixel}, {columns} by {rows} boxes");
            }
        }
    }

    /// Numbers for different purposes and different pixels must not follow each other, or
    /// the picture would show patterns.
    #[test]
    fn rolls_do_not_follow_each_other() {
        const SAMPLES: usize = 256;
        const PAIRS: usize = 200;
        // Neighbors in the picture, and neighbors among the purposes.
        let places: Vec<(u32, u32)> = (0..2 * PAIRS as u32).map(|i| (i / 8, i % 8)).collect();
        let points = rolls_of(&places, SAMPLES as u32);
        let mut worst = 0.0f32;
        let mut sum_of_squares = 0.0;
        let (rows, _) = points.as_chunks::<SAMPLES>();
        for [one, two] in rows.as_chunks().0 {
            for (a, b) in [(Vec2::X, Vec2::X), (Vec2::Y, Vec2::Y), (Vec2::X, Vec2::Y)] {
                let sum: f32 = one
                    .iter()
                    .zip(two)
                    .map(|(p, q)| (p.dot(a) - 0.5) * (q.dot(b) - 0.5))
                    .sum();
                // In units of what chance would give two rows of unrelated numbers.
                let likeness = 12.0 * sum / (SAMPLES as f32).sqrt();
                worst = worst.max(likeness.abs());
                sum_of_squares += likeness * likeness;
            }
        }
        let spread = (sum_of_squares / (3 * PAIRS) as f32).sqrt();
        // Perfect Owen scrambling has a spread of 1.13, the square root of 9/7. Our quick
        // stand-in for it reaches 1.25.
        assert!(spread < 1.35, "spread {spread}");
        assert!(worst < 5.0 * 1.25, "worst {worst}");
    }

    /// Each new candidate replaces the current choice with a probability
    /// proportional to its weight. With equal weights every slot must win
    /// equally often. Adjacent samples of one Sobol dimension are correlated
    /// enough to give the third slot one third of the wins instead of a quarter.
    #[test]
    fn every_candidate_has_its_share() {
        let question = "
alias Question = u32;
alias Answer = vec2u;
fn answer(pixel: Question) -> Answer {
    let dice = Dice(0u, mix_bits(pixel));
    let weights = vec4f(2, 1, 7, 3);
    var choice = vec2u(0);
    var total = weights[0];
    for (var i = 1u; i < 4u; i++) {
        if replaces(dice, 0u, i, 1.0, f32(i + 1u)) {
            choice.x = i;
        }
        total += weights[i];
        if replaces(dice, 4u, i, weights[i], total) {
            choice.y = i;
        }
    }
    return choice;
}
";
        let count = 1u32 << 16;
        let questions: Vec<_> = (0..count).collect();
        let chosen: Vec<[u32; 2]> = ask(
            &test_gpu(),
            &[SHADER, question],
            [None; 3],
            |_| {},
            &questions,
        );
        let mut wins = [[0u32; 4]; 2];
        for [equal, weighted] in chosen {
            wins[0][equal as usize] += 1;
            wins[1][weighted as usize] += 1;
        }
        for (slots, weights) in wins.into_iter().zip([[1.; 4], [2., 1., 7., 3.]]) {
            let total = weights.iter().sum::<f32>();
            for (value, weight) in slots.into_iter().zip(weights) {
                let p = weight / total;
                let expected = count as f32 * p;
                // Five standard deviations for each binomial count.
                let allowance = 5.0 * (expected * (1.0 - p)).sqrt();
                assert!((value as f32 - expected).abs() < allowance, "{slots:?}");
            }
        }
    }

    /// Directions on a matte surface: all on its upper side, and each as likely as its
    /// cosine says.
    #[test]
    fn matte_directions_follow_the_cosine() {
        let question = "
struct Question { normal: vec3f, sample: u32 }
alias Answer = vec4f;

fn answer(q: Question) -> Answer {
    return vec4f(on_matte_hemisphere(roll(Dice(q.sample, 9u), 0u), q.normal), 0.0);
}
";
        let samples = 1 << 14;
        for normal in [
            Vec3::X,
            Vec3::NEG_Y,
            Vec3::Z,
            Vec3::NEG_Z,
            vec3(1e-4, -1e-4, -1.0).normalize(),
            vec3(0.3, -0.5, 0.8).normalize(),
        ] {
            let questions: Vec<[f32; 4]> = (0..samples)
                .map(|sample| [normal.x, normal.y, normal.z, f32::from_bits(sample)])
                .collect();
            let directions: Vec<Vec4> = ask(
                &test_gpu(),
                &[SHADER, question],
                [None; 3],
                |_| {},
                &questions,
            );
            let mut mean = Vec3::ZERO;
            let mut mean_square = 0.0;
            for direction in directions.iter().map(|d| d.truncate()) {
                assert!((direction.length() - 1.0).abs() < 1e-5, "{direction}");
                assert!(direction.dot(normal) >= -1e-6, "{direction} is below");
                mean += direction / samples as f32;
                mean_square += direction.dot(normal).powi(2) / samples as f32;
            }
            // The averages of the cosine and of its square, worked out by hand.
            let off = mean.distance(normal * 2.0 / 3.0);
            assert!(off < 1e-3, "{normal}: {mean}");
            assert!((mean_square - 0.5).abs() < 1e-3, "{normal}: {mean_square}");
        }
    }
}
