//! What a person would notice when the two pictures take turns on a screen.
//!
//! This is NVIDIA's FLIP: 0 where nothing can be seen, 1 where nothing is alike. Both
//! pictures are shown the same way first, because eyes see screens and not nits.

use nv_flip::{DEFAULT_PIXELS_PER_DEGREE, FlipImageRgb8};
use serde::Serialize;

use crate::{Drawing, Kind, Picture, luminance};

/// Side of the spots that are judged one by one, in pixels. Large enough to average noise,
/// small enough that a shifted edge fills a good part of one.
pub const SPOT: usize = 24;

/// How many times as far as chance a spot must be off before it is a finding.
///
/// The picture itself tells what chance does in it: where Cycles drawn again is farther off
/// than ours, that is luck, and somewhere else ours has the same luck. So the limit is higher
/// in a scene where two bright dots can fall side by side. Measured on the room, the ball
/// chart and a museum exhibit, with 64 and with 256 samples: in 58 pairings of drawings that
/// differed only in their random numbers it was 1.43 times at most. Of 119 objects moved by
/// two pixels, 100 were beyond the limit in every pairing. The others are tiny or look
/// almost the same after such a move, like level rings around a ball.
const CHANCE: f64 = 2.0;

/// How visible the difference between two pictures is.
#[derive(Clone, Debug, PartialEq)]
pub struct Visible {
    /// The average over the whole picture.
    pub mean: f64,
    /// One value for each pixel.
    pub map: Vec<f32>,
}

/// A square part of the picture and how visible the difference is there.
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct Spot {
    /// Column and row of its top left pixel.
    pub corner: [usize; 2],
    pub ours: f64,
    /// The same number for Cycles drawn again with other random numbers.
    pub cycles_again: f64,
}

impl Spot {
    /// How much more ours differs than Cycles differs from itself.
    pub fn excess(&self) -> f64 {
        self.ours - self.cycles_again
    }

    /// Whether ours differs by more than `chance` explains, and by more than the goal.
    pub fn stands_out(&self, goal: f64, chance: f64) -> bool {
        self.excess() > goal.max(CHANCE * chance)
    }
}

/// What to multiply both pictures with before they are shown, chosen from the reference
/// alone: the brightest twentieth of what it shows comes out almost white. Lights do not
/// count, because next to them everything else would be black.
pub fn exposure(reference: &Drawing) -> f64 {
    let is_light =
        |number: u32| number > 0 && reference.objects[number as usize - 1].kind == Kind::Light;
    let shown = reference.picture.pixels().iter().zip(&reference.shown);
    let levels = |lights: bool| -> Vec<f64> {
        shown
            .clone()
            .filter(|(_, number)| lights || !is_light(**number))
            .map(|(color, _)| luminance(*color))
            .filter(|level| *level > 0.0)
            .collect()
    };
    let mut lit = levels(false);
    if lit.is_empty() {
        lit = levels(true);
    }
    if lit.is_empty() {
        return 1.0; // a black picture stays black
    }
    lit.sort_by(f64::total_cmp);
    tidy(0.8 / lit[(lit.len() - 1) * 95 / 100])
}

/// Rounded to two digits, so that people can say and repeat it.
fn tidy(value: f64) -> f64 {
    let places = 1 - value.log10().floor() as i32;
    let by = 10f64.powi(places.abs());
    match places >= 0 {
        true => (value * by).round() / by,
        false => (value / by).round() * by,
    }
}

/// The picture as a screen shows it, in sRGB with 8 bits for each color.
pub fn on_screen(picture: &Picture, exposure: f64) -> Vec<u8> {
    let values = picture.pixels().iter().flatten();
    values
        .map(|&v| screen_value(f64::from(v) * exposure))
        .collect()
}

pub(crate) fn screen_value(linear: f64) -> u8 {
    let v = linear.clamp(0.0, 1.0);
    let bent = if v <= 0.0031308 {
        12.92 * v
    } else {
        1.055 * v.powf(1.0 / 2.4) - 0.055
    };
    (bent * 255.0).round() as u8
}

/// Compares two pictures that were made ready for the screen.
pub fn difference(reference: &[u8], ours: &[u8], size: [u32; 2]) -> Visible {
    let [reference, ours] =
        [reference, ours].map(|p| FlipImageRgb8::with_data(size[0], size[1], p));
    // The library's usual viewer: 70 centimeters from a screen 70 centimeters wide with 3840 pixels.
    let map = nv_flip::flip(&reference, &ours, DEFAULT_PIXELS_PER_DEGREE).to_vec();
    let sum: f64 = map.iter().map(|&v| f64::from(v)).sum();
    Visible {
        mean: sum / map.len() as f64,
        map,
    }
}

/// The places where ours differs most, compared with how much Cycles differs from itself
/// there. No two are closer to each other than `apart` pixels. The second number is what
/// chance does at a spot: how much farther Cycles is off than ours where that is worst.
pub fn worst_spots(
    ours: &Visible,
    again: &Visible,
    width: usize,
    count: usize,
    apart: usize,
) -> (Vec<Spot>, f64) {
    let mut spots: Vec<Spot> = spots(&ours.map, width)
        .zip(spots(&again.map, width))
        .map(|((corner, ours), (_, cycles_again))| Spot {
            corner,
            ours,
            cycles_again,
        })
        .collect();
    spots.sort_by(|a, b| b.excess().total_cmp(&a.excess()));
    let chance = spots.last().map_or(0.0, |spot| -spot.excess()).max(0.0);
    let mut worst: Vec<Spot> = Vec::new();
    for spot in spots {
        let near = |other: &Spot| (0..2).all(|i| spot.corner[i].abs_diff(other.corner[i]) < apart);
        if worst.len() < count && !worst.iter().any(near) {
            worst.push(spot);
        }
    }
    (worst, chance)
}

/// The average of a map in every spot. They overlap, so that a mistake is never only seen
/// by its half in two of them.
pub(crate) fn spots(map: &[f32], width: usize) -> impl Iterator<Item = ([usize; 2], f64)> {
    let height = map.len() / width;
    let side = side_in([width, height]);
    let sums = Sums::new(map, width);
    let steps = move |length: usize| (0..=(length - side)).step_by(SPOT / 4);
    steps(height)
        .flat_map(move |row| steps(width).map(move |column| [column, row]))
        .map(move |corner| (corner, sums.mean(corner, side)))
}

/// Where the pixels of a spot are in a picture.
pub(crate) fn pixels_of_spot(
    [left, top]: [usize; 2],
    size: [u32; 2],
) -> impl Iterator<Item = usize> {
    let size = size.map(|side| side as usize);
    let side = side_in(size);
    (0..side * side).map(move |i| (top + i / side) * size[0] + left + i % side)
}

/// Side of the spots in a picture. A tiny one is a single spot.
fn side_in(size: [usize; 2]) -> usize {
    SPOT.min(size[0]).min(size[1])
}

/// Sums over everything above and to the left of each pixel. With them the average of any
/// rectangle takes four additions.
struct Sums {
    sums: Vec<f64>,
    stride: usize,
}

impl Sums {
    fn new(values: &[f32], width: usize) -> Self {
        let stride = width + 1;
        let mut sums = vec![0.0; stride * (values.len() / width + 1)];
        for (i, &value) in values.iter().enumerate() {
            let at = (i / width + 1) * stride + i % width + 1;
            sums[at] = f64::from(value) + sums[at - 1] + sums[at - stride] - sums[at - stride - 1];
        }
        Self { sums, stride }
    }

    fn mean(&self, [column, row]: [usize; 2], side: usize) -> f64 {
        let at = |c: usize, r: usize| self.sums[r * self.stride + c];
        let (right, bottom) = (column + side, row + side);
        let sum = at(right, bottom) - at(column, bottom) - at(right, row) + at(column, row);
        sum / (side * side) as f64
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::drawing;

    #[test]
    fn the_screen_shows_known_colors() {
        // Half the light is 188 of 255 on an sRGB screen, and mid gray needs a fifth of it.
        let picture = Picture::new([3, 1], vec![[0.0; 3], [0.5; 3], [0.2140; 3]]).unwrap();
        let shown = on_screen(&picture, 1.0);
        assert_eq!([shown[0], shown[3], shown[6]], [0, 188, 127]);
        assert_eq!(on_screen(&picture, 2.0)[3], 255);
    }

    #[test]
    fn exposure_looks_at_what_is_lit_and_not_at_the_lamp() {
        let pixels = (0..1000).map(|i| match i {
            0..500 => [0.0; 3],   // nothing there
            500..900 => [0.1; 3], // a wall
            _ => [5000.0; 3],     // the lamp
        });
        let picture = Picture::new([1000, 1], pixels.collect()).unwrap();
        let shown = (0..1000).map(|i| [0, 1, 2][(i >= 500) as usize + (i >= 900) as usize]);
        let kinds = [("/Wall", Kind::Matte), ("/Lamp", Kind::Light)];
        assert_eq!(exposure(&drawing(picture, shown.collect(), &kinds)), 8.0);
    }

    #[test]
    fn a_tidy_number_has_two_digits() {
        for (value, tidied) in [
            (1.6449, 1.6),
            (0.034_51, 0.035),
            (123.0, 120.0),
            (9.96, 10.0),
        ] {
            assert_eq!(tidy(value), tidied);
        }
    }

    #[test]
    fn the_same_picture_has_no_difference_and_the_opposite_one_has() {
        let (white, black) = (vec![255; 64 * 64 * 3], vec![0; 64 * 64 * 3]);
        assert_eq!(difference(&white, &white, [64, 64]).mean, 0.0);
        assert!(difference(&white, &black, [64, 64]).mean > 0.9);
    }

    #[test]
    fn the_worst_spot_is_where_something_moved() {
        // A bright square on gray, and the same square two pixels further right.
        let square = |left: usize| {
            let inside =
                |i: usize| (left..left + 40).contains(&(i % 200)) && (60..100).contains(&(i / 200));
            let pixels = (0..200 * 150).flat_map(|i| [if inside(i) { 200 } else { 90 }; 3]);
            pixels.collect::<Vec<u8>>()
        };
        let size = [200, 150];
        let (moved, same) = (
            difference(&square(80), &square(82), size),
            difference(&square(80), &square(80), size),
        );
        let (spots, _) = worst_spots(&moved, &same, 200, 2, 30);
        assert_eq!(spots.len(), 2);
        for spot in &spots {
            let covers = |edge: &usize| (spot.corner[0]..spot.corner[0] + SPOT).contains(edge);
            assert!(
                [80, 120].iter().any(covers),
                "not at a side of the square: {spot:?}"
            );
            assert!(spot.ours > 0.05 && spot.cycles_again == 0.0, "{spot:?}");
        }
        assert!(spots[0].corner[0].abs_diff(spots[1].corner[0]) >= 30);
    }

    /// A map of 240 by 120 pixels with nothing but some spots that differ.
    fn map(spots: &[([usize; 2], f32)]) -> Visible {
        let mut map = vec![0.0; 240 * 120];
        for &([left, top], value) in spots {
            for i in 0..SPOT * SPOT {
                map[(top + i / SPOT) * 240 + left + i % SPOT] = value;
            }
        }
        Visible { mean: 0.0, map }
    }

    #[test]
    fn what_happens_to_both_is_chance() {
        // Bright dots fell into one spot of ours, and into another one of Cycles.
        let again = map(&[([120, 72], 0.04)]);
        let (worst, chance) = worst_spots(&map(&[([24, 48], 0.05)]), &again, 240, 3, 30);
        assert_eq!(worst[0].corner, [24, 48]);
        assert!((chance - 0.04).abs() < 1e-6 && !worst[0].stands_out(0.02, chance));

        // Something that moved is farther off than Cycles is anywhere.
        let ours = map(&[([24, 48], 0.05), ([168, 24], 0.12)]);
        let (worst, chance) = worst_spots(&ours, &again, 240, 3, 30);
        assert_eq!(worst[0].corner, [168, 24]);
        assert!(worst[0].stands_out(0.02, chance) && !worst[1].stands_out(0.02, chance));
    }

    #[test]
    fn a_mistake_is_seen_whole_wherever_it_is() {
        let (worst, _) = worst_spots(&map(&[([30, 42], 0.05)]), &map(&[]), 240, 1, 30);
        assert_eq!(worst[0].corner, [30, 42]);
        assert!((worst[0].ours - 0.05).abs() < 1e-6, "{worst:?}");
    }

    #[test]
    fn a_difference_within_the_goal_never_stands_out() {
        let (worst, chance) = worst_spots(&map(&[([24, 48], 0.019)]), &map(&[]), 240, 1, 30);
        assert_eq!(chance, 0.0);
        assert!(!worst[0].stands_out(0.02, chance));
    }
}
