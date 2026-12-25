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
            unused: Vec::new(),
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

/// An EXR file with one pixel, and a number for each channel.
fn channels(all: &[(&str, f32)]) -> Vec<u8> {
    let channels = all.iter().copied();
    channels_of_all_kinds(
        channels
            .map(|(name, number)| (name, FlatSamples::F32(vec![number])))
            .collect(),
    )
}

fn channels_of_all_kinds(all: Vec<(&str, FlatSamples)>) -> Vec<u8> {
    let channel = |(name, samples)| exr::prelude::AnyChannel::new(name, samples);
    let channels = exr::prelude::AnyChannels::sort(all.into_iter().map(channel).collect());
    let picture = exr::prelude::Image::from_channels((1, 1), channels);
    let mut file = Cursor::new(Vec::new());
    picture.write().to_buffered(&mut file).unwrap();
    file.into_inner()
}

/// A normal map can do without the third number, for example.
#[test]
fn a_color_without_a_channel_is_zero() {
    let raw = read(&channels(&[("R", 0.25), ("G", 0.5)]), "").unwrap();
    assert_eq!((raw.channels, raw.unused), (3, vec![]));
    assert_eq!(raw.numbers, Numbers::Floats(vec![0.25, 0.5, 0.0]));
}

#[test]
fn channels_can_have_numbers_of_all_kinds() {
    let file = channels_of_all_kinds(vec![
        ("R", FlatSamples::U32(vec![3])),
        ("G", FlatSamples::F16(vec![f16::from_f32(0.5)])),
        ("B", FlatSamples::F32(vec![0.1])),
    ]);
    let raw = read(&file, "").unwrap();
    assert_eq!(raw.numbers, Numbers::Floats(vec![3.0, 0.5, 0.1]));
}

#[test]
fn channels_that_are_not_shown_have_names() {
    let raw = read(&channels(&[("speed.u", 0.25), ("speed.v", 0.5)]), "").unwrap();
    assert_eq!((raw.channels, raw.unused), (1, vec!["speed.v".to_owned()]));
    assert_eq!(raw.numbers, Numbers::Floats(vec![0.25]));
}

#[test]
fn channels_are_chosen_by_name() {
    let chosen = |names: &[&str]| {
        let names: Vec<String> = names.iter().map(|&name| name.to_owned()).collect();
        let (chosen, unused) = choose_channels(&names);
        let name = |place: Option<usize>| place.map_or("zero", |place| &names[place]).to_owned();
        let chosen: Vec<String> = chosen.into_iter().map(name).collect();
        (chosen.join(" "), unused.join(" "))
    };
    let check = |names: &[&str], expected: &str, unused: &str| {
        assert_eq!(chosen(names), (expected.to_owned(), unused.to_owned()));
    };
    check(&["A", "B", "G", "R", "Z"], "R G B A", "");
    check(&["b", "g", "r"], "r g b", "");
    check(&["N.X", "N.Y", "N.Z"], "N.X N.Y N.Z", "");
    check(&["Y"], "Y", "");
    check(&["AO", "Y"], "Y", "AO");
    check(&["A"], "A", "");
    check(&["A", "height"], "height A", "");
    check(&["G", "R"], "R G zero", "");
    // The picture itself goes before its layers, and a whole color before a part of one.
    let layers = ["B", "G", "R", "shine.A", "shine.B", "shine.G", "shine.R"];
    check(&layers, "R G B", "");
    check(&layers[1..], "shine.R shine.G shine.B shine.A", "");
    // Channels of different layers have nothing to do with each other.
    check(&["one.R", "two.G"], "one.R", "two.G");
    check(&["speed.u", "speed.v"], "speed.u", "speed.v");
}

/// How PNG files check that their parts are whole.
fn check_sum(part: &[u8]) -> u32 {
    let sum = part.iter().fold(u32::MAX, |sum, &byte| {
        (0..8).fold(sum ^ u32::from(byte), |sum, _| {
            (sum >> 1) ^ (0xedb8_8320 * (sum & 1))
        })
    });
    !sum
}

/// Adds a part to a PNG file, behind the one that every file begins with.
fn with_part(file: &[u8], name: &[u8; 4], content: &[u8]) -> Vec<u8> {
    let mut part = name.to_vec();
    part.extend(content);
    let (head, rest) = file.split_at(33);
    let length = content.len() as u32;
    [
        head,
        &length.to_be_bytes(),
        &part,
        &check_sum(&part).to_be_bytes(),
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

/// The memory for these pictures would be more than there is.
#[test]
fn pictures_cannot_ask_for_all_memory() {
    let says = |file: &[u8]| read(file, "").unwrap_err();
    let mut png = b"\x89PNG\r\n\x1a\n\0\0\0\x0d".to_vec();
    let mut head = b"IHDR".to_vec();
    head.extend([1_u32 << 30; 2].map(u32::to_be_bytes).as_flattened());
    head.extend([8, 2, 0, 0, 0]);
    png.extend(&head);
    png.extend(check_sum(&head).to_be_bytes());
    png.extend(with_part(&[0; 33], b"IDAT", &[]).split_off(33));
    assert_eq!(
        says(&png),
        "it says that it has 1073741824 x 1073741824 pixels"
    );
    let hdr = b"#?RADIANCE\nFORMAT=32-bit_rle_rgbe\n\n-Y 2000000000 +X 2000000000\n";
    assert_eq!(
        says(hdr),
        "it says that it has 2000000000 x 2000000000 pixels"
    );
    // The size of an EXR file is written down as the places of the first and the last pixel.
    let mut exr = channels(&[("R", 0.5)]);
    let window: Vec<u8> = [0_i32, 0, 0, 0].map(i32::to_le_bytes).concat();
    let huge: Vec<u8> = [0, 0, 1 << 29, 1 << 29].map(i32::to_le_bytes).concat();
    let places = 0..exr.len() - window.len();
    let found: Vec<usize> = places
        .filter(|&at| exr[at..].starts_with(&window))
        .collect();
    assert!(!found.is_empty());
    for at in found {
        exr[at..at + huge.len()].copy_from_slice(&huge);
    }
    assert_eq!(
        says(&exr),
        "it says that it has 536870913 x 536870913 pixels"
    );
}

/// Whatever is wrong in a file, the program goes on. Some of these make a library panic.
#[test]
fn damaged_pictures_do_no_harm() {
    let files = [
        written(ImageFormat::Png, &COLORS, ExtendedColorType::Rgb8),
        written(ImageFormat::Tiff, &COLORS, ExtendedColorType::Rgb8),
        channels(&[("R", 0.25), ("G", 0.5), ("B", 1.0)]),
    ];
    for mut file in files {
        for place in 0..file.len() {
            let before = file[place];
            for wrong in [0, 1, 0x7f, 0xff, before ^ 0x10] {
                file[place] = wrong;
                let _ = read(&file, "");
            }
            file[place] = before;
        }
    }
}
