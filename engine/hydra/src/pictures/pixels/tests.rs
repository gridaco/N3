use glam::uvec2;

use super::*;

fn raw(channels: usize, numbers: Numbers) -> Raw {
    let count = match &numbers {
        Numbers::Bytes(all) => all.len(),
        Numbers::Shorts(all) => all.len(),
        Numbers::Floats(all) => all.len(),
    };
    Raw {
        size: uvec2((count / channels) as u32, 1),
        channels,
        numbers,
        is_srgb: None,
        unused: Vec::new(),
    }
}

fn halves(pixels: &Pixels) -> Vec<f32> {
    let halves = pixels.bytes.as_chunks().0;
    halves
        .iter()
        .map(|&half| f16::from_ne_bytes(half).to_f32())
        .collect()
}

fn assert_close(found: &[f32], expected: &[f32]) {
    assert_eq!(found.len(), expected.len());
    for (a, b) in found.iter().zip(expected) {
        assert!((a - b).abs() < 1e-3, "{found:?} is not {expected:?}");
    }
}

#[test]
fn gray_can_become_a_color() {
    let made = |channels, bytes: &[u8]| {
        let raw = raw(channels, Numbers::Bytes(bytes.to_vec())).in_color();
        (raw.channels, raw.numbers)
    };
    let bytes = |all: &[u8]| Numbers::Bytes(all.to_vec());
    assert_eq!(made(1, &[1, 2]), (3, bytes(&[1, 1, 1, 2, 2, 2])));
    assert_eq!(made(2, &[1, 9]), (4, bytes(&[1, 1, 1, 9])));
    assert_eq!(made(3, &[1, 2, 3]), (3, bytes(&[1, 2, 3])));
}

#[test]
fn bytes_stay_bytes() {
    let made = |channels, bytes: &[u8], meaning| {
        let (pixels, missing) = raw(channels, Numbers::Bytes(bytes.to_vec())).pixels(meaning);
        assert_eq!(missing, [""; 0]);
        (pixels.format, pixels.bytes)
    };
    let plain = Meaning::Plain;
    assert_eq!(
        made(1, &[1, 2], plain),
        (TextureFormat::R8Unorm, vec![1, 2])
    );
    assert_eq!(
        made(2, &[1, 2], plain),
        (TextureFormat::Rg8Unorm, vec![1, 2])
    );
    let solid = vec![1, 2, 3, 255, 4, 5, 6, 255];
    let colors = [1, 2, 3, 4, 5, 6];
    assert_eq!(
        made(3, &colors, plain),
        (TextureFormat::Rgba8Unorm, solid.clone())
    );
    assert_eq!(
        made(3, &colors, Meaning::Srgb),
        (TextureFormat::Rgba8UnormSrgb, solid)
    );
    let clear = [1, 2, 3, 4];
    assert_eq!(
        made(4, &clear, Meaning::Srgb),
        (TextureFormat::Rgba8UnormSrgb, clear.to_vec())
    );
}

#[test]
fn gray_for_screens_becomes_light() {
    // Half of what a screen can take is 21% of its light.
    let (pixels, missing) = raw(2, Numbers::Bytes(vec![128, 128])).pixels(Meaning::Srgb);
    assert_eq!(missing, [""; 0]);
    assert_eq!(pixels.format, TextureFormat::Rg16Float);
    assert_close(&halves(&pixels), &[0.2159, 0.502]);
    let (pixels, _) = raw(1, Numbers::Shorts(vec![0, 32_768, 65_535])).pixels(Meaning::Srgb);
    assert_eq!(pixels.format, TextureFormat::R16Float);
    assert_close(&halves(&pixels), &[0.0, 0.2140, 1.0]);
}

#[test]
fn other_color_spaces_become_ours() {
    let space = Meaning::Space("lin_ap1_scene");
    let (pixels, missing) = raw(3, Numbers::Floats(vec![1.0, 0.0, 0.0])).pixels(space);
    assert_eq!(missing, [""; 0]);
    assert_eq!(pixels.format, TextureFormat::Rgba16Float);
    // The primary red of ACEScg, from the matrix that the Academy publishes.
    assert_close(&halves(&pixels), &[1.7051, -0.1302, -0.0240, 1.0]);
    let (pixels, missing) = raw(1, Numbers::Bytes(vec![255])).pixels(space);
    assert_eq!(missing, [""; 0]);
    assert_close(&halves(&pixels), &[1.0]);

    let (pixels, missing) = raw(1, Numbers::Bytes(vec![51])).pixels(Meaning::Space("my_space"));
    assert!(missing[0].contains("my_space"));
    assert_close(&halves(&pixels), &[0.2]);
}

#[test]
fn numbers_that_are_too_large_keep_all_bits() {
    let (pixels, missing) = raw(1, Numbers::Floats(vec![1e6, 2.0])).pixels(Meaning::Plain);
    assert_eq!(pixels.format, TextureFormat::R32Float);
    assert_eq!(pixels.bytes, bytemuck::cast_slice::<f32, u8>(&[1e6, 2.0]));
    assert_eq!(missing, [""; 0]);
}

/// A sky can have a sun that was too bright for its camera.
#[test]
fn numbers_without_an_end_count_as_nothing() {
    for (broken, expected) in [
        (vec![f32::INFINITY, 0.5, 2.0], [0.0, 0.5, 2.0]),
        (vec![0.5, f32::NEG_INFINITY, 2.0], [0.5, 0.0, 2.0]),
        (vec![0.5, 2.0, f32::NAN], [0.5, 2.0, 0.0]),
    ] {
        let (pixels, missing) = raw(1, Numbers::Floats(broken)).pixels(Meaning::Plain);
        assert_eq!(halves(&pixels), expected);
        assert_eq!(
            missing,
            ["Some of its numbers are infinite or undefined. They count as 0."]
        );
    }
}

#[test]
fn alpha_that_says_nothing_is_left_out() {
    let solid = raw(4, Numbers::Bytes(vec![1, 2, 3, 255, 4, 5, 6, 255])).without_idle_alpha();
    assert_eq!(
        (solid.channels, solid.numbers),
        (3, Numbers::Bytes(vec![1, 2, 3, 4, 5, 6]))
    );
    let clear = raw(2, Numbers::Shorts(vec![1, 65_535, 1, 65_534]));
    assert_eq!(clear.clone().without_idle_alpha(), clear);
    let color = raw(3, Numbers::Floats(vec![1.0; 3]));
    assert_eq!(color.clone().without_idle_alpha(), color);
}

#[test]
fn a_smaller_picture_has_the_same_light() {
    let board = Raw {
        size: uvec2(2, 2),
        channels: 2,
        numbers: Numbers::Bytes(vec![0, 0, 255, 100, 255, 200, 0, 100]),
        is_srgb: None,
        unused: Vec::new(),
    };
    let one = |meaning| board.clone().resized(UVec2::ONE, meaning).numbers;
    assert_eq!(one(Meaning::Plain), Numbers::Bytes(vec![128, 100]));
    // Half of the light is much more than half of the number for a screen.
    assert_eq!(one(Meaning::Srgb), Numbers::Bytes(vec![188, 100]));
}

#[test]
fn pixels_between_two_others_count_for_both() {
    for (before, after) in [(uvec2(3, 1), uvec2(2, 1)), (uvec2(1, 3), uvec2(1, 2))] {
        let three = Raw {
            size: before,
            ..raw(1, Numbers::Floats(vec![0.0, 3.0, 6.0]))
        };
        let two = three.resized(after, Meaning::Plain);
        assert_eq!(two.size, after);
        let Numbers::Floats(numbers) = two.numbers else {
            panic!("{:?}", two.numbers);
        };
        assert_close(&numbers, &[1.0, 5.0]);
    }
    // It also works the other way.
    let one = raw(1, Numbers::Shorts(vec![7]));
    let four = one.resized(uvec2(2, 2), Meaning::Plain);
    assert_eq!(four.numbers, Numbers::Shorts(vec![7; 4]));
}
