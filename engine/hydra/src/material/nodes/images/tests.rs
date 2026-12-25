use n3_render::Beyond;

use super::*;
use crate::material::network::{Given, Network};
use crate::material::steps::Step;
use crate::material::testing::{Album, Found, World, file, follow, link, node, numbers, text};

const PIXEL: Vec4 = vec4(0.2, 0.4, 0.6, 0.8);

/// What a node makes of a picture whose pixels are all the same.
fn run(identifier: &str, output: &str, inputs: &[(&str, Given)]) -> Found {
    let network = Network {
        nodes: vec![node(identifier, inputs)],
        ..Default::default()
    };
    let world = World {
        named: vec![("st".into(), vec4(0.3, 0.6, 0.0, 1.0))],
        pixel: PIXEL,
        ..Default::default()
    };
    follow(&network, 0, output, &world)
}

#[track_caller]
fn check(identifier: &str, output: &str, inputs: &[(&str, Given)], expected: &[f32]) {
    let found = run(identifier, output, inputs);
    assert_eq!(found.missing, [""; 0]);
    let numbers = found.numbers.unwrap();
    let is_close = |(a, b): (&f32, &f32)| (a - b).abs() < 1e-6;
    let all = numbers.iter().zip(expected).all(is_close) && numbers.len() == expected.len();
    assert!(all, "{output} of {identifier}: {numbers:?}");
}

/// How the only picture is read, and at which place.
fn picture(steps: &[Step]) -> ([Beyond; 2], Vec4) {
    let read = steps.iter().find_map(|step| match step.act {
        Act::Picture {
            beyond, otherwise, ..
        } => Some((beyond, otherwise)),
        _ => None,
    });
    read.expect("it reads a picture")
}

#[test]
fn a_picture_has_as_many_numbers_as_the_node_wants() {
    let color = [("file", file("color alpha", ""))];
    check("ND_image_color4", "", &color, &[0.2, 0.4, 0.6, 0.8]);
    check("ND_image_color3", "", &color, &[0.2, 0.4, 0.6]);
    check("ND_image_vector2", "", &color, &[0.2, 0.4]);
    check("ND_image_float", "", &color, &[0.2]);
    // Gray is the same in all three.
    let gray = [("file", file("gray", ""))];
    check("ND_image_color4", "", &gray, &[0.2, 0.2, 0.2, 0.8]);
    let gray = [("file", file("gray alpha", ""))];
    check("ND_image_color4", "", &gray, &[0.2, 0.2, 0.2, 0.4]);
    check("ND_image_vector2", "", &gray, &[0.2, 0.4]);
}

#[test]
fn usd_scales_and_shifts_what_a_picture_has() {
    let plain = [("file", file("color alpha", ""))];
    check("UsdUVTexture", "rgb", &plain, &[0.2, 0.4, 0.6]);
    for (output, expected) in [("r", 0.2), ("g", 0.4), ("b", 0.6), ("a", 0.8)] {
        check("UsdUVTexture", output, &plain, &[expected]);
    }
    let shifted = [
        ("file", file("color alpha", "")),
        ("scale", numbers(&[2.0, 2.0, 2.0, 0.5])),
        ("bias", numbers(&[-1.0, 0.0, 1.0, 0.25])),
    ];
    check("UsdUVTexture", "rgb", &shifted, &[-0.6, 0.8, 2.2]);
    check("UsdUVTexture", "b", &shifted, &[2.2]);
    check("UsdUVTexture", "a", &shifted, &[0.65]);
}

#[test]
fn pictures_without_alpha_are_solid() {
    let repeat = [
        ("file", file("color", "")),
        ("wrapS", text("repeat")),
        ("wrapT", text("mirror")),
    ];
    let found = run("UsdUVTexture", "a", &repeat);
    assert!(found.is_known);
    assert_eq!(found.numbers, Some(vec![1.0]));
    // Unless there is nothing beyond their edges.
    let ends = [
        ("file", file("color", "")),
        ("wrapS", text("repeat")),
        ("wrapT", text("black")),
    ];
    assert!(!run("UsdUVTexture", "a", &ends).is_known);
}

#[test]
fn edges_are_named_differently_in_usd_and_materialx() {
    let of = |identifier: &str, names: [&str; 2], words: [&str; 2]| {
        let mut inputs = vec![
            ("file", file("color", "")),
            ("default", numbers(&[0.5, 0.6, 0.7])),
        ];
        if !words[0].is_empty() {
            inputs.extend(names.into_iter().zip(words.map(text)));
        }
        picture(&run(identifier, "rgb", &inputs).steps)
    };
    let usd = |words| of("UsdUVTexture", ["wrapS", "wrapT"], words);
    assert_eq!(
        usd(["repeat", "mirror"]),
        ([Beyond::Repeat, Beyond::Mirror], Vec4::ZERO)
    );
    assert_eq!(
        usd(["clamp", "black"]),
        ([Beyond::Clamp, Beyond::Nothing], Vec4::ZERO)
    );
    assert_eq!(usd(["", ""]).0, [Beyond::Nothing; 2]);
    let materialx = |words| of("ND_image_color3", ["uaddressmode", "vaddressmode"], words);
    let otherwise = vec4(0.5, 0.6, 0.7, 1.0);
    assert_eq!(
        materialx(["periodic", "mirror"]),
        ([Beyond::Repeat, Beyond::Mirror], otherwise)
    );
    assert_eq!(
        materialx(["clamp", "constant"]).0,
        [Beyond::Clamp, Beyond::Nothing]
    );
    assert_eq!(materialx(["", ""]).0, [Beyond::Repeat; 2]);
    // The one that MaterialX has for USD's node.
    let both = |words| of("ND_UsdUVTexture_23", ["wrapS", "wrapT"], words);
    assert_eq!(both(["black", "clamp"]).0, [Beyond::Nothing, Beyond::Clamp]);
    assert_eq!(both(["", ""]).0, [Beyond::Repeat; 2]);
}

#[test]
fn beyond_its_edges_a_picture_shows_the_default() {
    let default = [0.1, 0.2, 0.3, 0.4];
    for (identifier, count) in [
        ("ND_image_float", 1),
        ("ND_image_vector2", 2),
        ("ND_image_color3", 3),
        ("ND_image_vector4", 4),
    ] {
        let default = &default[..count];
        for name in ["gray", "gray alpha", "color", "color alpha"] {
            let network = Network {
                nodes: vec![node(
                    identifier,
                    &[
                        ("file", file(name, "")),
                        ("default", numbers(default)),
                        ("texcoord", numbers(&[1.5, 0.5])),
                        ("uaddressmode", text("constant")),
                    ],
                )],
                ..Default::default()
            };
            let seen = |pixel| {
                let world = World {
                    pixel,
                    ..Default::default()
                };
                follow(&network, 0, "", &world)
            };
            let (_, outside) = picture(&seen(PIXEL).steps);
            let found = seen(outside).numbers;
            assert_eq!(found.as_deref(), Some(default), "{identifier} of {name}");
        }
    }
    // It can also come from somewhere else, but only change along the surface when there is no
    // picture at all.
    for (picture, what) in [
        (
            "color",
            "Its node `ND_image_color3` has something beyond the edges of its picture that changes from place to place. It is black there.",
        ),
        ("nowhere.png", "Its picture nowhere.png is missing."),
    ] {
        let changes = Network {
            nodes: vec![
                node(
                    "ND_image_color3",
                    &[
                        ("file", file(picture, "")),
                        ("default", link(1, "")),
                        ("uaddressmode", text("constant")),
                    ],
                ),
                node("ND_normal_vector3", &[]),
            ],
            ..Default::default()
        };
        let missing = follow(&changes, 0, "", &World::default()).missing;
        assert_eq!(missing, [what]);
    }
}

#[test]
fn missing_pictures_have_a_stand_in() {
    let missing = [
        ("file", file("nowhere.png", "")),
        ("fallback", numbers(&[0.1, 0.2, 0.3, 0.4])),
        ("scale", numbers(&[2.0; 4])),
    ];
    let found = run("UsdUVTexture", "rgb", &missing);
    assert_eq!(found.missing, ["Its picture nowhere.png is missing."]);
    assert_eq!(found.numbers, Some(vec![0.1, 0.2, 0.3]));
    let found = run(
        "ND_image_color3",
        "",
        &[
            ("file", file("nowhere.png", "")),
            ("default", numbers(&[0.1, 0.2, 0.3])),
        ],
    );
    assert_eq!(found.missing.len(), 1);
    assert_eq!(found.numbers, Some(vec![0.1, 0.2, 0.3]));
    // A node that names no picture misses none.
    let found = run("UsdUVTexture", "a", &[]);
    assert_eq!(found.missing, [""; 0]);
    assert_eq!(found.numbers, Some(vec![1.0]));
}

#[test]
fn color_spaces_come_from_the_file_or_the_node() {
    let asked = |identifier: &str, inputs: &[(&str, Given)]| {
        let network = Network {
            nodes: vec![node(identifier, inputs)],
            ..Default::default()
        };
        let mut album = Album::default();
        let axes = crate::material::walk::Axes::new(Default::default());
        let library = crate::material::library::library();
        crate::material::walk::Walk::new(&network, library, &mut album, axes)
            .call(0)
            .result("");
        album.asked.remove(0)
    };
    let usd = |space: &str| asked("UsdUVTexture", &[("file", file("color", space))]);
    assert_eq!(usd("raw"), Colors::Plain);
    assert_eq!(usd("sRGB"), Colors::Srgb);
    assert_eq!(usd("auto"), Colors::Auto);
    assert_eq!(usd(""), Colors::Auto);
    assert_eq!(usd("lin_ap1_scene"), Colors::Named("lin_ap1_scene".into()));
    // What the node says counts more than what its file says.
    let beside = [
        ("file", file("color", "srgb_texture")),
        ("sourceColorSpace", text("raw")),
    ];
    assert_eq!(asked("UsdUVTexture", &beside), Colors::Plain);
    let materialx = |node: &str, space: &str| asked(node, &[("file", file("color", space))]);
    assert_eq!(materialx("ND_image_color3", "srgb_texture"), Colors::Srgb);
    assert_eq!(materialx("ND_image_color3", ""), Colors::Plain);
    // Unlike USD's node of this name.
    let its_own = |space| materialx("ND_UsdUVTexture_23", space);
    assert_eq!(its_own(""), Colors::Plain);
    assert_eq!(its_own("srgb_texture"), Colors::Srgb);
    // A roughness is a number, however the file was made.
    assert_eq!(materialx("ND_image_float", "srgb_texture"), Colors::Plain);
}

#[test]
fn tiles_lie_side_by_side() {
    let found = run(
        "UsdUVTexture",
        "rgb",
        &[
            ("file", file("tiles", "")),
            ("st", numbers(&[2.5, 2.5])),
            ("wrapS", text("repeat")),
        ],
    );
    assert_eq!(picture(&found.steps), ([Beyond::Nothing; 2], Vec4::ZERO));
    let Act::Value(place) = found.steps[0].act else {
        panic!("the place is known: {:?}", found.steps);
    };
    // Three in a row and two rows. The first one is for places from (1, 2) to (2, 3).
    assert!(
        (place - vec4(0.5, 0.25, 0.0, 1.0)).abs().max_element() < 1e-6,
        "{place}"
    );
}

#[test]
fn what_is_not_done_with_a_picture_is_said() {
    for (identifier, name, value, what) in [
        (
            "ND_image_color3",
            "layer",
            text("second"),
            "wants one layer of its picture. It gets the first.",
        ),
        (
            "ND_image_color3",
            "framerange",
            text("1-10"),
            "wants a picture for each frame. It gets the same one all the time.",
        ),
        (
            "ND_hextiledimage_color3",
            "tiling",
            numbers(&[2.0, 4.0]),
            "lays its picture out in rows here, without turning any of it.",
        ),
    ] {
        let place = ("texcoord", numbers(&[0.3, 0.6]));
        let inputs = [("file", file("color", "")), place, (name, value)];
        let found = run(identifier, "", &inputs);
        assert_eq!(found.missing, [format!("Its node `{identifier}` {what}")]);
        let [x, y] = match name {
            "tiling" => [0.6, 2.4],
            _ => [0.3, 0.6],
        };
        let place = &found.steps[0].act;
        assert_eq!(*place, Act::Value(vec4(x, y, 0.0, 1.0)), "{identifier}");
    }
}

#[test]
fn the_closest_pixel_can_be_asked_for() {
    // The picture has 8 × 4 pixels.
    let inputs = [
        ("file", file("color", "")),
        ("texcoord", numbers(&[0.3, 0.6])),
        ("filtertype", text("closest")),
    ];
    let found = run("ND_image_color3", "", &inputs);
    let Act::Value(place) = found.steps[0].act else {
        panic!("the place is known: {:?}", found.steps);
    };
    assert!(
        (place - vec4(2.5 / 8.0, 2.5 / 4.0, 0.0, 1.0))
            .abs()
            .max_element()
            < 1e-6,
        "{place}"
    );
}
