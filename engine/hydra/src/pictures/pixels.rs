//! Turns the numbers of a picture into pixels for the graphics card.

use std::ops::Range;

use exr::prelude::f16;
use glam::UVec2;
use n3_render::wgpu::TextureFormat;

use super::file::{Numbers, Raw};
use crate::color;

/// A picture as the graphics card gets it.
#[derive(Debug, Clone, PartialEq)]
pub struct Pixels {
    pub size: UVec2,
    /// Colors are linear Rec. 709, except that the card itself decodes sRGB with 8 bits.
    pub format: TextureFormat,
    /// Row by row from the top.
    pub bytes: Vec<u8>,
}

/// What the numbers in a picture mean.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Meaning<'a> {
    /// Nothing but numbers, or light that is ready to use.
    Plain,
    Srgb,
    /// Another color space, by its name in OpenUSD.
    Space(&'a str),
}

impl Raw {
    /// Takes the last channel away when it says everywhere that the picture is solid. Many
    /// files carry such a channel, and materials without see-through parts are drawn faster.
    pub fn without_idle_alpha(self) -> Self {
        fn is_solid<T: PartialEq>(numbers: &[T], channels: usize, one: T) -> bool {
            let mut alphas = numbers.iter().skip(channels - 1).step_by(channels);
            alphas.all(|alpha| *alpha == one)
        }
        fn less<T: Copy>(numbers: Vec<T>, channels: usize) -> Vec<T> {
            let pixels = numbers.chunks_exact(channels);
            pixels
                .flat_map(|pixel| &pixel[..channels - 1])
                .copied()
                .collect()
        }
        let channels = self.channels;
        if !matches!(channels, 2 | 4) {
            return self;
        }
        let numbers = match self.numbers {
            Numbers::Bytes(all) if is_solid(&all, channels, 255) => {
                Numbers::Bytes(less(all, channels))
            }
            Numbers::Shorts(all) if is_solid(&all, channels, u16::MAX) => {
                Numbers::Shorts(less(all, channels))
            }
            Numbers::Floats(all) if is_solid(&all, channels, 1.0) => {
                Numbers::Floats(less(all, channels))
            }
            numbers => return Self { numbers, ..self },
        };
        Self {
            numbers,
            channels: channels - 1,
            ..self
        }
    }

    /// Repeats the numbers of a gray picture, so that each pixel has a color.
    pub fn in_color(self) -> Self {
        fn repeat<T: Copy>(numbers: Vec<T>, channels: usize) -> Vec<T> {
            let pixels = numbers.chunks_exact(channels);
            pixels
                .flat_map(|pixel| [pixel[0]; 2].into_iter().chain(pixel.iter().copied()))
                .collect()
        }
        let channels = self.channels;
        if channels >= 3 {
            return self;
        }
        let numbers = match self.numbers {
            Numbers::Bytes(all) => Numbers::Bytes(repeat(all, channels)),
            Numbers::Shorts(all) => Numbers::Shorts(repeat(all, channels)),
            Numbers::Floats(all) => Numbers::Floats(repeat(all, channels)),
        };
        Self {
            numbers,
            channels: channels + 2,
            ..self
        }
    }

    /// The pixels for the graphics card, and what about them is not as the file has it.
    pub fn pixels(self, meaning: Meaning) -> (Pixels, Vec<String>) {
        let (size, channels) = (self.size, self.channels);
        let has_color = channels >= 3;
        let mut missing = Vec::new();
        let (format, bytes) = match (self.numbers, meaning) {
            (Numbers::Bytes(bytes), Meaning::Plain) if channels == 1 => {
                (TextureFormat::R8Unorm, bytes)
            }
            (Numbers::Bytes(bytes), Meaning::Plain) if channels == 2 => {
                (TextureFormat::Rg8Unorm, bytes)
            }
            (Numbers::Bytes(bytes), Meaning::Plain) => {
                (TextureFormat::Rgba8Unorm, four_each(bytes, channels, 255))
            }
            // There is no such format with fewer channels.
            (Numbers::Bytes(bytes), Meaning::Srgb) if has_color => (
                TextureFormat::Rgba8UnormSrgb,
                four_each(bytes, channels, 255),
            ),
            (numbers, meaning) => {
                let mut floats = numbers.floats();
                missing.extend(make_linear(&mut floats, channels, meaning).err());
                if drop_infinite(&mut floats) {
                    let what = "Some of its numbers are infinite or undefined. They count as 0.";
                    missing.push(what.to_owned());
                }
                as_floats(floats, channels)
            }
        };
        let pixels = Pixels {
            size,
            format,
            bytes,
        };
        (pixels, missing)
    }

    /// The same picture with another number of pixels, each the average of what it covers.
    pub fn resized(self, size: UVec2, meaning: Meaning) -> Self {
        if size == self.size {
            return self;
        }
        let (channels, before) = (self.channels, self.size);
        // Light adds up, numbers for screens do not. Those of other color spaces are taken as they
        // are: most of these are linear, and for the rest it is close.
        let is_srgb = meaning == Meaning::Srgb;
        let is_color = |place: usize| is_srgb && !is_alpha(place % channels, channels);
        let each = |numbers: &mut [f32], change: fn(f32) -> f32| {
            let colors = numbers.iter_mut().enumerate();
            colors
                .filter(|(place, _)| is_color(*place))
                .for_each(|(_, number)| *number = change(*number));
        };
        let is_kind = |numbers: Vec<f32>| match &self.numbers {
            Numbers::Bytes(_) => {
                Numbers::Bytes(numbers.iter().map(|n| (n * 255.0).round() as u8).collect())
            }
            Numbers::Shorts(_) => Numbers::Shorts(
                numbers
                    .iter()
                    .map(|n| (n * 65535.0).round() as u16)
                    .collect(),
            ),
            Numbers::Floats(_) => Numbers::Floats(numbers),
        };
        // First along each row, and then across them. Only one of the old rows is there as
        // fractions, because all of them take four times as much memory as a file with 8 bits.
        let width = before.x as usize * channels;
        let along = averages(before.x, size.x);
        let narrowed = |row: usize| {
            let mut light = self.numbers.part(row * width..(row + 1) * width);
            each(&mut light, from_srgb);
            average(&light, channels, &along)
        };
        let mut floats = vec![0.0; size.element_product() as usize * channels];
        let rows = floats.chunks_exact_mut(size.x as usize * channels);
        let mut last = (usize::MAX, Vec::new());
        for (sums, (first, shares)) in rows.zip(averages(before.y, size.y)) {
            for (row, share) in (first..).zip(shares) {
                // Two new rows can share an old one.
                if last.0 != row {
                    last = (row, narrowed(row));
                }
                for (sum, number) in sums.iter_mut().zip(&last.1) {
                    *sum += number * share;
                }
            }
        }
        each(&mut floats, to_srgb);
        Self {
            size,
            numbers: is_kind(floats),
            ..self
        }
    }
}

/// For each new pixel, which of the old ones it covers and how much each of them counts.
fn averages(before: u32, after: u32) -> Vec<(usize, Vec<f32>)> {
    let step = f64::from(before) / f64::from(after);
    let covered = |pixel: u32| {
        let (from, to) = (f64::from(pixel) * step, f64::from(pixel + 1) * step);
        let first = from.floor() as u32;
        let last = (to.ceil() as u32).clamp(first + 1, before);
        let shares = (first..last).map(|old| {
            let share = to.min(f64::from(old + 1)) - from.max(f64::from(old));
            (share / step) as f32
        });
        (first as usize, shares.collect())
    };
    (0..after).map(covered).collect()
}

/// Averages pixels with this many channels.
fn average(pixels: &[f32], channels: usize, shares: &[(usize, Vec<f32>)]) -> Vec<f32> {
    let mut all = vec![0.0; shares.len() * channels];
    for (sums, (first, shares)) in all.chunks_exact_mut(channels).zip(shares) {
        let covered = pixels[first * channels..].chunks_exact(channels);
        for (pixel, share) in covered.zip(shares) {
            for (sum, number) in sums.iter_mut().zip(pixel) {
                *sum += number * share;
            }
        }
    }
    all
}

impl Numbers {
    pub fn floats(self) -> Vec<f32> {
        match self {
            Self::Floats(all) => all,
            Self::Bytes(ref all) => self.part(0..all.len()),
            Self::Shorts(ref all) => self.part(0..all.len()),
        }
    }

    /// Some of them as fractions.
    fn part(&self, places: Range<usize>) -> Vec<f32> {
        match self {
            Self::Bytes(all) => all[places].iter().map(|&n| f32::from(n) / 255.0).collect(),
            Self::Shorts(all) => all[places]
                .iter()
                .map(|&n| f32::from(n) / 65535.0)
                .collect(),
            Self::Floats(all) => all[places].to_vec(),
        }
    }
}

fn is_alpha(channel: usize, channels: usize) -> bool {
    matches!((channel, channels), (1, 2) | (3, 4))
}

/// Adds what is missing to colors. There are no formats with three channels.
fn four_each<T: Copy>(numbers: Vec<T>, channels: usize, one: T) -> Vec<T> {
    if channels == 4 {
        return numbers;
    }
    let colors = numbers.as_chunks::<3>().0;
    colors
        .iter()
        .flat_map(|&[r, g, b]| [r, g, b, one])
        .collect()
}

fn make_linear(numbers: &mut [f32], channels: usize, meaning: Meaning) -> Result<(), String> {
    let space = match meaning {
        Meaning::Plain => return Ok(()),
        Meaning::Srgb => {
            for (place, number) in numbers.iter_mut().enumerate() {
                if !is_alpha(place % channels, channels) {
                    *number = from_srgb(*number);
                }
            }
            return Ok(());
        }
        Meaning::Space(space) => space,
    };
    // Color spaces are about colors, so gray becomes one for a moment.
    let has_color = channels >= 3;
    let mut colors: Vec<[f32; 3]> = numbers
        .chunks_exact(channels)
        .map(|pixel| {
            if has_color {
                [pixel[0], pixel[1], pixel[2]]
            } else {
                [pixel[0]; 3]
            }
        })
        .collect();
    color::make_linear(colors.as_flattened_mut(), space)?;
    for (pixel, color) in numbers.chunks_exact_mut(channels).zip(colors) {
        let count = if has_color { 3 } else { 1 };
        pixel[..count].copy_from_slice(&color[..count]);
    }
    Ok(())
}

/// One broken pixel would spread over everything that its light reaches. Says whether there
/// was one.
fn drop_infinite(numbers: &mut [f32]) -> bool {
    let mut was_there = false;
    for number in numbers.iter_mut().filter(|number| !number.is_finite()) {
        (*number, was_there) = (0.0, true);
    }
    was_there
}

/// Half precision has more than enough digits for light, and room for all but the strongest.
fn as_floats(mut numbers: Vec<f32>, channels: usize) -> (TextureFormat, Vec<u8>) {
    if channels == 3 {
        numbers = four_each(numbers, 3, 1.0);
    }
    let largest = f16::MAX.to_f32();
    if numbers.iter().any(|number| number.abs() > largest) {
        let format = match channels {
            1 => TextureFormat::R32Float,
            2 => TextureFormat::Rg32Float,
            _ => TextureFormat::Rgba32Float,
        };
        return (format, bytemuck::cast_slice(&numbers).to_vec());
    }
    let format = match channels {
        1 => TextureFormat::R16Float,
        2 => TextureFormat::Rg16Float,
        _ => TextureFormat::Rgba16Float,
    };
    let halves = numbers.into_iter().map(f16::from_f32);
    (format, halves.flat_map(f16::to_ne_bytes).collect())
}

pub fn from_srgb(number: f32) -> f32 {
    if number <= 0.04045 {
        number / 12.92
    } else {
        ((number + 0.055) / 1.055).powf(2.4)
    }
}

fn to_srgb(number: f32) -> f32 {
    if number <= 0.003_130_8 {
        number * 12.92
    } else {
        1.055 * number.powf(1.0 / 2.4) - 0.055
    }
}

#[cfg(test)]
mod tests;
