//! Colors in a quarter of their memory.
//!
//! Graphics cards read blocks of 4 x 4 pixels that take 16 bytes, where plain colors take 64. The
//! format BC7 has eight ways to describe a block. This uses only the one that has two colors, and
//! for every pixel one of 16 steps between them. The others are better where several colors meet in
//! a block, but the best of all is hard to find.
//!
//! The format: <https://learn.microsoft.com/windows/win32/direct3d11/bc7-format>

use glam::{UVec2, Vec3A};

const SIDE: usize = 4;
/// The bytes of a block.
const BLOCK: usize = 16;
/// Enough to be faster than what reads the files, without getting in the way of other programs.
pub const THREADS: usize = 4;
/// Whether a picture of this size consists of whole blocks.
pub fn is_whole(size: UVec2) -> bool {
    size % SIDE as u32 == UVec2::ZERO
}

/// All blocks, row by row from the top. `pixels` have four bytes each, and the last one says
/// nothing: everything is solid.
pub fn compressed(size: UVec2, pixels: &[u8], threads: usize) -> Vec<u8> {
    let across = size.x as usize / SIDE;
    let mut blocks = vec![[0; BLOCK]; across * (size.y as usize / SIDE)];
    // So many rows of pixels make a row of blocks.
    let strips = pixels.chunks_exact(size.x as usize * 4 * SIDE);
    let mut rows: Vec<_> = strips.zip(blocks.chunks_exact_mut(across)).collect();
    let share = rows.len().div_ceil(threads.max(1)).max(1);
    std::thread::scope(|scope| {
        for part in rows.chunks_mut(share) {
            scope.spawn(move || {
                for (strip, blocks) in part {
                    for (place, block) in blocks.iter_mut().enumerate() {
                        *block = described(&colors(strip, across, place)).to_le_bytes();
                    }
                }
            });
        }
    });
    blocks.into_flattened()
}

/// The pixels of one block in a strip that is so many blocks long.
fn colors(strip: &[u8], across: usize, place: usize) -> [Vec3A; 16] {
    std::array::from_fn(|pixel| {
        let (x, y) = (place * SIDE + pixel % SIDE, pixel / SIDE);
        let first = 4 * (y * across * SIDE + x);
        Vec3A::from_array([0, 1, 2].map(|channel| f32::from(strip[first + channel])))
    })
}

/// The outermost colors are the ends. Looking for better ones would take twice the time, and bring next
/// to nothing for real pictures.
fn described(colors: &[Vec3A; 16]) -> u128 {
    let ends = Ends::of_line_through(colors).rounded();
    ends.packed(ends.steps(colors))
}

/// The two colors of a block, with numbers up to 255.
#[derive(Debug, Clone, Copy)]
struct Ends([Vec3A; 2]);

impl Ends {
    /// On the line that the colors lie along, more or less, as far as they do.
    fn of_line_through(colors: &[Vec3A; 16]) -> Self {
        let middle = colors.iter().sum::<Vec3A>() / 16.0;
        let mut spread = [Vec3A::ZERO; 3];
        for color in colors {
            let off = *color - middle;
            for (axis, row) in spread.iter_mut().enumerate() {
                *row += off * off[axis];
            }
        }
        // Every time turns it closer to the direction in which they differ most.
        let widest = (0..3).max_by(|&a, &b| spread[a][a].total_cmp(&spread[b][b]));
        let mut along = spread[widest.expect("there are three")];
        for _ in 0..2 {
            along /= along.abs().max_element().max(f32::MIN_POSITIVE);
            along = Vec3A::from_array(spread.map(|row| row.dot(along)));
        }
        let along = along.normalize_or_zero();
        let places = colors.iter().map(|color| (*color - middle).dot(along));
        let (low, high) = places.fold((0.0_f32, 0.0_f32), |(low, high), place| {
            (low.min(place), high.max(place))
        });
        Self([low, high].map(|place| middle + place * along))
    }

    /// Blocks have room for 7 bits of each number. The eighth is the same for all, and has to be
    /// one, or the picture would not be solid.
    fn rounded(self) -> Self {
        let most = Vec3A::splat(127.0);
        Self((self.0).map(|end| ((end - 1.0) / 2.0).round().clamp(Vec3A::ZERO, most) * 2.0 + 1.0))
    }

    /// The closest step for each color. They are not quite even, but close enough for that.
    fn steps(&self, colors: &[Vec3A; 16]) -> [usize; 16] {
        let [one, other] = self.0;
        let way = other - one;
        let scale = 15.0 / way.length_squared().max(1.0);
        colors.map(|color| ((color - one).dot(way) * scale).round().clamp(0.0, 15.0) as usize)
    }

    fn packed(mut self, mut steps: [usize; 16]) -> u128 {
        // The highest bit of the first step has to be zero, and is left out.
        if steps[0] > 7 {
            self.0.swap(0, 1);
            steps = steps.map(|step| 15 - step);
        }
        let mut block = Bits::default();
        // Which of the eight ways this is.
        block.push(1 << 6, 7);
        for channel in 0..3 {
            for end in self.0 {
                block.push(end[channel] as u32 / 2, 7);
            }
        }
        // Everything is solid.
        block.push(u32::MAX >> 18, 14);
        block.push(0b11, 2);
        for (pixel, step) in steps.into_iter().enumerate() {
            block.push(step as u32, if pixel == 0 { 3 } else { 4 });
        }
        block.all
    }
}

#[derive(Default)]
struct Bits {
    all: u128,
    count: u32,
}

impl Bits {
    /// The lowest bit comes first.
    fn push(&mut self, bits: u32, count: u32) {
        self.all |= u128::from(bits) << self.count;
        self.count += count;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// How much of the second color is in each step, in parts of 64.
    const STEPS: [u32; 16] = [0, 4, 9, 13, 17, 21, 26, 30, 34, 38, 43, 47, 51, 55, 60, 64];

    /// The colors of a block and how solid they are, as the format describes it.
    fn read(block: &[u8; BLOCK]) -> [[u8; 4]; 16] {
        let block = u128::from_le_bytes(*block);
        let bits = |first: u32, count: u32| (block >> first) as u32 & ((1 << count) - 1);
        assert_eq!(bits(0, 7), 64, "another way to describe a block");
        let end = |end: u32| {
            [0, 1, 2, 3].map(|channel| bits(7 + 14 * channel + 7 * end, 7) << 1 | bits(63 + end, 1))
        };
        let ends = [end(0), end(1)];
        std::array::from_fn(|pixel| {
            let step = if pixel == 0 {
                bits(65, 3)
            } else {
                bits(64 + 4 * pixel as u32, 4)
            };
            let share = STEPS[step as usize];
            let mix = |channel: usize| {
                ((64 - share) * ends[0][channel] + share * ends[1][channel] + 32) >> 6
            };
            [0, 1, 2, 3].map(|channel| mix(channel) as u8)
        })
    }

    /// Compresses a picture with these colors, and reads it again.
    fn again(size: UVec2, color: impl Fn(UVec2) -> [u8; 3]) -> (Vec<[u8; 3]>, Vec<[u8; 3]>) {
        let places = (0..size.y).flat_map(|y| (0..size.x).map(move |x| UVec2::new(x, y)));
        let before: Vec<[u8; 3]> = places.map(color).collect();
        let pixels: Vec<u8> = before
            .iter()
            .flat_map(|[r, g, b]| [*r, *g, *b, 255])
            .collect();
        let blocks = compressed(size, &pixels, 3);
        assert_eq!(blocks.len(), before.len());
        let mut after = vec![[0; 3]; before.len()];
        for (number, block) in blocks.as_chunks().0.iter().enumerate() {
            let across = size.x as usize / SIDE;
            let corner = number / across * SIDE * size.x as usize + number % across * SIDE;
            for (pixel, [r, g, b, solid]) in read(block).into_iter().enumerate() {
                assert_eq!(solid, 255);
                after[corner + pixel / SIDE * size.x as usize + pixel % SIDE] = [r, g, b];
            }
        }
        (before, after)
    }

    fn off(before: &[[u8; 3]], after: &[[u8; 3]]) -> (f64, u8) {
        let numbers = before.iter().flatten().zip(after.iter().flatten());
        let off = numbers.map(|(a, b)| a.abs_diff(*b));
        let squares = off.clone().map(|off| f64::from(off).powi(2)).sum::<f64>();
        (
            (squares / (3 * before.len()) as f64).sqrt(),
            off.max().unwrap(),
        )
    }

    #[test]
    fn even_colors_stay_as_they_are() {
        for color in [[0, 0, 0], [255, 255, 255], [1, 2, 3], [200, 17, 96]] {
            let (before, after) = again(UVec2::new(8, 4), |_| color);
            let (_, most) = off(&before, &after);
            assert!(most <= 1, "{color:?} becomes {:?}", after[0]);
        }
    }

    /// Two colors in any pattern, and what lies between them, are what the format is made for.
    #[test]
    fn blocks_hold_a_line_of_colors() {
        let ways = [
            [[10, 200, 30], [240, 20, 90]],
            [[255, 0, 0], [0, 0, 255]],
            [[90, 90, 90], [110, 100, 96]],
        ];
        for [one, other] in ways {
            let color = |place: UVec2| {
                let share = ((place.x * 7 + place.y * 3) % 16) as f32 / 15.0;
                [0, 1, 2].map(|c| {
                    (one[c] as f32 + share * (other[c] as f32 - one[c] as f32)).round() as u8
                })
            };
            let (before, after) = again(UVec2::new(16, 12), color);
            let (even, most) = off(&before, &after);
            // Half a step, and what is lost with the last digits.
            let widest = (0..3).map(|c| i32::abs_diff(one[c], other[c])).max();
            let half = f64::from(widest.unwrap()) / 30.0;
            assert!(
                f64::from(most) <= half + 2.0,
                "{one:?} to {other:?}: {most}"
            );
            assert!(even <= 0.5 * half + 1.0, "{one:?} to {other:?}: {even}");
        }
    }

    /// Rolling hills of color. The three waves have nothing to do with each other.
    #[test]
    fn soft_pictures_look_the_same() {
        let color = |place: UVec2| {
            let [x, y] = place.as_vec2().to_array();
            let wave = |a: f32, b: f32, c: f32| (127.0 + 100.0 * (a * x + b * y + c).sin()) as u8;
            [
                wave(0.05, 0.03, 0.0),
                wave(0.02, -0.06, 1.0),
                wave(-0.03, 0.04, 2.0),
            ]
        };
        let (before, after) = again(UVec2::new(256, 128), color);
        let (even, most) = off(&before, &after);
        assert!(even < 2.6 && most <= 12, "{even}, at most {most}");
    }

    /// Nothing is worse for this format than colors by chance, and even then they stay close.
    #[test]
    fn noise_stays_noise() {
        let color = |place: UVec2| {
            let mixed = (place.x * 7919 + place.y * 104_729).wrapping_mul(0x9e37_79b1);
            [mixed >> 24, mixed >> 16 & 255, mixed >> 8 & 255].map(|number| number as u8)
        };
        let (before, after) = again(UVec2::new(64, 64), color);
        let (even, _) = off(&before, &after);
        assert!(even < 60.0, "{even}");
    }

    #[test]
    fn only_whole_blocks_can_be_compressed() {
        assert!(is_whole(UVec2::new(4, 12)));
        assert!(!is_whole(UVec2::new(4, 13)) && !is_whole(UVec2::new(6, 8)));
    }
}
