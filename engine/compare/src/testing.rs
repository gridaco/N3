//! Made-up drawings for tests: known light with noise that is the same on every run.

use std::path::PathBuf;

use crate::{Drawing, Kind, Object, Picture};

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
