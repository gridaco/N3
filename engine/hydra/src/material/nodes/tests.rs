//! Every node against numbers that MaterialX' specification gives for it.

use std::f32::consts::{FRAC_PI_2, FRAC_PI_3, FRAC_PI_6, LN_10};
use std::slice::from_ref;

use glam::{Affine3A, DAffine3, DMat3, Vec4, dvec3, vec3, vec4};

use crate::material::library::{Otherwise, library};
use crate::material::network::{Given, Network};
use crate::material::steps::Act;
use crate::material::testing::{Found, World, file, follow, follow_in, link, node, numbers, text};
use crate::material::value::Kind;

type Input<'a> = (&'a str, &'a [f32]);

/// Checks one node two times: with inputs that the file has, which need no steps at all, and
/// with inputs that only the shape knows.
#[track_caller]
fn check(identifier: &str, inputs: &[Input], expected: &[f32]) {
    check_known(identifier, inputs, expected);
    let definition = library().definition(identifier).unwrap();
    let mut network = Network {
        nodes: vec![Default::default()],
        ..Default::default()
    };
    let mut world = World::default();
    let mut inputs_of_shape = Vec::new();
    for (name, value) in inputs {
        let kind = definition.input(name).unwrap().kind;
        // These cannot change from place to place.
        let kind_name = match kind {
            _ if matches!(*name, "index" | "octaves") => None,
            Kind::Float => Some("float"),
            Kind::Integer => Some("integer"),
            Kind::Boolean => Some("boolean"),
            Kind::Vector2 => Some("vector2"),
            Kind::Color3 | Kind::Vector3 => Some("color3"),
            Kind::Color4 | Kind::Vector4 => Some("color4"),
            _ => None,
        };
        let Some(kind_name) = kind_name else {
            inputs_of_shape.push((*name, numbers(value)));
            continue;
        };
        let reader = format!("ND_geompropvalue_{kind_name}");
        inputs_of_shape.push((*name, link(network.nodes.len(), "out")));
        network
            .nodes
            .push(node(&reader, &[("geomprop", text(name))]));
        // Whatever else the shape has there must not matter.
        let mut four = vec4(-7.0, 77.0, -0.7, 777.0);
        for (i, &number) in value.iter().enumerate() {
            four[i] = number;
        }
        world.named.push(((*name).into(), four));
    }
    network.nodes[0] = node(identifier, &inputs_of_shape);
    compare(identifier, &follow(&network, 0, "", &world), expected);
}

#[track_caller]
fn check_known(identifier: &str, inputs: &[Input], expected: &[f32]) {
    let given: Vec<_> = inputs
        .iter()
        .map(|(name, value)| (*name, numbers(value)))
        .collect();
    let network = Network {
        nodes: vec![node(identifier, &given)],
        ..Default::default()
    };
    let found = follow(&network, 0, "", &World::default());
    compare(identifier, &found, expected);
    assert!(found.is_known, "{identifier}: {:?}", found.steps);
}

#[track_caller]
fn compare(what: &str, found: &Found, expected: &[f32]) {
    assert_eq!(found.missing, [""; 0], "{what}");
    compare_numbers(what, found, expected);
}

#[track_caller]
fn compare_numbers(what: &str, found: &Found, expected: &[f32]) {
    let result = found
        .numbers
        .as_deref()
        .unwrap_or_else(|| panic!("{what} makes no numbers"));
    let is_close = |(a, b): (&f32, &f32)| (a - b).abs() <= 2e-5 * b.abs().max(1.0);
    assert!(
        result.len() == expected.len() && result.iter().zip(expected).all(is_close),
        "{what}: {result:?} instead of {expected:?} from {:?}",
        found.steps
    );
}

#[test]
fn arithmetic() {
    let (a, b): (&[f32], &[f32]) = (&[1.0, -2.0, 0.5], &[4.0, 0.5, 2.0]);
    let both = [("in1", a), ("in2", b)];
    check("ND_add_color3", &both, &[5.0, -1.5, 2.5]);
    check("ND_subtract_vector3", &both, &[-3.0, -2.5, -1.5]);
    check("ND_multiply_color3", &both, &[4.0, -1.0, 1.0]);
    check("ND_divide_vector3", &both, &[0.25, -4.0, 0.25]);
    check("ND_modulo_vector3", &both, &[1.0, 0.0, 0.5]);
    check("ND_min_color3", &both, &[1.0, -2.0, 0.5]);
    check("ND_max_color3", &both, &[4.0, 0.5, 2.0]);
    // One number for all.
    check(
        "ND_add_color3FA",
        &[("in1", a), ("in2", &[1.0])],
        &[2.0, -1.0, 1.5],
    );
    check(
        "ND_multiply_vector4FA",
        &[("in1", &[1.0, 2.0, 3.0, 4.0]), ("in2", &[2.0])],
        &[2.0, 4.0, 6.0, 8.0],
    );
    check(
        "ND_power_color3",
        &[("in1", &[2.0, 3.0, 4.0]), ("in2", &[3.0, 2.0, 0.5])],
        &[8.0, 9.0, 2.0],
    );
    check(
        "ND_power_float",
        &[("in1", &[2.0]), ("in2", &[-1.0])],
        &[0.5],
    );
    check("ND_add_float", &[("in1", &[2.0]), ("in2", &[3.0])], &[5.0]);
    check(
        "ND_add_integer",
        &[("in1", &[2.0]), ("in2", &[3.0])],
        &[5.0],
    );
    check(
        "ND_modulo_float",
        &[("in1", &[-1.0]), ("in2", &[3.0])],
        &[2.0],
    );
    check("ND_fract_float", &[("in", &[-0.25])], &[0.75]);
    check("ND_invert_color3", &[("in", a)], &[0.0, 3.0, 0.5]);
    check(
        "ND_invert_float",
        &[("in", &[0.25]), ("amount", &[2.0])],
        &[1.75],
    );
    check("ND_absval_vector3", &[("in", a)], &[1.0, 2.0, 0.5]);
    check("ND_sign_vector3", &[("in", a)], &[1.0, -1.0, 1.0]);
    check("ND_floor_color3", &[("in", a)], &[1.0, -2.0, 0.0]);
    check("ND_ceil_color3", &[("in", a)], &[1.0, -2.0, 1.0]);
    check("ND_round_vector2", &[("in", &[0.4, 1.6])], &[0.0, 2.0]);
    check("ND_floor_integer", &[("in", &[1.7])], &[1.0]);
    check("ND_ceil_integer", &[("in", &[1.2])], &[2.0]);
    check("ND_round_integer", &[("in", &[1.2])], &[1.0]);
    check(
        "ND_safepower_float",
        &[("in1", &[-2.0]), ("in2", &[2.0])],
        &[-4.0],
    );
}

#[test]
fn functions() {
    check("ND_sin_float", &[("in", &[0.5])], &[0.479426]);
    check("ND_cos_float", &[("in", &[0.5])], &[0.877583]);
    check("ND_tan_float", &[("in", &[0.5])], &[0.546302]);
    check("ND_asin_float", &[("in", &[0.5])], &[FRAC_PI_6]);
    check("ND_acos_float", &[("in", &[0.5])], &[FRAC_PI_3]);
    check(
        "ND_atan2_float",
        &[("iny", &[1.0]), ("inx", &[-1.0])],
        &[2.356194],
    );
    // What its inputs were called before version 1.39.
    check_known(
        "ND_atan2_float",
        &[("in1", &[0.5]), ("in2", &[2.0])],
        &[0.244979],
    );
    check("ND_sqrt_float", &[("in", &[6.25])], &[2.5]);
    check("ND_ln_float", &[("in", &[10.0])], &[LN_10]);
    check("ND_exp_float", &[("in", &[2.0])], &[7.389056]);
    check(
        "ND_clamp_vector3",
        &[("in", &[-1.0, 0.5, 2.0])],
        &[0.0, 0.5, 1.0],
    );
    check(
        "ND_clamp_float",
        &[("in", &[5.0]), ("low", &[1.0]), ("high", &[3.0])],
        &[3.0],
    );
    check("ND_trianglewave_float", &[("in", &[0.75])], &[0.25]);
}

#[test]
fn directions() {
    let three = [
        ("in1", &[1.0, 2.0, 3.0][..]),
        ("in2", &[4.0, -5.0, 6.0][..]),
    ];
    check("ND_dotproduct_vector3", &three, &[12.0]);
    check("ND_crossproduct_vector3", &three, &[27.0, 6.0, -13.0]);
    check(
        "ND_dotproduct_vector2",
        &[("in1", &[1.0, 2.0]), ("in2", &[4.0, -5.0])],
        &[-6.0],
    );
    let four = [
        ("in1", &[1.0, 2.0, 3.0, 4.0][..]),
        ("in2", &[4.0, -5.0, 6.0, 0.5][..]),
    ];
    check("ND_dotproduct_vector4", &four, &[14.0]);
    check("ND_magnitude_vector2", &[("in", &[3.0, 4.0])], &[5.0]);
    check("ND_magnitude_vector3", &[("in", &[2.0, 3.0, 6.0])], &[7.0]);
    check(
        "ND_magnitude_vector4",
        &[("in", &[1.0, 1.0, 1.0, 1.0])],
        &[2.0],
    );
    check("ND_normalize_vector2", &[("in", &[3.0, 4.0])], &[0.6, 0.8]);
    check(
        "ND_normalize_vector3",
        &[("in", &[2.0, 3.0, 6.0])],
        &[2.0 / 7.0, 3.0 / 7.0, 6.0 / 7.0],
    );
    check(
        "ND_normalize_vector4",
        &[("in", &[1.0, 1.0, 1.0, -1.0])],
        &[0.5, 0.5, 0.5, -0.5],
    );
    check(
        "ND_distance_vector3",
        &[("in1", &[1.0, 1.0, 1.0]), ("in2", &[3.0, 4.0, 7.0])],
        &[7.0],
    );
    // A mirror that lies flat.
    check(
        "ND_reflect_vector3",
        &[("in", &[1.0, -1.0, 0.0]), ("normal", &[0.0, 1.0, 0.0])],
        &[1.0, 1.0, 0.0],
    );
    // Clockwise, seen from the side that an axis points to.
    check(
        "ND_rotate2d_vector2",
        &[("in", &[1.0, 0.0]), ("amount", &[90.0])],
        &[0.0, -1.0],
    );
    check(
        "ND_rotate2d_vector2",
        &[("in", &[2.0, 1.0]), ("amount", &[30.0])],
        &[2.232051, -0.133975],
    );
    let turn = [
        ("in", &[1.0, 0.0, 5.0][..]),
        ("amount", &[90.0]),
        ("axis", &[0.0, 0.0, 2.0]),
    ];
    check("ND_rotate3d_vector3", &turn, &[0.0, -1.0, 5.0]);
}

#[test]
fn matrices() {
    // Moves to the side by 3 and down by 1, after twice the size.
    let flat: &[f32] = &[2.0, 0.0, 0.0, 0.0, 2.0, 0.0, 3.0, -1.0, 1.0];
    check(
        "ND_transformmatrix_vector2M3",
        &[("in", &[1.0, 2.0]), ("mat", flat)],
        &[5.0, 3.0],
    );
    // The rows go to where the axes were.
    let turn: &[f32] = &[0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 1.0, 0.0, 0.0];
    check(
        "ND_transformmatrix_vector3",
        &[("in", &[1.0, 2.0, 3.0]), ("mat", turn)],
        &[3.0, 1.0, 2.0],
    );
    let far: &[f32] = &[
        1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 7.0, 8.0, 9.0, 1.0,
    ];
    check(
        "ND_transformmatrix_vector3M4",
        &[("in", &[1.0, 2.0, 3.0]), ("mat", far)],
        &[8.0, 10.0, 12.0],
    );
    check(
        "ND_transformmatrix_vector4",
        &[("in", &[1.0, 2.0, 3.0, 2.0]), ("mat", far)],
        &[15.0, 18.0, 21.0, 2.0],
    );
    check("ND_determinant_matrix33", &[("in", flat)], &[4.0]);
    check(
        "ND_extract_matrix44",
        &[("in", far), ("index", &[3.0])],
        &[7.0, 8.0, 9.0, 1.0],
    );

    // Back from where the matrix leads, through a chain of nodes that make matrices.
    let chain = |identifier: &str, inputs: &[(&str, Given)]| Network {
        nodes: vec![
            node(
                "ND_transformmatrix_vector3",
                &[("in", numbers(&[1.0, 2.0, 3.0])), ("mat", link(1, "out"))],
            ),
            node(identifier, inputs),
        ],
        ..Default::default()
    };
    let twice = numbers(&[2.0, 0.0, 0.0, 0.0, 4.0, 0.0, 0.0, 0.0, 8.0]);
    let turn = numbers(turn);
    for (identifier, inputs, expected) in [
        (
            "ND_invertmatrix_matrix33",
            vec![("in", turn.clone())],
            [2.0, 3.0, 1.0],
        ),
        (
            "ND_transpose_matrix33",
            vec![("in", turn.clone())],
            [2.0, 3.0, 1.0],
        ),
        // Turned first, and then made larger.
        (
            "ND_multiply_matrix33",
            vec![("in1", turn.clone()), ("in2", twice.clone())],
            [6.0, 4.0, 16.0],
        ),
        (
            "ND_divide_matrix33",
            vec![("in1", twice.clone()), ("in2", twice.clone())],
            [1.0, 2.0, 3.0],
        ),
        (
            "ND_add_matrix33",
            vec![("in1", twice.clone()), ("in2", twice.clone())],
            [4.0, 16.0, 48.0],
        ),
        (
            "ND_subtract_matrix33",
            vec![("in1", twice.clone()), ("in2", turn)],
            [-1.0, 7.0, 22.0],
        ),
        (
            "ND_creatematrix_vector3_matrix33",
            vec![
                ("in1", numbers(&[1.0, 1.0, 1.0])),
                ("in2", numbers(&[0.0, 1.0, 0.0])),
                ("in3", numbers(&[0.0, 0.0, 1.0])),
            ],
            [1.0, 3.0, 4.0],
        ),
    ] {
        let found = follow(&chain(identifier, &inputs), 0, "", &World::default());
        compare(identifier, &found, &expected);
    }

    // The fourth row is where the origin goes, also when only the shape knows it.
    let world = World {
        named: vec![("origin".into(), vec4(0.5, 0.25, 0.125, 77.0))],
        ..Default::default()
    };
    let all = [1.0, 2.0, 3.0, 1.0];
    let expected = [1.5, 2.25, 3.125, 1.0];
    for (identifier, count) in [
        ("ND_transformmatrix_vector3M4", 3),
        ("ND_transformmatrix_vector4", 4),
    ] {
        for origin in [numbers(&[0.5, 0.25, 0.125]), link(2, "out")] {
            let given = [("in", numbers(&all[..count])), ("mat", link(1, "out"))];
            let network = Network {
                nodes: vec![
                    node(identifier, &given),
                    node("ND_creatematrix_vector3_matrix44", &[("in4", origin)]),
                    node("ND_geompropvalue_vector3", &[("geomprop", text("origin"))]),
                ],
                ..Default::default()
            };
            let found = follow(&network, 0, "", &world);
            compare(identifier, &found, &expected[..count]);
        }
    }
}

/// Files are not strict about it, and connect a picture's red to a color, for example.
#[test]
fn numbers_of_another_width_fit_as_well() {
    for (identifier, given, expected) in [
        ("ND_add_color3", &[0.25][..], &[0.25; 3][..]),
        ("ND_add_color4", &[0.25], &[0.25; 4]),
        ("ND_add_vector3", &[0.25, 0.5], &[0.25, 0.5, 0.0]),
        ("ND_add_color4", &[0.25, 0.5], &[0.25, 0.5, 0.0, 1.0]),
        ("ND_add_color4", &[0.25, 0.5, 0.75], &[0.25, 0.5, 0.75, 1.0]),
        ("ND_add_color3", &[0.25, 0.5, 0.75, 0.9], &[0.25, 0.5, 0.75]),
        ("ND_add_float", &[0.25, 0.5, 0.75], &[0.25]),
    ] {
        let other = match given.len() {
            1 => "ND_constant_float",
            2 => "ND_constant_vector2",
            3 => "ND_constant_color3",
            _ => "ND_constant_color4",
        };
        // Written down, and from another node.
        for in1 in [numbers(given), link(1, "out")] {
            let network = Network {
                nodes: vec![
                    node(identifier, &[("in1", in1)]),
                    node(other, &[("value", numbers(given))]),
                ],
                ..Default::default()
            };
            let found = follow(&network, 0, "", &World::default());
            compare(identifier, &found, expected);
        }
    }
}

#[test]
fn colors() {
    check(
        "ND_luminance_color3",
        &[("in", &[1.0, 0.5, 0.25])],
        &[0.622692; 3],
    );
    check(
        "ND_luminance_color4",
        &[("in", &[1.0, 0.5, 0.25, 0.3])],
        &[0.622692, 0.622692, 0.622692, 0.3],
    );
    check(
        "ND_rgbtohsv_color3",
        &[("in", &[0.0, 0.5, 0.0])],
        &[1.0 / 3.0, 1.0, 0.5],
    );
    check(
        "ND_hsvtorgb_color4",
        &[("in", &[2.0 / 3.0, 0.5, 1.0, 0.3])],
        &[0.5, 0.5, 1.0, 0.3],
    );
    // Half as much color, and half as bright.
    let inputs = [("in", &[1.0, 0.0, 0.0][..]), ("amount", &[0.0, 0.5, 0.5])];
    check("ND_hsvadjust_color3", &inputs, &[0.5, 0.25, 0.25]);
    check(
        "ND_saturate_color3",
        &[("in", &[1.0, 0.5, 0.25]), ("amount", &[0.0])],
        &[0.622692; 3],
    );
    let sums = [("in", &[0.25][..]), ("amount", &[3.0]), ("pivot", &[0.5])];
    check("ND_contrast_float", &sums, &[-0.25]);
    // The middle of sRGB is a fifth of the light.
    check(
        "ND_srgb_texture_to_lin_rec709_color3",
        &[("in", &[0.5, 0.04, 1.0])],
        &[0.214041, 0.003096, 1.0],
    );
    check(
        "ND_acescg_to_lin_rec709_color3",
        &[("in", &[1.0, 1.0, 1.0])],
        &[1.0, 1.0, 1.0],
    );
    for (kelvin, expected) in [
        (1800.0, [2.774756, 0.575420, 0.0]),
        (2500.0, [2.062505, 0.770975, 0.140739]),
        (6504.0, [1.04231, 0.98390, 1.03553]),
    ] {
        check_known("ND_blackbody", &[("temperature", &[kelvin])], &expected);
    }
}

#[test]
fn ranges() {
    let range = |low: &'static [f32], high: &'static [f32]| [("inlow", low), ("inhigh", high)];
    let remap = [
        &[
            ("in", &[3.0][..]),
            ("outlow", &[10.0]),
            ("outhigh", &[20.0]),
        ][..],
        &range(&[1.0], &[5.0]),
    ]
    .concat();
    check("ND_remap_float", &remap, &[15.0]);
    check(
        "ND_range_float",
        &[("in", &[0.75]), ("gamma", &[2.0])],
        &[0.866025],
    );
    check("ND_smoothstep_float", &[("in", &[0.25])], &[0.15625]);
    check(
        "ND_smoothstep_float",
        &[("in", &[3.0]), ("low", &[2.0]), ("high", &[6.0])],
        &[0.15625],
    );
    check(
        "ND_smoothstep_float",
        &[("in", &[9.0]), ("low", &[2.0]), ("high", &[6.0])],
        &[1.0],
    );
    check(
        "ND_smoothstep_float",
        &[("in", &[1.0]), ("low", &[2.0]), ("high", &[6.0])],
        &[0.0],
    );
    // A range without a width is a step.
    check(
        "ND_smoothstep_float",
        &[("in", &[2.0]), ("low", &[2.0]), ("high", &[2.0])],
        &[1.0],
    );
    check(
        "ND_smoothstep_float",
        &[("in", &[1.9]), ("low", &[2.0]), ("high", &[2.0])],
        &[0.0],
    );
    for (number, expected) in [(1.0, 0.0), (1.9, 0.0), (2.0, 1.0), (4.0, 1.0), (7.0, 1.0)] {
        check(
            "ND_smoothstep_float",
            &[("in", &[number]), ("low", &[6.0]), ("high", &[2.0])],
            &[expected],
        );
    }
}

#[test]
fn one_picture_on_top_of_another() {
    let (fg, bg): (&[f32], &[f32]) = (&[0.5, 0.2, 0.8], &[0.4, 0.6, 1.0]);
    let all = [("fg", fg), ("bg", bg)];
    let half = [("fg", fg), ("bg", bg), ("mix", &[0.5][..])];
    check("ND_plus_color3", &all, &[0.9, 0.8, 1.8]);
    check("ND_plus_color3", &half, &[0.65, 0.7, 1.4]);
    check("ND_minus_color3", &all, &[-0.1, 0.4, 0.2]);
    check("ND_difference_color3", &all, &[0.1, 0.4, 0.2]);
    check("ND_burn_color3", &all, &[-0.2, -1.0, 1.0]);
    check("ND_burn_color3", &half, &[0.1, -0.2, 1.0]);
    check("ND_burn_float", &[("fg", &[0.0]), ("bg", &[0.5])], &[0.0]);
    check("ND_dodge_color3", &all, &[0.8, 0.75, 5.0]);
    check("ND_dodge_float", &[("fg", &[1.0]), ("bg", &[0.5])], &[0.0]);
    check("ND_screen_color3", &all, &[0.7, 0.68, 1.0]);
    check(
        "ND_overlay_float",
        &[("fg", &[0.25]), ("bg", &[0.4])],
        &[0.2],
    );
    check(
        "ND_overlay_float",
        &[("fg", &[0.25]), ("bg", &[0.6])],
        &[0.4],
    );
    check("ND_mix_color3", &half, &[0.45, 0.4, 0.9]);
    check(
        "ND_mix_color3_color3",
        &[("fg", fg), ("bg", bg), ("mix", &[0.0, 1.0, 0.5])],
        &[0.4, 0.2, 0.9],
    );

    let (fg, bg): (&[f32], &[f32]) = (&[0.5, 0.2, 0.8, 0.25], &[0.4, 0.6, 1.0, 0.5]);
    let all = [("fg", fg), ("bg", bg)];
    check("ND_over_color4", &all, &[0.8, 0.65, 1.55, 0.625]);
    check("ND_in_color4", &all, &[0.25, 0.1, 0.4, 0.125]);
    check("ND_mask_color4", &all, &[0.1, 0.15, 0.25, 0.125]);
    check("ND_out_color4", &all, &[0.25, 0.1, 0.4, 0.125]);
    check("ND_matte_color4", &all, &[0.425, 0.5, 0.95, 0.625]);
    check("ND_disjointover_color4", &all, &[0.9, 0.8, 1.8, 0.75]);
    let solid = [("fg", &[0.5, 0.2, 0.8, 0.8][..]), ("bg", bg)];
    check("ND_disjointover_color4", &solid, &[0.66, 0.44, 1.2, 1.0]);
    check(
        "ND_premult_color4",
        &[("in", fg)],
        &[0.125, 0.05, 0.2, 0.25],
    );
    check("ND_unpremult_color4", &[("in", fg)], &[2.0, 0.8, 3.2, 0.25]);
    check(
        "ND_inside_color3",
        &[("in", &[0.5, 0.2, 0.8]), ("mask", &[0.5])],
        &[0.25, 0.1, 0.4],
    );
    check(
        "ND_outside_color3",
        &[("in", &[0.5, 0.2, 0.8]), ("mask", &[0.75])],
        &[0.125, 0.05, 0.2],
    );
}

#[test]
fn choices() {
    let choose = |value1: &'static [f32], value2: &'static [f32]| {
        [
            ("value1", value1),
            ("value2", value2),
            ("in1", &[10.0][..]),
            ("in2", &[20.0]),
        ]
    };
    for (identifier, smaller, equal, larger) in [
        ("ND_ifgreater_float", 20.0, 20.0, 10.0),
        ("ND_ifgreatereq_float", 20.0, 10.0, 10.0),
        ("ND_ifequal_float", 20.0, 10.0, 20.0),
    ] {
        check(identifier, &choose(&[1.0], &[2.0]), &[smaller]);
        check(identifier, &choose(&[2.0], &[2.0]), &[equal]);
        check(identifier, &choose(&[3.0], &[2.0]), &[larger]);
    }
    check(
        "ND_ifgreater_boolean",
        &[("value1", &[3.0]), ("value2", &[2.0])],
        &[1.0],
    );
    check(
        "ND_ifgreatereq_boolean",
        &[("value1", &[1.0]), ("value2", &[2.0])],
        &[0.0],
    );
    check(
        "ND_ifequal_boolean",
        &[("value1", &[2.0]), ("value2", &[2.0])],
        &[1.0],
    );
    for (a, b) in [(0.0, 0.0), (1.0, 0.0), (0.0, 1.0), (1.0, 1.0)] {
        let both = [("in1", &[a][..]), ("in2", &[b])];
        let is = |yes: bool| [f32::from(yes)];
        let (a, b) = (a == 1.0, b == 1.0);
        check("ND_logical_and", &both, &is(a && b));
        check("ND_logical_or", &both, &is(a || b));
        check("ND_logical_xor", &both, &is(a != b));
    }
    check("ND_logical_not", &[("in", &[1.0])], &[0.0]);
    let several = [
        ("in1", &[5.0][..]),
        ("in2", &[6.0]),
        ("in3", &[7.0]),
        ("which", &[2.0]),
    ];
    check("ND_switch_float", &several, &[7.0]);
}

#[test]
fn numbers_side_by_side() {
    check(
        "ND_combine2_vector2",
        &[("in1", &[1.0]), ("in2", &[2.0])],
        &[1.0, 2.0],
    );
    check(
        "ND_combine2_color4CF",
        &[("in1", &[1.0, 2.0, 3.0]), ("in2", &[4.0])],
        &[1.0, 2.0, 3.0, 4.0],
    );
    check(
        "ND_combine2_vector4VV",
        &[("in1", &[1.0, 2.0]), ("in2", &[3.0, 4.0])],
        &[1.0, 2.0, 3.0, 4.0],
    );
    let three = [("in1", &[1.0][..]), ("in2", &[2.0]), ("in3", &[3.0])];
    check("ND_combine3_color3", &three, &[1.0, 2.0, 3.0]);
    check(
        "ND_combine4_vector4",
        &[&three[..], &[("in4", &[4.0])]].concat(),
        &[1.0, 2.0, 3.0, 4.0],
    );
    check(
        "ND_extract_color3",
        &[("in", &[1.0, 2.0, 3.0]), ("index", &[1.0])],
        &[2.0],
    );
    check("ND_convert_float_color3", &[("in", &[0.5])], &[0.5; 3]);
    check(
        "ND_convert_color3_color4",
        &[("in", &[1.0, 2.0, 3.0])],
        &[1.0, 2.0, 3.0, 1.0],
    );
    check(
        "ND_convert_color4_color3",
        &[("in", &[1.0, 2.0, 3.0, 4.0])],
        &[1.0, 2.0, 3.0],
    );
    check("ND_convert_boolean_float", &[("in", &[1.0])], &[1.0]);
    let network = Network {
        nodes: vec![node(
            "ND_separate3_color3",
            &[("in", numbers(&[1.0, 2.0, 3.0]))],
        )],
        ..Default::default()
    };
    compare(
        "the blue",
        &follow(&network, 0, "outb", &World::default()),
        &[3.0],
    );

    // As files from before version 1.39 have it.
    let old = [("in", numbers(&[1.0, 2.0, 3.0])), ("channels", text("bg1"))];
    let network = Network {
        nodes: vec![node("ND_swizzle_color3_color3", &old)],
        ..Default::default()
    };
    compare(
        "a swizzle",
        &follow(&network, 0, "", &World::default()),
        &[3.0, 2.0, 1.0],
    );
}

#[test]
fn ramps_and_splits() {
    let ramp = [
        ("valuel", &[1.0][..]),
        ("valuer", &[3.0]),
        ("texcoord", &[0.25, 0.9]),
    ];
    check("ND_ramplr_float", &ramp, &[1.5]);
    let ramp = [
        ("valuet", &[1.0][..]),
        ("valueb", &[3.0]),
        ("texcoord", &[0.9, 0.25]),
    ];
    check("ND_ramptb_float", &ramp, &[2.5]);
    let split = |place: &'static [f32]| {
        [
            ("valuel", &[1.0][..]),
            ("valuer", &[3.0]),
            ("center", &[0.4]),
            ("texcoord", place),
        ]
    };
    check("ND_splitlr_float", &split(&[0.3, 0.9]), &[1.0]);
    check("ND_splitlr_float", &split(&[0.4, 0.0]), &[3.0]);
    let split = [
        ("valuet", &[1.0][..]),
        ("valueb", &[3.0]),
        ("texcoord", &[0.0, 0.7]),
    ];
    check("ND_splittb_float", &split, &[1.0]);
    let place = [
        ("texcoord", &[0.5, 0.25][..]),
        ("scale", &[2.0, 1.0]),
        ("offset", &[0.25, 0.0]),
    ];
    // The offset is taken away.
    check("ND_place2d_vector2", &place, &[0.0, 0.25]);
}

/// The numbers are those of the stand-in for noise in `testing.rs`.
#[test]
fn noise() {
    let place = numbers(&[1.0, 2.0, 3.0]);
    let run = |identifier: &str, inputs: &[(&str, Given)]| {
        let network = Network {
            nodes: vec![node(identifier, inputs)],
            ..Default::default()
        };
        follow(&network, 0, "", &World::default())
    };
    let inputs = [
        ("position", place.clone()),
        ("amplitude", numbers(&[2.0])),
        ("pivot", numbers(&[0.5])),
    ];
    compare(
        "noise3d",
        &run("ND_noise3d_float", &inputs),
        &[2.0 * 14.1205 + 0.5],
    );
    let inputs = [
        ("position", place.clone()),
        ("octaves", numbers(&[5.0])),
        ("lacunarity", numbers(&[3.0])),
        ("diminish", numbers(&[0.7])),
    ];
    compare("fractal3d", &run("ND_fractal3d_float", &inputs), &[14.5307]);

    // Several numbers, and noise in a plane, look a little different.
    let several = run("ND_noise3d_vector2", &[("position", place)]);
    let further = 37.19 + 2.0 * 71.43 + 3.0 * 19.87;
    compare_numbers("noise3d", &several, &[14.1205, 14.1205 + further]);
    let expected = "Its node `ND_noise3d_vector2` makes a pattern of the right kind here, but not the same one.";
    assert_eq!(several.missing, [expected]);
    let flat = run("ND_noise2d_float", &[("texcoord", numbers(&[1.0, 2.0]))]);
    compare_numbers("noise2d", &flat, &[1.305 * 5.1205]);
    assert_eq!(flat.missing.len(), 1);

    for place in [0.2, 17.9, -33.3] {
        let cells = run(
            "ND_cellnoise2d_float",
            &[("texcoord", numbers(&[place, 4.5]))],
        );
        let next = run(
            "ND_cellnoise2d_float",
            &[("texcoord", numbers(&[place + 1.0, 4.5]))],
        );
        let same = run(
            "ND_cellnoise2d_float",
            &[("texcoord", numbers(&[place + 0.05, 4.1]))],
        );
        let number = cells.numbers.clone().unwrap()[0];
        assert!((0.0..=1.0).contains(&number), "{number}");
        assert_eq!(cells.numbers, same.numbers);
        assert_ne!(cells.numbers, next.numbers);
    }
}

/// Where a surface faces up and lies at (1, 2, 3).
fn a_place() -> World {
    World {
        position: vec3(1.0, 2.0, 3.0),
        normal: vec3(0.0, 1.0, 0.0),
        tangent: vec4(1.0, 0.0, 0.0, -1.0),
        named: vec![
            ("st".into(), vec4(0.25, 0.75, 0.0, 1.0)),
            ("st1".into(), vec4(0.5, 0.125, 0.0, 1.0)),
            ("displayColor".into(), vec4(0.1, 0.2, 0.3, 1.0)),
            ("heat".into(), Vec4::splat(0.7)),
        ],
        ..Default::default()
    }
}

/// What one node makes there.
fn at_a_place(identifier: &str, inputs: &[(&str, Given)]) -> Found {
    at(&a_place(), DAffine3::IDENTITY, identifier, inputs)
}

fn at(world: &World, to_ours: DAffine3, identifier: &str, inputs: &[(&str, Given)]) -> Found {
    let network = Network {
        nodes: vec![node(identifier, inputs)],
        ..Default::default()
    };
    follow_in(&network, 0, "", world, to_ours)
}

#[test]
fn what_the_surface_knows() {
    // A file in centimeters whose Z is up.
    let turned = DMat3::from_cols(
        dvec3(1.0, 0.0, 0.0),
        dvec3(0.0, 0.0, -1.0),
        dvec3(0.0, 1.0, 0.0),
    );
    let to_ours = DAffine3::from_mat3(0.01 * turned);
    // The shape is made twice as wide, turned a quarter to the left, and moved to the right.
    let to_file = DAffine3::from_cols(
        dvec3(0.0, 2.0, 0.0),
        dvec3(-1.0, 0.0, 0.0),
        dvec3(0.0, 0.0, 1.0),
        dvec3(10.0, 0.0, 0.0),
    );
    let place = World {
        tangent: vec4(0.6, 0.0, 0.8, -1.0),
        to_world: (to_ours * to_file).as_affine3a(),
        ..a_place()
    };
    let check = |identifier: &str, inputs: &[(&str, Given)], expected: &[f32]| {
        compare(
            identifier,
            &at(&place, to_ours, identifier, inputs),
            expected,
        );
    };
    let world = [("space", text("world"))];
    let object = [("space", text("object"))];
    check("ND_position_vector3", &world, &[8.0, 2.0, 3.0]);
    check("ND_position_vector3", &object, &[1.0, 2.0, 3.0]);
    check("ND_position_vector3", &[], &[1.0, 2.0, 3.0]);
    check("ND_normal_vector3", &world, &[-1.0, 0.0, 0.0]);
    check("ND_normal_vector3", &object, &[0.0, 1.0, 0.0]);
    let (long, wide) = (2.08f32.sqrt(), 2.92f32.sqrt());
    check("ND_tangent_vector3", &world, &[0.0, 1.2 / long, 0.8 / long]);
    check("ND_tangent_vector3", &object, &[0.6, 0.0, 0.8]);
    // Up times along, but this side of the picture is turned around.
    check("ND_bitangent_vector3", &object, &[-0.8, 0.0, 0.6]);
    check(
        "ND_bitangent_vector3",
        &world,
        &[0.0, -1.6 / wide, 0.6 / wide],
    );
    check("ND_texcoord_vector2", &[], &[0.25, 0.75]);
    check(
        "ND_texcoord_vector2",
        &[("index", numbers(&[1.0]))],
        &[0.5, 0.125],
    );
    check("ND_texcoord_vector3", &[], &[0.25, 0.75, 0.0]);
    check("ND_geomcolor_color3", &[], &[0.1, 0.2, 0.3]);
    check("ND_geomcolor_float", &[], &[0.1]);

    let given = |from: &str, to: &str| {
        [
            ("in", numbers(&[3.0, -1.0, 5.0])),
            ("fromspace", text(from)),
            ("tospace", text(to)),
        ]
    };
    let to_world = given("object", "world");
    check("ND_transformpoint_vector3", &to_world, &[11.0, 6.0, 5.0]);
    check("ND_transformvector_vector3", &to_world, &[1.0, 6.0, 5.0]);
    // What stands upright leans less where the shape is wider.
    let length = 28.25f32.sqrt();
    check(
        "ND_transformnormal_vector3",
        &to_world,
        &[1.0 / length, 1.5 / length, 5.0 / length],
    );
    for (from, to) in [("world", "world"), ("model", "object"), ("", "")] {
        check(
            "ND_transformvector_vector3",
            &given(from, to),
            &[3.0, -1.0, 5.0],
        );
    }
    let back = given("world", "object");
    let found = at(&place, to_ours, "ND_transformvector_vector3", &back);
    assert_eq!(
        found.missing,
        [
            "Its node `ND_transformvector_vector3` goes from the world to the space of the shape, which is not supported."
        ]
    );
    compare_numbers("the same", &found, &[3.0, -1.0, 5.0]);
}

#[test]
fn values_of_the_shape_have_a_name() {
    let check = |identifier: &str, inputs: &[(&str, Given)], expected: &[f32]| {
        compare(identifier, &at_a_place(identifier, inputs), expected);
    };
    let heat = ("geomprop", text("heat"));
    check("ND_geompropvalue_float", &[heat], &[0.7]);
    let nothing = ("geomprop", text("nothing"));
    check(
        "ND_geompropvalue_float",
        &[nothing.clone(), ("default", numbers(&[0.3]))],
        &[0.3],
    );
    check("ND_geompropvalue_color3", &[nothing], &[0.0; 3]);
    // USD has nodes of its own for that. Files write the name as a string or as a token.
    let heat = ("varname", text("heat"));
    check("UsdPrimvarReader_float", from_ref(&heat), &[0.7]);
    check(
        "UsdPrimvarReader_float2",
        &[("varname", text("st"))],
        &[0.25, 0.75],
    );
    check(
        "UsdPrimvarReader_float3",
        &[("varname", text("displayColor"))],
        &[0.1, 0.2, 0.3],
    );
    let nothing = [
        ("varname", text("nothing")),
        ("fallback", numbers(&[1.0, 2.0, 3.0])),
    ];
    check("UsdPrimvarReader_float3", &nothing, &[1.0, 2.0, 3.0]);
    check("UsdPrimvarReader_normal", &nothing, &[1.0, 2.0, 3.0]);
    check("ND_UsdPrimvarReader_vector3", &nothing, &[1.0, 2.0, 3.0]);
    let found = at_a_place("UsdPrimvarReader_string", &[heat]);
    assert_eq!(
        found.missing,
        ["Its node `UsdPrimvarReader_string` reads something that is not made of numbers."]
    );
}

#[test]
fn places_on_pictures_can_be_moved() {
    let given = [
        ("in", numbers(&[1.0, 0.5])),
        ("scale", numbers(&[2.0, 4.0])),
        ("rotation", numbers(&[90.0])),
        ("translation", numbers(&[0.5, 0.25])),
    ];
    // Larger, then a quarter turn to the left, then to the side.
    let expected = [-1.5, 2.25];
    let run = |network: &Network, world: &World| follow(network, 0, "", world);
    let network = Network {
        nodes: vec![node("UsdTransform2d", &given)],
        ..Default::default()
    };
    compare("known", &run(&network, &World::default()), &expected);
    let mut network = Network {
        nodes: vec![node("UsdTransform2d", &[])],
        ..Default::default()
    };
    let mut world = World::default();
    for (i, (name, value)) in given.iter().enumerate() {
        let Given::Numbers(value) = value else {
            unreachable!()
        };
        let kind = if value.len() == 1 { "float" } else { "float2" };
        let reader = format!("UsdPrimvarReader_{kind}");
        network.nodes[0]
            .inputs
            .push(((*name).into(), link(i + 1, "result")));
        network
            .nodes
            .push(node(&reader, &[("varname", text(name))]));
        world.named.push((
            (*name).into(),
            vec4(value[0], *value.last().unwrap(), 0.0, 1.0),
        ));
    }
    compare("from the shape", &run(&network, &world), &expected);
}

#[test]
fn normal_maps_lean_the_normal() {
    let map = |numbers_of_map: &[f32], scale: Option<f32>| {
        let mut inputs = vec![("in", numbers(numbers_of_map))];
        inputs.extend(scale.map(|scale| ("scale", numbers(&[scale]))));
        at_a_place("ND_normalmap_float", &inputs)
    };
    let slope = 0.5f32.sqrt();
    compare("upright", &map(&[0.5, 0.5, 1.0], None), &[0.0, 1.0, 0.0]);
    compare("along", &map(&[1.0, 0.5, 1.0], None), &[slope, slope, 0.0]);
    compare("across", &map(&[0.5, 1.0, 1.0], None), &[0.0, slope, slope]);
    let half = 1.25f32.sqrt();
    compare(
        "less",
        &map(&[1.0, 0.5, 1.0], Some(0.5)),
        &[0.5 / half, 1.0 / half, 0.0],
    );
    compare("none", &map(&[0.0, 0.0, 0.0], None), &[0.0, 1.0, 0.0]);

    // Along other axes than those of the surface.
    let axes = [
        ("in", numbers(&[1.0, 0.5, 1.0])),
        ("tangent", numbers(&[0.0, 0.0, 1.0])),
        ("bitangent", numbers(&[0.0, 1.0, 0.0])),
        ("normal", numbers(&[1.0, 0.0, 0.0])),
    ];
    let found = at_a_place("ND_normalmap_float", &axes);
    compare("other axes", &found, &[slope, 0.0, slope]);

    // As it was before version 1.39. Here the shape is turned a quarter to the left.
    let whole = [("in", numbers(&[1.0, 0.5, 0.5])), ("space", text("object"))];
    let turned = World {
        to_world: Affine3A::from_rotation_z(FRAC_PI_2),
        ..a_place()
    };
    let found = at(&turned, DAffine3::IDENTITY, "ND_normalmap", &whole);
    compare("the normal itself", &found, &[0.0, 1.0, 0.0]);
}

/// The tangents are those of the places that the map's own picture is read at.
#[test]
fn normal_maps_know_their_places() {
    let network = Network {
        nodes: vec![
            node("ND_normalmap_float", &[("in", link(1, "out"))]),
            node(
                "ND_image_vector3",
                &[("file", file("color", "")), ("texcoord", link(2, "out"))],
            ),
            node(
                "ND_multiply_vector2FA",
                &[("in1", link(3, "out")), ("in2", numbers(&[2.0]))],
            ),
            node("ND_geompropvalue_vector2", &[("geomprop", text("map2"))]),
        ],
        ..Default::default()
    };
    let world = World {
        normal: vec3(0.0, 1.0, 0.0),
        tangent: vec4(1.0, 0.0, 0.0, 1.0),
        pixel: vec4(0.5, 0.5, 1.0, 1.0),
        ..Default::default()
    };
    let found = follow(&network, 0, "", &world);
    compare("the map", &found, &[0.0, 1.0, 0.0]);
    let mut tangents = found.steps.iter().filter_map(|step| match &step.act {
        Act::Tangent(places) => Some(&**places),
        _ => None,
    });
    assert_eq!(tangents.next(), Some("map2"));
}

#[test]
fn what_cannot_be_shown_has_a_stand_in() {
    let check = |identifier: &str, why: &str, expected: &[f32]| {
        let found = at_a_place(identifier, &[("in", numbers(&[0.5]))]);
        assert_eq!(found.missing, [why]);
        compare_numbers(identifier, &found, expected);
    };
    check(
        "ND_viewdirection_vector3",
        "Its node `ND_viewdirection_vector3` does not know from where it is seen. It looks everywhere as from straight ahead.",
        &[0.0, -1.0, 0.0],
    );
    check(
        "ND_facingratio_float",
        "Its node `ND_facingratio_float` does not know from where it is seen. It looks everywhere as from straight ahead.",
        &[1.0],
    );
    check(
        "ND_bump_vector3",
        "Its node `ND_bump_vector3` uses `heighttonormal`, which is not supported.",
        &[0.0, 1.0, 0.0],
    );
    let network = Network {
        nodes: vec![
            node(
                "ND_geompropvalue_float",
                &[("geomprop", text("nothing")), ("default", link(1, "out"))],
            ),
            node("ND_geompropvalue_float", &[("geomprop", text("heat"))]),
        ],
        ..Default::default()
    };
    let found = follow(&network, 0, "", &a_place());
    let what =
        "What to take where a shape has no `nothing` changes from place to place. It is 0 there.";
    assert_eq!(found.missing, [what]);
    assert_eq!(found.numbers, Some(vec![0.0]));
    let found = at_a_place("ND_of_my_own", &[]);
    assert_eq!(found.missing, ["Its node `ND_of_my_own` is not known."]);
    assert_eq!(found.numbers, None);
}

/// Every node of the library that makes numbers does so without a complaint, or is one of
/// those that are known to be missing.
#[test]
fn the_whole_library_is_covered() {
    let mut missing: Vec<(String, String)> = Vec::new();
    let mut count = 0;
    for definition in library().definitions() {
        for output in &definition.outputs {
            if output.kind.count().is_none() {
                continue;
            }
            count += 1;
            let network = Network {
                nodes: vec![node(&definition.name, &[])],
                ..Default::default()
            };
            let world = World {
                normal: vec3(0.0, 1.0, 0.0),
                tangent: Vec4::X,
                ..Default::default()
            };
            let found = follow(&network, 0, &output.name, &world);
            let numbers = found.numbers.as_ref();
            let numbers = numbers.unwrap_or_else(|| panic!("{} makes nothing", definition.name));
            assert_eq!(
                Some(numbers.len()),
                output.kind.count(),
                "{}",
                definition.name
            );
            assert!(numbers.iter().all(|n| n.is_finite()), "{}", definition.name);
            for what in found.missing {
                if !what.contains("makes a pattern of the right kind here") {
                    missing.push((definition.node.clone(), what));
                }
            }
        }
    }
    assert!(count > 600, "{count}");
    missing.sort();
    missing.dedup_by(|a, b| a.0 == b.0);
    let missing: Vec<&str> = missing.iter().map(|(node, _)| &node[..]).collect();
    assert_eq!(
        missing,
        [
            // Only layers of surfaces need these, and those have settings instead.
            "artistic_ior",
            "bump",
            "facingratio",
            "flake2d",
            "flake3d",
            "frame",
            "glossiness_anisotropy",
            "gooch_shade",
            "heighttonormal",
            "hextiledimage",
            "hextilednormalmap",
            "roughness_anisotropy",
            "roughness_dual",
            "standard_surface_to_gltf_pbr",
            "time",
            "viewdirection",
            "worleynoise2d",
            "worleynoise3d",
        ]
    );
}

#[test]
fn nodes_that_wait_for_each_other_are_left_out() {
    let network = Network {
        nodes: vec![
            node("ND_dot_float", &[("in", link(1, "out"))]),
            node(
                "ND_add_float",
                &[("in1", link(2, "out")), ("in2", numbers(&[1.0]))],
            ),
            node(
                "ND_multiply_float",
                &[("in1", link(1, "out")), ("in2", numbers(&[3.0]))],
            ),
        ],
        ..Default::default()
    };
    let found = follow(&network, 0, "", &World::default());
    assert_eq!(
        found.missing,
        ["Some of its nodes wait for each other. They are left out."]
    );
    // What would come in is 0, as the definition has it.
    compare_numbers("a loop", &found, &[1.0]);
}

/// Tests have 2 MB of stack, like all threads except the first one.
#[test]
fn long_chains_do_not_need_too_much_stack() {
    let chain = |identifier: &str, input: &str, length: usize| {
        let mut nodes: Vec<_> = (1..length)
            .map(|next| node(identifier, &[(input, link(next, "out"))]))
            .collect();
        nodes.push(node(
            "ND_geompropvalue_color3",
            &[("geomprop", text("color"))],
        ));
        Network {
            nodes,
            ..Default::default()
        }
    };
    let world = World {
        named: vec![("color".into(), vec4(0.25, 0.5, 0.75, 1.0))],
        ..Default::default()
    };
    // Definitions that are made of other nodes take more than one step down.
    for (identifier, input, length) in [
        ("ND_add_color3", "in1", 200),
        ("ND_invert_color3", "in", 200),
        ("ND_saturate_color3", "in", 60),
        ("ND_overlay_color3", "bg", 25),
    ] {
        let found = follow(&chain(identifier, input, length), 0, "", &world);
        assert_eq!(found.missing, [""; 0], "{identifier}");
        let found = follow(&chain(identifier, input, 5000), 0, "", &world);
        let expected = "Its nodes are too deep. The deepest ones are left out.";
        assert_eq!(found.missing, [expected], "{identifier}");
    }
}

#[test]
fn definitions_have_something_for_all_inputs() {
    for definition in library().definitions() {
        for input in &definition.inputs {
            if input.kind.count().is_some() {
                let nothing = matches!(input.otherwise, Otherwise::Nothing);
                assert!(!nothing, "{} of {}", input.name, definition.name);
            }
        }
    }
}

#[test]
fn hair_pigments_and_roughness() {
    // exp(-1) and exp(-2) transmit 1 and 2 optical depths respectively.
    check(
        "ND_deon_hair_absorption_from_melanin",
        &[
            ("melanin_concentration", &[1. - (-1_f32).exp()]),
            ("melanin_redness", &[0.25]),
            ("eumelanin_color", &[(-1_f32).exp(), 1., 1.]),
            ("pheomelanin_color", &[1., (-2_f32).exp(), 1.]),
        ],
        &[0.75, 0.5, 0.],
    );
    check(
        "ND_chiang_hair_absorption_from_color",
        &[
            ("color", &[1., (-1_f32).exp(), (-2_f32).exp()]),
            ("azimuthal_roughness", &[0.]),
        ],
        &[0., 1. / 5.969_f32.powi(2), 4. / 5.969_f32.powi(2)],
    );
    let graph = Network {
        nodes: vec![node(
            "ND_chiang_hair_roughness",
            &[
                ("longitudinal", numbers(&[1.])),
                ("azimuthal", numbers(&[1.])),
            ],
        )],
        ..Default::default()
    };
    for (name, factor) in [
        ("roughness_R", 1.),
        ("roughness_TT", 0.25),
        ("roughness_TRT", 4.),
    ] {
        let result = follow(&graph, 0, name, &World::default());
        compare(name, &result, &[5.238_f32.powi(2) * factor, 6.831]);
    }
}
