//! Made-up drawings for tests: known light with noise that is the same on every run.

use std::path::PathBuf;

use crate::compare::{Drawings, measure};
use crate::{Comparison, Drawing, Goals, Kind, Object, Picture, View};

pub struct Noise(u64);

impl Noise {
    pub fn new(seed: u64) -> Self {
        Self(seed)
    }

    /// Even numbers from 0 to 1 (SplitMix64).
    fn next(&mut self) -> f64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        (z ^ (z >> 31)) as f64 / u64::MAX as f64
    }

    /// Never below zero, one on average, and `scatter` away from it as a rule.
    pub fn around_one(&mut self, scatter: f64) -> f64 {
        // Rare bright pixels among many dark ones, like light that is seldom found.
        let chance = 1.0 / (1.0 + scatter * scatter);
        if self.next() < chance {
            1.0 / chance
        } else {
            0.0
        }
    }
}

pub fn drawing(picture: Picture, shown: Vec<u32>, objects: &[(&str, Kind)]) -> Drawing {
    let object = |&(path, kind): &(&str, Kind)| Object {
        path: path.to_owned(),
        kind,
    };
    Drawing {
        distance: vec![1.0; shown.len()],
        picture,
        shown,
        objects: objects.iter().map(object).collect(),
        notes: Vec::new(),
        folder: PathBuf::new(),
    }
}

/// Of the made-up scene, in pixels.
const SIZE: [usize; 2] = [320, 200];

/// A gray wall with a dark box and a bright ball in front, noisy like a real picture.
fn scene(seed: u64, scatter: f64, box_light: f64, ball_at: f64) -> (Picture, Vec<u32>) {
    let mut noise = Noise::new(seed);
    let pixels = (0..SIZE[0] * SIZE[1]).map(|i| {
        let (x, y) = ((i % SIZE[0]) as f64, (i / SIZE[0]) as f64);
        let (light, number) = if (x - ball_at).hypot(y - 100.0) < 40.0 {
            (0.6, 2)
        } else if (40.0..110.0).contains(&x) && (60.0..150.0).contains(&y) {
            (box_light, 1)
        } else {
            (0.3, 3)
        };
        // Many samples: single pixels scatter a little and evenly.
        let sum: f64 = (0..16).map(|_| noise.around_one(scatter * 4.0)).sum();
        ([(light * sum / 16.0) as f32; 3], number)
    });
    let (colors, shown): (Vec<_>, Vec<_>) = pixels.unzip();
    let size = SIZE.map(|side| side as u32);
    (Picture::new(size, colors).unwrap(), shown)
}

/// Our picture of it next to those by Cycles, where the box has a brightness of 0.1 and the middle
/// of the ball is 220 pixels from the left.
pub fn compared(box_light: f64, ball_at: f64) -> Comparison {
    compared_with_noise(box_light, ball_at, 0.05)
}

/// `ours` is how noisy ours is. Cycles has 0.05.
pub fn compared_with_noise(box_light: f64, ball_at: f64, ours: f64) -> Comparison {
    let objects = [
        ("/Box", Kind::Matte),
        ("/Ball", Kind::Matte),
        ("/Wall", Kind::Matte),
    ];
    let drawn = |seed, scatter| {
        let (picture, shown) = scene(seed, scatter, 0.1, 220.0);
        drawing(picture, shown, &objects)
    };
    let drawings = Drawings {
        reference: drawn(1, 0.02),
        again: drawn(2, 0.05),
        artist: drawn(1, 0.0),
    };
    let (ours, _) = scene(3, ours, box_light, ball_at);
    let view = View::made_up(SIZE.map(|side| side as u32));
    measure(&view, 2048, Goals::FINISHED, ours, drawings)
}
