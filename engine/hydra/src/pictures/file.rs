//! Reads the files of pictures.

use std::io::Cursor;
use std::panic::catch_unwind;

use exr::meta::MetaData;
use exr::prelude::{FlatSamples, ReadChannels, ReadLayers, f16};
use glam::UVec2;
use image::{ColorType, ImageDecoder, ImageFormat, ImageReader, Limits};

/// A picture as its file has it.
#[derive(Debug, Clone, PartialEq)]
pub struct Raw {
    pub size: UVec2,
    /// How many numbers a pixel has: one is gray, two are gray and alpha, three are a color,
    /// four are a color and alpha.
    pub channels: usize,
    /// Row by row from the top.
    pub numbers: Numbers,
    /// Whether the file itself says that its numbers are made for screens, as sRGB.
    pub is_srgb: Option<bool>,
    /// The names of channels that somebody may miss, because the file does not say clearly
    /// which ones make up the picture.
    pub unused: Vec<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Numbers {
    /// Where 255 is one.
    Bytes(Vec<u8>),
    /// Where 65,535 is one.
    Shorts(Vec<u16>),
    Floats(Vec<f32>),
}

/// A file that asks for more memory than this is damaged, or nothing for this computer. The
/// largest picture that a graphics card takes from here needs an eighth of it.
const MOST_MEMORY: u64 = 8 << 30;

fn check_memory(width: u64, height: u64, needed: Option<u64>) -> Result<(), String> {
    match needed {
        Some(needed) if needed <= MOST_MEMORY => Ok(()),
        _ => Err(format!("it says that it has {width} x {height} pixels")),
    }
}

/// Reads a picture, whatever kind of file it is in. `path` only helps for the kinds that do
/// not start with a sign of their own. The error completes the sentence "it cannot be read".
pub fn read(bytes: &[u8], path: &str) -> Result<Raw, String> {
    let read = || {
        if bytes.starts_with(&[0x76, 0x2f, 0x31, 0x01]) {
            read_exr(bytes)
        } else {
            read_any(bytes, path)
        }
    };
    // Some damaged files make the libraries panic. They must not end the whole program.
    catch_unwind(read).unwrap_or_else(|_| Err("it is damaged".to_owned()))
}

/// All kinds but EXR.
fn read_any(bytes: &[u8], path: &str) -> Result<Raw, String> {
    let mut reader = ImageReader::new(Cursor::new(bytes))
        .with_guessed_format()
        .map_err(|error| error.to_string())?;
    if reader.format().is_none() {
        // The names of pictures in packages end with a bracket.
        let ending = path.trim_end_matches(']').rsplit('.').next();
        if let Some(format) = ending.and_then(ImageFormat::from_extension) {
            reader.set_format(format);
        }
    }
    // The scene's author chose the picture, and one as large as the card can show may need
    // more than what this library allows by default.
    let mut limits = Limits::default();
    limits.max_alloc = Some(MOST_MEMORY);
    reader.limits(limits);
    let decoder = reader.into_decoder().map_err(|error| error.to_string())?;
    decode(decoder, png_is_srgb(bytes))
}

/// Whether the parts of a PNG file that are about brightness say sRGB. OpenUSD's own renderer
/// takes the same two curves for sRGB and for light, and is as generous about them. The
/// library that reads the pixels does not hand these parts on.
fn png_is_srgb(file: &[u8]) -> Option<bool> {
    let mut rest = file.strip_prefix(b"\x89PNG\r\n\x1a\n")?;
    let mut answer = None;
    // Each part has the length of its content, a name, the content, and a check sum. What is
    // about colors comes before the pixels.
    while let Some((length, after)) = rest.split_first_chunk() {
        let (name, after) = after.split_first_chunk::<4>()?;
        let length = u32::from_be_bytes(*length) as usize;
        let content = after.get(..length)?;
        match name {
            b"sRGB" => return Some(true),
            b"gAMA" => {
                let gamma = u32::from_be_bytes(content.try_into().ok()?);
                let is = |other: f32| (gamma as f32 / 100_000.0 - other).abs() < 0.1;
                answer = is(1.0 / 2.2).then_some(true).or(is(1.0).then_some(false));
            }
            b"IDAT" => break,
            _ => {}
        }
        rest = after.get(length + 4..)?;
    }
    answer
}

fn decode(mut decoder: impl ImageDecoder, is_srgb: Option<bool>) -> Result<Raw, String> {
    let is_srgb = is_srgb.or_else(|| {
        let profile = decoder.icc_profile().ok().flatten();
        let camera = decoder.exif_metadata().ok().flatten();
        let says_srgb = profile.is_some_and(|profile| profile_is_srgb(&profile))
            || camera.is_some_and(|notes| camera_says_srgb(&notes));
        says_srgb.then_some(true)
    });
    let (width, height) = decoder.dimensions();
    let color = decoder.color_type();
    let needed = decoder.total_bytes();
    check_memory(width.into(), height.into(), Some(needed))?;
    let mut bytes = vec![0; needed as usize];
    decoder
        .read_image(&mut bytes)
        .map_err(|error| error.to_string())?;
    let numbers = match color {
        ColorType::L8 | ColorType::La8 | ColorType::Rgb8 | ColorType::Rgba8 => {
            Numbers::Bytes(bytes)
        }
        ColorType::L16 | ColorType::La16 | ColorType::Rgb16 | ColorType::Rgba16 => {
            let pairs = bytes.as_chunks().0;
            Numbers::Shorts(pairs.iter().map(|&pair| u16::from_ne_bytes(pair)).collect())
        }
        ColorType::Rgb32F | ColorType::Rgba32F => {
            let fours = bytes.as_chunks().0;
            Numbers::Floats(fours.iter().map(|&four| f32::from_ne_bytes(four)).collect())
        }
        other => return Err(format!("its pixels are of an unknown kind, {other:?}")),
    };
    Ok(Raw {
        size: UVec2::new(width, height),
        channels: color.channel_count().into(),
        numbers,
        is_srgb,
        unused: Vec::new(),
    })
}

/// Whether a color profile calls itself sRGB.
fn profile_is_srgb(profile: &[u8]) -> bool {
    let number = |at: usize| -> Option<usize> {
        let bytes = profile.get(at..at + 4)?;
        Some(u32::from_be_bytes(bytes.try_into().ok()?) as usize)
    };
    // Behind the header there is a list: how many parts there are, then for each one a
    // sign, where it is, and its length.
    let count = number(128).unwrap_or(0).min(200);
    let description = (0..count).map(|part| 132 + 12 * part).find_map(|at| {
        let is_description = profile.get(at..at + 4)? == b"desc";
        let (start, length) = (number(at + 4)?, number(at + 8)?);
        is_description.then(|| profile.get(start..start.checked_add(length)?))?
    });
    let has = |word: &[u8]| {
        description.is_some_and(|text| text.windows(word.len()).any(|part| part == word))
    };
    // Newer profiles use two bytes for each letter.
    has(b"sRGB") || has(b"s\0R\0G\0B")
}

/// Whether the notes that a camera leaves in a file say sRGB.
fn camera_says_srgb(notes: &[u8]) -> bool {
    let little = notes.starts_with(b"II");
    let short = |at: usize| -> Option<u32> {
        let pair = notes.get(at..at.checked_add(2)?)?.try_into().ok()?;
        Some(
            if little {
                u16::from_le_bytes(pair)
            } else {
                u16::from_be_bytes(pair)
            }
            .into(),
        )
    };
    let long = |at: usize| -> Option<u32> {
        let four = notes.get(at..at.checked_add(4)?)?.try_into().ok()?;
        Some(if little {
            u32::from_le_bytes(four)
        } else {
            u32::from_be_bytes(four)
        })
    };
    // A list has its length, and then twelve bytes for each entry, with what it is first
    // and what it says last.
    let find = |list: usize, what: u32| {
        let entries = (0..short(list)? as usize).map(|entry| list + 2 + 12 * entry);
        let mut entries = entries.take_while(|&at| at < notes.len());
        entries.find(|&at| short(at) == Some(what)).map(|at| at + 8)
    };
    let says = || {
        const MORE_NOTES: u32 = 0x8769;
        const COLOR_SPACE: u32 = 0xa001;
        let more = long(find(long(4)? as usize, MORE_NOTES)?)?;
        short(find(more as usize, COLOR_SPACE)?)
    };
    says() == Some(1)
}

fn read_exr(bytes: &[u8]) -> Result<Raw, String> {
    let explain = |error: exr::error::Error| error.to_string();
    let about = MetaData::read_from_buffered(Cursor::new(bytes), false).map_err(explain)?;
    for layer in &about.headers {
        let [width, height] = [layer.layer_size.x(), layer.layer_size.y()].map(|n| n as u64);
        let pixels = width.checked_mul(height);
        let needed = pixels.and_then(|n| n.checked_mul(layer.channels.bytes_per_pixel as u64));
        check_memory(width, height, needed)?;
    }
    let picture = exr::prelude::read()
        .no_deep_data()
        .largest_resolution_level()
        .all_channels()
        .first_valid_layer()
        .all_attributes()
        .from_buffered(Cursor::new(bytes))
        .map_err(explain)?;
    let layer = picture.layer_data;
    let all = &layer.channel_data.list;
    let names: Vec<String> = all.iter().map(|channel| channel.name.to_string()).collect();
    let (chosen, unused) = choose_channels(&names);
    if chosen.is_empty() {
        return Err("it has no channels".to_owned());
    }
    let chosen: Vec<_> = chosen
        .into_iter()
        .map(|place| Some(&all[place?].sample_data))
        .collect();
    let count = layer.size.area();
    let mut numbers = Vec::with_capacity(count * chosen.len());
    for pixel in 0..count {
        numbers.extend(chosen.iter().map(|samples| match samples {
            None => 0.0,
            Some(FlatSamples::F16(samples)) => f16::to_f32(samples[pixel]),
            Some(FlatSamples::F32(samples)) => samples[pixel],
            Some(FlatSamples::U32(samples)) => samples[pixel] as f32,
        }));
    }
    Ok(Raw {
        size: UVec2::new(layer.size.x() as u32, layer.size.y() as u32),
        channels: chosen.len(),
        numbers: Numbers::Floats(numbers),
        is_srgb: None,
        unused,
    })
}

/// Which channels of an EXR file make up the picture, by their names: a color, one number, or
/// either of them with alpha. A color can be zero because it has no channel. The second part
/// names those that somebody may miss.
fn choose_channels(names: &[String]) -> (Vec<Option<usize>>, Vec<String>) {
    // Channels of a layer have its name in front, such as `beauty.R`. The picture itself has
    // none there, so it goes first.
    let split = |place: usize| names[place].rsplit_once('.').unwrap_or(("", &names[place]));
    let all = 0..names.len();
    let mut layers: Vec<&str> = all.clone().map(|place| split(place).0).collect();
    layers.sort();
    layers.dedup();
    let find = |layer: &str, channel: &str| {
        all.clone().find(|&place| {
            let (its_layer, its_name) = split(place);
            its_layer == layer && its_name.eq_ignore_ascii_case(channel)
        })
    };
    let colors = ["R", "G", "B"];
    for (wanted, least) in [(colors, 3), (["X", "Y", "Z"], 3), (colors, 2)] {
        for layer in &layers {
            let mut found = wanted.map(|channel| find(layer, channel)).to_vec();
            if found.iter().flatten().count() >= least {
                let alpha = find(layer, "A").filter(|_| wanted == colors);
                found.extend(alpha.map(Some));
                return (found, Vec::new());
            }
        }
    }
    let is_alpha = |place: &usize| split(*place).1.eq_ignore_ascii_case("A");
    let brightness = layers.iter().find_map(|layer| find(layer, "Y"));
    let Some(one) = brightness.or_else(|| all.clone().find(|place| !is_alpha(place))) else {
        return (all.map(Some).take(1).collect(), Vec::new());
    };
    let alpha = find(split(one).0, "A");
    let others = all.filter(|place| *place != one && !is_alpha(place));
    (
        [Some(one)].into_iter().chain(alpha.map(Some)).collect(),
        others.map(|place| names[place].clone()).collect(),
    )
}

#[cfg(test)]
mod tests;
