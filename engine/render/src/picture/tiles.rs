use glam::UVec2;

/// Pixels are drawn in tiles, so neighbors work together and share memory. Tiles at the
/// right and lower edge may reach beyond the picture.
const SIDE: u32 = 32;

pub(super) const CELLS_PER_TILE: u32 = SIDE * SIDE;

pub(super) fn tiles_in(size: UVec2) -> u32 {
    let tiles = size.map(|side| side.div_ceil(SIDE));
    tiles.x * tiles.y
}

/// How far apart in the picture tiles are that follow each other.
///
/// A sky takes a hundredth of the time that a forest below it does. With steps like this,
/// every slice gets its share of both, and the time one took tells how long the next will
/// take.
pub(super) fn step_between(tiles: u32) -> u32 {
    // Steps of this share of the whole spread evenly, however many are taken, and so do
    // steps of its powers. Shaders multiply in 32 bits.
    const GOLDEN: f64 = 0.618_033_988_749_894_9;
    let mut step = GOLDEN * f64::from(tiles);
    while step * f64::from(tiles) > f64::from(u32::MAX / 2) {
        step *= GOLDEN;
    }
    // Without a common divisor, the steps visit every tile before they repeat.
    (step as u32..)
        .find(|&step| common_divisor(step, tiles) == 1)
        .expect("a prime number comes soon")
}

fn common_divisor(a: u32, b: u32) -> u32 {
    if b == 0 { a } else { common_divisor(b, a % b) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use glam::uvec2;

    #[test]
    fn every_tile_is_visited_once() {
        let sizes = [(1, 1), (33, 32), (100, 1000), (1920, 1080), (16384, 16384)];
        for size in sizes {
            let tiles = tiles_in(size.into());
            let step = step_between(tiles);
            let mut seen = vec![false; tiles as usize];
            for i in 0..tiles {
                let tile = i.checked_mul(step).expect("too large for the shaders") % tiles;
                assert!(!std::mem::replace(&mut seen[tile as usize], true));
            }
        }
    }

    #[test]
    fn a_few_tiles_are_a_sample_of_the_whole_picture() {
        for size in [uvec2(960, 540), uvec2(1920, 1080), uvec2(3840, 2160)] {
            let columns = size.x.div_ceil(SIDE);
            let tiles = tiles_in(size);
            let step = step_between(tiles);
            // Cut into 4 by 4 parts, the fair share of each is 4 of 64 tiles. None is left
            // out, and none gets twice its share.
            for slice in 0..tiles / 64 {
                let mut parts = [0; 16];
                for i in 0..64 {
                    let tile = (64 * slice + i) * step % tiles;
                    let place = SIDE * uvec2(tile % columns, tile / columns);
                    let part = 4 * place / size;
                    parts[(4 * part.y + part.x) as usize] += 1;
                }
                let fair = parts.iter().all(|count| (1..8).contains(count));
                assert!(fair, "{size}: {parts:?}");
            }
        }
    }
}
