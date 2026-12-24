use std::io::Cursor;

use exr::prelude::{WritableImage, f16};
use glam::uvec2;
use image::codecs::jpeg::JpegEncoder;
use image::codecs::png::PngEncoder;
use image::{ExtendedColorType, ImageEncoder, ImageFormat};

use super::*;

/// Red and blue above green and white.
const COLORS: [u8; 12] = [255, 0, 0, 0, 0, 255, 0, 128, 0, 255, 255, 255];

fn written(format: ImageFormat, pixels: &[u8], color: ExtendedColorType) -> Vec<u8> {
    let mut file = Cursor::new(Vec::new());
    image::write_buffer_with_format(&mut file, pixels, 2, 2, color, format).unwrap();
    file.into_inner()
}

#[test]
fn files_of_all_kinds_are_read() {
    for (format, path) in [
        (ImageFormat::Png, "/a/picture"),
        (ImageFormat::Bmp, "/a/picture.png"),
        (ImageFormat::Tiff, "/a/picture.tif"),
        // This kind has no sign at the beginning, so its name has to help.
        (ImageFormat::Tga, "/a/package.usdz[pictures/red.TGA]"),
    ] {
        let file = written(format, &COLORS, ExtendedColorType::Rgb8);
        let expected = Raw {
            size: uvec2(2, 2),
            channels: 3,
            numbers: Numbers::Bytes(COLORS.to_vec()),
            is_srgb: None,
        };
        assert_eq!(read(&file, path), Ok(expected), "{format:?}");
    }
}

#[test]
fn photos_are_nearly_what_they_were() {
    let gray = [90; 4];
    let file = written(ImageFormat::Jpeg, &gray, ExtendedColorType::L8);
    let raw = read(&file, "photo.jpg").unwrap();
    assert_eq!((raw.size, raw.channels), (uvec2(2, 2), 1));
    let Numbers::Bytes(numbers) = raw.numbers else {
        panic!("{:?}", raw.numbers);
    };
    assert!(numbers.iter().all(|n| n.abs_diff(90) <= 1), "{numbers:?}");
}

#[test]
fn sixteen_bits_stay_sixteen() {
    let shorts: [u16; 4] = [0, 1, 40_000, u16::MAX];
    let bytes = bytemuck::cast_slice(&shorts);
    let file = written(ImageFormat::Png, bytes, ExtendedColorType::L16);
    let raw = read(&file, "heights.png").unwrap();
    assert_eq!(
        (raw.channels, raw.numbers),
        (1, Numbers::Shorts(shorts.to_vec()))
    );
}

#[test]
fn light_can_be_brighter_than_one() {
    let light: [f32; 12] = [
        1.0, 2.0, 4.0, 0.5, 0.5, 0.5, 100.0, 50.0, 25.0, 0.0, 0.0, 0.0,
    ];
    let bytes = bytemuck::cast_slice(&light);
    let file = written(ImageFormat::Hdr, bytes, ExtendedColorType::Rgb32F);
    let raw = read(&file, "sky.hdr").unwrap();
    assert_eq!(
        (raw.channels, raw.numbers),
        (3, Numbers::Floats(light.to_vec()))
    );
}

#[test]
fn an_exr_file_has_channels_with_names() {
    let channels = exr::prelude::SpecificChannels::build()
        .with_channel::<f16>("beauty.B")
        .with_channel::<f16>("beauty.G")
        .with_channel::<f16>("beauty.R")
        .with_pixel_fn(|place| {
            let x = place.x() as f32;
            (
                f16::from_f32(x + 30.0),
                f16::from_f32(x + 20.0),
                f16::from_f32(x + 10.0),
            )
        });
    let picture = exr::prelude::Image::from_channels((2, 1), channels);
    let mut file = Cursor::new(Vec::new());
    picture.write().to_buffered(&mut file).unwrap();
    let raw = read(&file.into_inner(), "any").unwrap();
    assert_eq!(
        (raw.size, raw.channels, raw.is_srgb),
        (uvec2(2, 1), 3, None)
    );
    let expected = vec![10.0, 20.0, 30.0, 11.0, 21.0, 31.0];
    assert_eq!(raw.numbers, Numbers::Floats(expected));
}

#[test]
fn channels_are_chosen_by_name() {
    let chosen = |names: &[&str]| {
        let names: Vec<String> = names.iter().map(|&name| name.to_owned()).collect();
        let chosen = choose_channels(&names).into_iter();
        chosen.map(|place| names[place].clone()).collect::<Vec<_>>()
    };
    assert_eq!(chosen(&["A", "B", "G", "R", "Z"]), ["R", "G", "B", "A"]);
    assert_eq!(chosen(&["b", "g", "r"]), ["r", "g", "b"]);
    assert_eq!(chosen(&["N.X", "N.Y", "N.Z"]), ["N.X", "N.Y", "N.Z"]);
    assert_eq!(chosen(&["Y"]), ["Y"]);
    assert_eq!(chosen(&["A", "height"]), ["height", "A"]);
    // The picture itself goes before its layers.
    let layers = ["B", "G", "R", "shine.B", "shine.G", "shine.R"];
    assert_eq!(chosen(&layers), ["R", "G", "B"]);
}

/// Adds a part to a PNG file, behind the one that every file begins with.
fn with_part(file: &[u8], name: &[u8; 4], content: &[u8]) -> Vec<u8> {
    let mut part = name.to_vec();
    part.extend(content);
    let check = part.iter().fold(u32::MAX, |check, &byte| {
        (0..8).fold(check ^ u32::from(byte), |check, _| {
            (check >> 1) ^ (0xedb8_8320 * (check & 1))
        })
    });
    let (head, rest) = file.split_at(33);
    let length = content.len() as u32;
    [
        head,
        &length.to_be_bytes(),
        &part,
        &(!check).to_be_bytes(),
        rest,
    ]
    .concat()
}

#[test]
fn files_can_say_that_they_are_for_screens() {
    let png = written(ImageFormat::Png, &COLORS, ExtendedColorType::Rgb8);
    let says = |file: &[u8]| read(file, "").unwrap().is_srgb;
    let gamma = |gamma: u32| with_part(&png, b"gAMA", &gamma.to_be_bytes());
    assert_eq!(says(&png), None);
    assert_eq!(says(&with_part(&png, b"sRGB", &[0])), Some(true));
    assert_eq!(says(&gamma(45_455)), Some(true));
    assert_eq!(says(&gamma(100_000)), Some(false));
    assert_eq!(says(&gamma(20_000)), None);
}

/// A color profile that only has a name.
fn profile(name: &[u8]) -> Vec<u8> {
    let mut profile = vec![0; 128];
    for number in [1, u32::from_be_bytes(*b"desc"), 144, name.len() as u32] {
        profile.extend(number.to_be_bytes());
    }
    profile.extend(name);
    profile
}

#[test]
fn color_profiles_have_names() {
    let says = |name: &[u8]| {
        let mut file = Vec::new();
        let mut encoder = PngEncoder::new(&mut file);
        encoder.set_icc_profile(profile(name)).unwrap();
        let color = ExtendedColorType::Rgb8;
        encoder.write_image(&COLORS, 2, 2, color).unwrap();
        read(&file, "").unwrap().is_srgb
    };
    assert_eq!(says(b"sRGB IEC61966-2.1"), Some(true));
    assert_eq!(says(b"\0s\0R\0G\0B\0 \0b\0u\0i\0l\0t"), Some(true));
    assert_eq!(says(b"Display P3"), None);
    // Broken ones say nothing.
    for length in [0, 100, 130, 140] {
        assert!(!profile_is_srgb(&profile(b"sRGB")[..length]));
    }
}

#[test]
fn cameras_leave_notes() {
    // One list with an entry that leads to another, which has the color space.
    let notes = |space: u16| -> Vec<u8> {
        let mut notes = b"MM\0\x2a\0\0\0\x08".to_vec();
        notes.extend([0, 1]);
        notes.extend([0x87, 0x69, 0, 4, 0, 0, 0, 1, 0, 0, 0, 26]);
        notes.extend([0; 4]);
        notes.extend([0, 1]);
        notes.extend([0xa0, 0x01, 0, 3, 0, 0, 0, 1]);
        notes.extend(space.to_be_bytes());
        notes.extend([0; 6]);
        notes
    };
    let says = |space: u16| {
        let mut file = Vec::new();
        let mut encoder = JpegEncoder::new(&mut file);
        encoder.set_exif_metadata(notes(space)).unwrap();
        let color = ExtendedColorType::Rgb8;
        encoder.write_image(&COLORS, 2, 2, color).unwrap();
        read(&file, "").unwrap().is_srgb
    };
    assert_eq!(says(1), Some(true));
    // This stands for every other space.
    assert_eq!(says(u16::MAX), None);
    for length in 0..notes(1).len() - 6 {
        assert!(!camera_says_srgb(&notes(1)[..length]));
    }
}

#[test]
fn what_is_no_picture_says_why() {
    let text = read(b"This is a letter to a friend.", "/a/letter.txt");
    assert!(text.unwrap_err().contains("format"));
    let png = written(ImageFormat::Png, &COLORS, ExtendedColorType::Rgb8);
    assert!(read(&png[..40], "/a/half.png").is_err());
    assert!(read(&[0x76, 0x2f, 0x31, 0x01, 2, 0], "/a/half.exr").is_err());
}
