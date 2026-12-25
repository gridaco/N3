//! Puts the tiles of a picture next to each other.
//!
//! Large pictures often come as many files, one for each square of places from one whole
//! number to the next. They are numbered from 1001 at the lower left, with ten in a row.

use glam::{UVec2, uvec2};

use super::file::{Numbers, Raw};
use super::pixels::Meaning;

/// Where a tile is, by its number.
pub fn place(number: &str) -> Option<UVec2> {
    let place = number.parse::<u32>().ok()?.checked_sub(1001)?;
    Some(uvec2(place % 10, place / 10))
}

/// One picture from tiles that may be of different kinds and sizes. The first corner of the
/// lowest and leftmost tile is at its lower left corner. Where there is no tile, all numbers
/// are zero.
pub struct Joined {
    pub raw: Raw,
    /// The lowest column and row.
    pub first: UVec2,
    /// How many columns and rows there are.
    pub count: UVec2,
}

/// `most` is how many pixels the joined picture may have in each direction. `read` reads
/// one of the tiles, by its place in the list.
pub fn join(
    places: &[UVec2],
    most: u32,
    mut read: impl FnMut(usize) -> Result<(Raw, Meaning<'static>), String>,
) -> Result<Joined, String> {
    let first = places
        .iter()
        .copied()
        .reduce(UVec2::min)
        .ok_or("it has no tiles")?;
    let last = places.iter().copied().fold(first, UVec2::max);
    let count = last - first + 1;
    let room = UVec2::splat(most) / count;
    let mut tiles = Vec::with_capacity(places.len());
    for tile in 0..places.len() {
        let (raw, meaning) = read(tile)?;
        // At once, so that never more is in memory than what the joined picture needs.
        let size = raw.size.min(room);
        tiles.push((raw.resized(size, meaning), meaning));
    }
    let size = tiles
        .iter()
        .fold(UVec2::ONE, |size, (raw, _)| size.max(raw.size));
    let has_color = tiles.iter().any(|(raw, _)| raw.channels >= 3);
    let has_alpha = tiles.iter().any(|(raw, _)| raw.channels % 2 == 0);
    let channels = if has_color { 3 } else { 1 } + usize::from(has_alpha);
    let is_srgb = tiles[0].0.is_srgb;
    let unused = tiles[0].0.unused.clone();

    let all_are = |kind: fn(&Numbers) -> bool| tiles.iter().all(|(raw, _)| kind(&raw.numbers));
    let mut numbers = if all_are(|numbers| matches!(numbers, Numbers::Bytes(_))) {
        Numbers::Bytes(Vec::new())
    } else if all_are(|numbers| matches!(numbers, Numbers::Shorts(_))) {
        Numbers::Shorts(Vec::new())
    } else {
        Numbers::Floats(Vec::new())
    };
    let whole = count * size;
    let length = whole.x as usize * whole.y as usize * channels;
    match &mut numbers {
        Numbers::Bytes(all) => all.resize(length, 0),
        Numbers::Shorts(all) => all.resize(length, 0),
        Numbers::Floats(all) => all.resize(length, 0.0),
    }
    for ((raw, meaning), place) in tiles.into_iter().zip(places) {
        let from = raw.channels;
        let raw = raw.resized(size, meaning);
        // Rows are counted from the top, tiles from the bottom.
        let corner = uvec2(place.x - first.x, last.y - place.y) * size;
        let copy = Copy {
            from,
            to: channels,
            size,
            corner,
            width: whole.x as usize,
        };
        match (&mut numbers, raw.numbers) {
            (Numbers::Bytes(all), Numbers::Bytes(tile)) => copy.run(all, &tile, 255),
            (Numbers::Shorts(all), Numbers::Shorts(tile)) => copy.run(all, &tile, u16::MAX),
            (Numbers::Floats(all), tile) => copy.run(all, &tile.floats(), 1.0),
            _ => unreachable!("all of them are of this kind"),
        }
    }
    let raw = Raw {
        size: whole,
        channels,
        numbers,
        is_srgb,
        unused,
    };
    Ok(Joined { raw, first, count })
}

/// How a tile goes into the joined picture.
struct Copy {
    /// Channels of the tile.
    from: usize,
    /// Channels of the joined picture.
    to: usize,
    size: UVec2,
    corner: UVec2,
    /// Pixels in a row of the joined picture.
    width: usize,
}

impl Copy {
    fn run<T: std::marker::Copy>(&self, all: &mut [T], tile: &[T], one: T) {
        let rows = tile.chunks_exact(self.size.x as usize * self.from);
        for (row, tile) in rows.enumerate() {
            let start = (self.corner.y as usize + row) * self.width + self.corner.x as usize;
            let row = &mut all[start * self.to..][..self.size.x as usize * self.to];
            for (to, from) in row
                .chunks_exact_mut(self.to)
                .zip(tile.chunks_exact(self.from))
            {
                // Gray is the same in every color, and without alpha a pixel is solid.
                let (color, alpha) = match *from {
                    [gray] => ([gray; 3], one),
                    [gray, alpha] => ([gray; 3], alpha),
                    [r, g, b] => ([r, g, b], one),
                    [r, g, b, alpha] => ([r, g, b], alpha),
                    _ => unreachable!("pixels have one to four numbers"),
                };
                match to {
                    [gray] => *gray = color[0],
                    [gray, solid] => (*gray, *solid) = (color[0], alpha),
                    [r, g, b] => [*r, *g, *b] = color,
                    [r, g, b, solid] => ([*r, *g, *b], *solid) = (color, alpha),
                    _ => unreachable!("pixels have one to four numbers"),
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn gray(size: UVec2, value: u8) -> Raw {
        Raw {
            size,
            channels: 1,
            numbers: Numbers::Bytes(vec![value; size.element_product() as usize]),
            is_srgb: None,
            unused: Vec::new(),
        }
    }

    #[test]
    fn numbers_say_where_a_tile_is() {
        assert_eq!(place("1001"), Some(uvec2(0, 0)));
        assert_eq!(place("1010"), Some(uvec2(9, 0)));
        assert_eq!(place("1011"), Some(uvec2(0, 1)));
        assert_eq!(place("1999"), Some(uvec2(8, 99)));
        assert_eq!(place("1000"), None);
        assert_eq!(place("cat"), None);
    }

    #[test]
    fn tiles_lie_side_by_side_and_above_each_other() {
        // 1012, 1013 and 1022, of which one is smaller.
        let places = [uvec2(1, 1), uvec2(2, 1), uvec2(1, 2)];
        let tiles = [
            gray(uvec2(2, 2), 10),
            gray(uvec2(1, 1), 20),
            gray(uvec2(2, 2), 30),
        ];
        let read = |tile: usize| Ok((tiles[tile].clone(), Meaning::Plain));
        let joined = join(&places, 8192, read).unwrap();
        assert_eq!((joined.first, joined.count), (uvec2(1, 1), uvec2(2, 2)));
        assert_eq!(joined.raw.size, uvec2(4, 4));
        let expected = [
            [30, 30, 0, 0],
            [30, 30, 0, 0],
            [10, 10, 20, 20],
            [10, 10, 20, 20],
        ];
        assert_eq!(
            joined.raw.numbers,
            Numbers::Bytes(expected.as_flattened().to_vec())
        );
    }

    #[test]
    fn tiles_of_different_kinds_fit_together() {
        for channels in [3, 4] {
            let color = Raw {
                size: UVec2::ONE,
                channels,
                numbers: Numbers::Floats(vec![2.0, 3.0, 4.0, 0.5][..channels].to_vec()),
                is_srgb: None,
                unused: Vec::new(),
            };
            let tiles = [color, gray(UVec2::ONE, 51)];
            let read = |tile: usize| Ok((tiles[tile].clone(), Meaning::Plain));
            let joined = join(&[uvec2(0, 0), uvec2(1, 0)], 8192, read).unwrap();
            let expected = [[2.0, 3.0, 4.0, 0.5], [0.2, 0.2, 0.2, 1.0]];
            let expected = expected.map(|pixel| pixel[..channels].to_vec()).concat();
            assert_eq!(joined.raw.channels, channels);
            assert_eq!(joined.raw.numbers, Numbers::Floats(expected));
        }
    }

    #[test]
    fn many_tiles_get_smaller() {
        let places: Vec<UVec2> = (0..4).map(|x| uvec2(x, 0)).collect();
        let joined = join(&places, 8, |_| Ok((gray(uvec2(4, 4), 9), Meaning::Plain))).unwrap();
        assert_eq!(joined.raw.size, uvec2(8, 4));
        assert_eq!(joined.raw.numbers, Numbers::Bytes(vec![9; 32]));
        assert!(join(&[], 8, |_| unreachable!("there are none")).is_err());
    }
}
