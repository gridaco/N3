use glam::{DVec2, UVec2, dvec2};

/// Pixels are drawn in tiles, so neighbors work together and share memory. Tiles at the
/// right and lower edge may reach beyond the picture.
const SIDE: u32 = 32;

const CELLS_PER_TILE: u32 = SIDE * SIDE;

/// The tiles of a picture, and the order in which they are drawn.
#[derive(Debug, Clone, Copy)]
pub(super) struct Tiles {
    count: u32,
    /// How far apart tiles are that follow each other, when they are read like a page.
    pub step: u32,
}

impl Tiles {
    pub fn over(size: UVec2) -> Self {
        let tiles = size.map(|side| side.div_ceil(SIDE));
        Self {
            count: tiles.element_product(),
            step: step_between(tiles),
        }
    }

    /// Pixels, and some more beyond the edge that stay empty.
    pub fn cells(&self) -> u32 {
        CELLS_PER_TILE * self.count
    }
}

/// A sky takes a hundredth of the time that a forest below it does. With steps like this,
/// every slice gets its share of both, and the time one took tells how long the next will
/// take.
fn step_between(tiles: UVec2) -> u32 {
    /// Steps of these shares of the width and the height spread evenly over a rectangle,
    /// however many are taken: the R2 sequence by Martin Roberts.
    const SHARES: DVec2 = dvec2(0.569_840_290_998_053_2, 0.754_877_666_246_692_7);
    /// Far enough to find a step that works. Even 420 has a number without a common divisor
    /// among any ten that follow each other.
    const REACH: i32 = 8;
    let best = SHARES * tiles.as_dvec2();
    let count = tiles.element_product();
    let mut closest = (f64::INFINITY, 1);
    for down in -REACH..=REACH {
        for right in -REACH..=REACH {
            let place = best.round() + dvec2(right.into(), down.into());
            let step = place.y * f64::from(tiles.x) + place.x;
            let step = step.rem_euclid(count.into()) as u32;
            let distance = ((place - best) / tiles.as_dvec2()).length_squared();
            // Without a common divisor, the steps visit every tile before they repeat.
            if distance < closest.0 && common_divisor(step, count) == 1 {
                closest = (distance, step);
            }
        }
    }
    closest.1
}

fn common_divisor(a: u32, b: u32) -> u32 {
    if b == 0 { a } else { common_divisor(b, a % b) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use glam::uvec2;

    /// The same as `tile_at` in `paths.wgsl`, which has only 32 bits.
    fn tile_at(tiles: Tiles, index: u32) -> u32 {
        let high = (index >> 9).checked_mul(tiles.step).unwrap() % tiles.count;
        let low = (index & 511).checked_mul(tiles.step).unwrap();
        (high << 9).checked_add(low).unwrap() % tiles.count
    }

    #[test]
    fn every_tile_is_visited_once() {
        let sizes = [(1, 1), (33, 32), (100, 1000), (1920, 1080), (16384, 16384)];
        for size in sizes {
            let tiles = Tiles::over(size.into());
            let mut seen = vec![false; tiles.count as usize];
            for index in 0..tiles.count {
                let tile = tile_at(tiles, index);
                let exact = u64::from(index) * u64::from(tiles.step) % u64::from(tiles.count);
                assert_eq!(u64::from(tile), exact, "{size:?}");
                assert!(!std::mem::replace(&mut seen[tile as usize], true));
            }
        }
    }

    #[test]
    fn a_few_tiles_are_a_sample_of_the_whole_picture() {
        let sizes = [
            (960, 540),
            (1080, 1920),
            (1280, 720),
            (1920, 1080),
            (2000, 1520),
            (2560, 1440),
            (3840, 2160),
        ];
        for size in sizes {
            let tiles = Tiles::over(size.into());
            let across = uvec2(size.0, size.1).map(|side| side.div_ceil(SIDE));
            // The fair share of each quarter is 4 of 16 tiles. None is left out, and none
            // gets twice its share.
            for first in 0..tiles.count - 16 {
                let mut quarters = [0; 4];
                for index in first..first + 16 {
                    let tile = tile_at(tiles, index);
                    let quarter = 2 * uvec2(tile % across.x, tile / across.x) / across;
                    quarters[(2 * quarter.y + quarter.x) as usize] += 1;
                }
                let fair = quarters.iter().all(|count| (1..8).contains(count));
                assert!(fair, "{size:?}: {quarters:?}");
            }
        }
    }
}
