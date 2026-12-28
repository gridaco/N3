//! Whole materials against the settings that a person would write for them.

use std::slice::from_ref;

use glam::{DAffine3, DMat3, Vec3, Vec4, dvec3, vec3, vec4};
use n3_render::{OpenPbr, Setting};

use super::*;
use crate::material::library::library;
use crate::material::network::{Given, Link, Node};
use crate::material::steps::Act;
use crate::material::testing::{Album, World, file, link, make, node, numbers, text};

/// How a material looks at one place, and what is missing.
#[derive(Debug, PartialEq)]
struct Seen {
    settings: OpenPbr,
    normal: Option<Vec3>,
    coat_normal: Option<Vec3>,
    tangent: Option<Vec3>,
    is_unlit: bool,
    missing: Vec<String>,
}

fn network(nodes: Vec<Node>) -> Network {
    let surface = Some(Link {
        node: 0,
        output: "out".into(),
    });
    Network {
        nodes,
        surface,
        ..Default::default()
    }
}

/// A file in centimeters whose Z is up.
fn surroundings() -> Surroundings {
    let turned = DMat3::from_cols(
        dvec3(1.0, 0.0, 0.0),
        dvec3(0.0, 0.0, -1.0),
        dvec3(0.0, 1.0, 0.0),
    );
    Surroundings {
        axes: Axes::new(DAffine3::from_mat3(0.01 * turned)),
        meters: 0.01,
    }
}

fn world() -> World {
    World {
        named: vec![
            ("st".into(), vec4(0.3, 0.6, 0.0, 1.0)),
            ("dirt".into(), Vec4::splat(0.25)),
            ("paint".into(), vec4(0.1, 0.2, 0.3, 1.0)),
        ],
        normal: Vec3::Y,
        tangent: vec4(1.0, 0.0, 0.0, 1.0),
        pixel: vec4(1.0, 0.5, 0.75, 0.4),
        ..Default::default()
    }
}

fn see(network: &Network) -> Seen {
    let (look, missing) = look(network, library(), &mut Album::default(), &surroundings());
    let look = look.expect("the surface is known");
    let made = make(&look.steps, &world());
    let mut seen = Seen {
        settings: look.settings,
        normal: None,
        coat_normal: None,
        tangent: None,
        is_unlit: look.is_unlit,
        missing,
    };
    for (setting, wire) in look.made {
        let value = made[wire.0 as usize];
        if put(&mut seen.settings, setting, value) {
            continue;
        }
        let direction = Some(value.truncate());
        match setting {
            Setting::Normal => seen.normal = direction,
            Setting::CoatNormal => seen.coat_normal = direction,
            _ => seen.tangent = direction,
        }
    }
    seen
}

fn one(identifier: &str, inputs: &[(&str, Given)]) -> Seen {
    see(&network(vec![node(identifier, inputs)]))
}

#[track_caller]
fn check(seen: &Seen, expected: OpenPbr) {
    assert_eq!(seen.missing, [""; 0]);
    assert_close(&seen.settings, &expected);
}

/// The numbers one by one, because some of them were worked out.
#[track_caller]
fn assert_close(settings: &OpenPbr, expected: &OpenPbr) {
    let [a, b] = [settings, expected].map(|settings| format!("{settings:#?}"));
    for (a, b) in a.lines().zip(b.lines()) {
        let number = |line: &str| {
            let line = line.trim_end_matches(',');
            line.rsplit([' ', '('])
                .next()
                .and_then(|number| number.parse::<f32>().ok())
        };
        let same = match (number(a), number(b)) {
            (Some(a), Some(b)) => (a - b).abs() <= 1e-5 * b.abs().max(1.0),
            _ => a == b,
        };
        assert!(same, "{a} instead of {b} in {settings:#?}");
    }
}

const PREVIEW: &str = "UsdPreviewSurface";
const OPEN_PBR: &str = "ND_open_pbr_surface_surfaceshader";
const STANDARD: &str = "ND_standard_surface_surfaceshader";

/// UsdPreviewSurface as it is without any setting: a dark gray plastic.
fn plastic() -> OpenPbr {
    OpenPbr {
        base_color: Vec3::splat(0.18),
        specular_roughness: 0.5,
        ..Default::default()
    }
}

#[test]
fn a_surface_without_settings_has_those_of_its_definition() {
    check(&one(PREVIEW, &[]), plastic());
    check(&one("ND_UsdPreviewSurface_surfaceshader", &[]), plastic());
    check(&one(OPEN_PBR, &[]), OpenPbr::default());
    let standard = OpenPbr {
        specular_roughness: 0.2,
        ..Default::default()
    };
    check(&one(STANDARD, &[]), standard);
    let first = OpenPbr {
        base_weight: 0.8,
        base_color: Vec3::ONE,
        ..standard
    };
    check(&one("ND_standard_surface_surfaceshader_100", &[]), first);
}

#[test]
fn a_varnished_metal_in_usd() {
    let given = [
        ("diffuseColor", numbers(&[1.0, 0.7, 0.3])),
        ("metallic", numbers(&[1.0])),
        ("roughness", numbers(&[0.2])),
        ("clearcoat", numbers(&[0.5])),
        ("clearcoatRoughness", numbers(&[0.1])),
        ("ior", numbers(&[1.6])),
        ("occlusion", numbers(&[0.0])),
        ("emissiveColor", numbers(&[0.0, 2.0, 0.0])),
    ];
    let expected = OpenPbr {
        base_color: vec3(1.0, 0.7, 0.3),
        base_metalness: 1.0,
        specular_color: vec3(1.0, 0.878399, 0.618523),
        specular_roughness: 0.2,
        // It shines out of a coat as it does out of air.
        specular_ior: 1.6 * 1.3,
        coat_weight: 0.5,
        coat_roughness: 0.1,
        coat_ior: 1.6,
        coat_darkening: 0.0,
        emission_luminance: 1.0,
        emission_color: vec3(0.0, 2.0, 0.0),
        ..Default::default()
    };
    check(&one(PREVIEW, &given), expected);
    check(&one("ND_UsdPreviewSurface_surfaceshader", &given), expected);
}

/// What bends light like air has no shine, but metal needs no index of refraction for its own.
#[test]
fn metal_shines_whatever_its_refraction() {
    let with = |metallic: f32| {
        let given = [("metallic", numbers(&[metallic])), ("ior", numbers(&[1.0]))];
        one(PREVIEW, &given)
    };
    let expected = |metallic: f32, weight: f32| OpenPbr {
        base_metalness: metallic,
        specular_color: Vec3::splat(1.0 - 0.498379 * metallic),
        specular_weight: weight,
        specular_ior: 1.0,
        ..plastic()
    };
    check(&with(0.0), expected(0.0, 0.0));
    check(&with(0.5), expected(0.5, 1.0));
    check(&with(1.0), expected(1.0, 1.0));
}

/// The same light comes back from every angle, as USD has it. OpenPBR's metal cannot do that,
/// but it can come close.
#[test]
fn metal_in_usd_has_no_white_edge() {
    for albedo in [0.18, 0.5, 0.9, 1.0] {
        let given = [
            ("diffuseColor", numbers(&[albedo; 3])),
            ("metallic", numbers(&[1.0])),
        ];
        let tint = one(PREVIEW, &given).settings.specular_color.x;
        // What OpenPBR's metal reflects at an angle with this cosine, by its definition.
        let usual = |cos: f32| albedo + (1.0 - albedo) * (1.0 - cos).powi(5);
        let shape = |cos: f32| cos * (1.0 - cos).powi(6);
        let at_82 = 1.0 / 7.0;
        let less = usual(at_82) * (1.0 - tint) / shape(at_82);
        let reflected = |cos: f32| usual(cos) - less * shape(cos);

        let steps = 1000;
        let cosines = (0..steps).map(|i| (i as f32 + 0.5) / steps as f32);
        let mean = cosines.map(|cos| 2.0 * cos * reflected(cos)).sum::<f32>() / steps as f32;
        assert!((mean - albedo).abs() < 1e-3, "{albedo}: {mean}");
        for degrees in 0..=80 {
            let found = reflected((degrees as f32).to_radians().cos());
            assert!(
                (found - albedo).abs() < 0.05,
                "{albedo} at {degrees} degrees: {found}"
            );
        }
    }
}

#[test]
fn a_shine_of_its_own_color() {
    let with = |color: &[f32]| {
        let given = [
            ("useSpecularWorkflow", numbers(&[1.0])),
            ("specularColor", numbers(color)),
            // Means nothing here.
            ("metallic", numbers(&[1.0])),
            ("ior", numbers(&[1.8])),
        ];
        one(PREVIEW, &given)
    };
    // Four times as much light as usual comes back head-on, and half as much blue.
    let expected = OpenPbr {
        specular_weight: 4.0,
        specular_color: vec3(1.0, 1.0, 0.5),
        ..plastic()
    };
    check(&with(&[0.16, 0.16, 0.08]), expected);
    let matte = OpenPbr {
        specular_weight: 0.0,
        specular_color: Vec3::ZERO,
        ..plastic()
    };
    check(&with(&[0.0; 3]), matte);
    // The same from the shape.
    let nodes = vec![
        node(
            PREVIEW,
            &[
                ("useSpecularWorkflow", numbers(&[1.0])),
                ("specularColor", link(1, "result")),
            ],
        ),
        node("UsdPrimvarReader_float3", &[("varname", text("paint"))]),
    ];
    let expected = OpenPbr {
        specular_weight: 0.3 / 0.04,
        specular_color: vec3(1.0 / 3.0, 2.0 / 3.0, 1.0),
        ..plastic()
    };
    check(&see(&network(nodes)), expected);
}

#[test]
fn see_through_parts_in_usd() {
    let shine = "Where it is see-through its shine and its glow fade as well. USD keeps them.";
    let with = |inputs: &[(&str, Given)]| {
        let seen = one(PREVIEW, inputs);
        (seen.settings.geometry_opacity, !seen.missing.is_empty())
    };
    let opacity = ("opacity", numbers(&[0.4]));
    assert_eq!(one(PREVIEW, from_ref(&opacity)).missing, [shine]);
    assert_eq!(with(from_ref(&opacity)), (0.4, true));
    let mode = |mode| [opacity.clone(), ("opacityMode", mode)];
    assert_eq!(with(&mode(text("transparent"))), (0.4, true));
    assert_eq!(with(&mode(text("presence"))), (0.4, false));
    // MaterialX counts them.
    assert_eq!(with(&mode(numbers(&[0.0]))), (0.4, true));
    assert_eq!(with(&mode(numbers(&[1.0]))), (0.4, false));
    // Nothing is lost without any shine.
    assert_eq!(
        with(&[opacity.clone(), ("ior", numbers(&[1.0]))]),
        (0.4, false)
    );
    // Cut out, whatever the mode is.
    let cut = |threshold: f32| [opacity.clone(), ("opacityThreshold", numbers(&[threshold]))];
    assert_eq!(with(&cut(0.0)), (0.4, true));
    assert_eq!(with(&cut(0.3)), (1.0, false));
    assert_eq!(with(&cut(0.4)), (1.0, false));
    assert_eq!(with(&cut(0.5)), (0.0, false));
    // A picture's alpha of 0.4.
    let leaf = |threshold: f32| {
        see(&network(vec![
            node(
                PREVIEW,
                &[
                    ("opacity", link(1, "a")),
                    ("opacityThreshold", numbers(&[threshold])),
                ],
            ),
            node("UsdUVTexture", &[("file", file("color alpha", ""))]),
        ]))
    };
    assert_eq!(leaf(0.3).settings.geometry_opacity, 1.0);
    assert_eq!(leaf(0.5).settings.geometry_opacity, 0.0);
    assert_eq!(leaf(0.0).settings.geometry_opacity, 0.4);
    assert_eq!(leaf(0.0).missing, [shine]);
}

/// The most common material there is: a picture for each setting.
#[test]
fn pictures_for_everything_in_usd() {
    let picture = |output| ("file", file("color alpha", output));
    let place = ("st", link(1, "result"));
    let nodes = vec![
        node(
            PREVIEW,
            &[
                ("diffuseColor", link(2, "rgb")),
                ("roughness", link(3, "g")),
                ("metallic", link(3, "b")),
                ("normal", link(4, "rgb")),
                ("clearcoat", numbers(&[1.0])),
            ],
        ),
        node("UsdPrimvarReader_float2", &[("varname", text("UVMap"))]),
        node("UsdUVTexture", &[picture("auto"), place.clone()]),
        node("UsdUVTexture", &[picture("raw"), place.clone()]),
        node(
            "UsdUVTexture",
            &[
                picture("raw"),
                place,
                ("scale", numbers(&[2.0, 2.0, 2.0, 1.0])),
                ("bias", numbers(&[-1.0, -1.0, -1.0, 0.0])),
            ],
        ),
    ];
    let network = network(nodes);
    let seen = see(&network);
    let expected = OpenPbr {
        base_color: vec3(1.0, 0.5, 0.75),
        base_metalness: 0.75,
        specular_color: vec3(1.0, 0.825665, 0.926358),
        specular_roughness: 0.5,
        specular_ior: 1.5 * 1.5,
        coat_weight: 1.0,
        coat_roughness: 0.01,
        coat_ior: 1.5,
        coat_darkening: 0.0,
        ..Default::default()
    };
    check(&seen, expected);
    // Leans along the picture, and stays halfway upright.
    let leaning = vec3(1.0, 0.5, 0.0).normalize();
    for normal in [seen.normal, seen.coat_normal] {
        assert!(normal.unwrap().distance(leaning) < 1e-6, "{normal:?}");
    }
    let (look, _) = look(&network, library(), &mut Album::default(), &surroundings());
    let steps = look.unwrap().steps;
    let count = |is: fn(&Act) -> bool| steps.iter().filter(|step| is(&step.act)).count();
    assert_eq!(
        count(|act| matches!(act, Act::Picture { .. })),
        1,
        "it is the same picture"
    );
    assert_eq!(
        count(|act| matches!(act, Act::Tangent(places) if &**places == "UVMap")),
        1
    );
    // The other ones: the place, two numbers of the picture, the way it leans, the normal, and
    // five for the edge of the metal.
    assert_eq!(steps.len(), 12, "{steps:#?}");
}

/// Lengths are in centimeters in this file.
#[test]
fn open_pbr_has_the_same_settings() {
    let given = [
        ("base_weight", numbers(&[0.9])),
        ("base_color", numbers(&[0.1, 0.2, 0.3])),
        ("base_diffuse_roughness", numbers(&[0.11])),
        ("base_metalness", numbers(&[0.12])),
        ("specular_weight", numbers(&[0.13])),
        ("specular_color", numbers(&[0.4, 0.5, 0.6])),
        ("specular_roughness", numbers(&[0.14])),
        ("specular_ior", numbers(&[1.15])),
        ("specular_roughness_anisotropy", numbers(&[0.16])),
        ("transmission_weight", numbers(&[0.17])),
        ("transmission_color", numbers(&[0.7, 0.8, 0.9])),
        ("transmission_depth", numbers(&[18.0])),
        ("transmission_scatter", numbers(&[0.11, 0.12, 0.13])),
        ("transmission_scatter_anisotropy", numbers(&[0.19])),
        ("transmission_dispersion_scale", numbers(&[0.2])),
        ("transmission_dispersion_abbe_number", numbers(&[21.0])),
        ("subsurface_weight", numbers(&[0.22])),
        ("subsurface_color", numbers(&[0.14, 0.15, 0.16])),
        ("subsurface_radius", numbers(&[2.3])),
        ("subsurface_radius_scale", numbers(&[0.17, 0.18, 0.19])),
        ("subsurface_scatter_anisotropy", numbers(&[0.24])),
        ("fuzz_weight", numbers(&[0.25])),
        ("fuzz_color", numbers(&[0.21, 0.22, 0.23])),
        ("fuzz_roughness", numbers(&[0.26])),
        ("coat_weight", numbers(&[0.27])),
        ("coat_color", numbers(&[0.24, 0.25, 0.26])),
        ("coat_roughness", numbers(&[0.28])),
        ("coat_roughness_anisotropy", numbers(&[0.29])),
        ("coat_ior", numbers(&[1.3])),
        ("coat_darkening", numbers(&[0.31])),
        ("thin_film_weight", numbers(&[0.32])),
        ("thin_film_thickness", numbers(&[0.33])),
        ("thin_film_ior", numbers(&[1.34])),
        ("emission_luminance", numbers(&[35.0])),
        ("emission_color", numbers(&[0.27, 0.28, 0.29])),
        ("geometry_opacity", numbers(&[0.36])),
        ("geometry_thin_walled", numbers(&[1.0])),
        ("geometry_normal", numbers(&[1.0, 0.0, 0.0])),
        ("geometry_coat_normal", numbers(&[0.0, 1.0, 0.0])),
        ("geometry_tangent", numbers(&[0.0, 0.0, 1.0])),
    ];
    let expected = OpenPbr {
        base_weight: 0.9,
        base_color: vec3(0.1, 0.2, 0.3),
        base_diffuse_roughness: 0.11,
        base_metalness: 0.12,
        specular_weight: 0.13,
        specular_color: vec3(0.4, 0.5, 0.6),
        specular_roughness: 0.14,
        specular_roughness_anisotropy: 0.16,
        specular_ior: 1.15,
        transmission_weight: 0.17,
        transmission_color: vec3(0.7, 0.8, 0.9),
        transmission_depth: 0.18,
        transmission_scatter: vec3(0.11, 0.12, 0.13),
        transmission_scatter_anisotropy: 0.19,
        transmission_dispersion_scale: 0.2,
        transmission_dispersion_abbe_number: 21.0,
        subsurface_weight: 0.22,
        subsurface_color: vec3(0.14, 0.15, 0.16),
        subsurface_radius: 0.023,
        subsurface_radius_scale: vec3(0.17, 0.18, 0.19),
        subsurface_scatter_anisotropy: 0.24,
        fuzz_weight: 0.25,
        fuzz_color: vec3(0.21, 0.22, 0.23),
        fuzz_roughness: 0.26,
        coat_weight: 0.27,
        coat_color: vec3(0.24, 0.25, 0.26),
        coat_roughness: 0.28,
        coat_roughness_anisotropy: 0.29,
        coat_ior: 1.3,
        coat_darkening: 0.31,
        thin_film_weight: 0.32,
        thin_film_thickness: 0.33,
        thin_film_ior: 1.34,
        emission_luminance: 35.0,
        emission_color: vec3(0.27, 0.28, 0.29),
        geometry_opacity: 0.36,
        geometry_thin_walled: true,
    };
    let seen = one(OPEN_PBR, &given);
    check(&seen, expected);
    // Y of the file points away from us, and its Z up.
    assert_eq!(seen.normal, Some(Vec3::X));
    assert_eq!(seen.coat_normal, Some(Vec3::NEG_Z));
    assert_eq!(seen.tangent, Some(Vec3::Y));
}

#[test]
fn a_car_in_standard_surface() {
    let given = [
        ("base", numbers(&[0.5])),
        ("base_color", numbers(&[0.25, 0.04, 0.01])),
        ("specular", numbers(&[0.6])),
        ("specular_color", numbers(&[0.0, 0.0, 0.0])),
        ("specular_roughness", numbers(&[0.4])),
        ("specular_IOR", numbers(&[1.4])),
        ("coat", numbers(&[0.5])),
        ("coat_color", numbers(&[1.0, 0.5, 0.5])),
        ("coat_roughness", numbers(&[0.2])),
        ("coat_IOR", numbers(&[1.6])),
        ("coat_affect_color", numbers(&[1.0])),
        ("coat_affect_roughness", numbers(&[1.0])),
        ("subsurface", numbers(&[0.3])),
        ("subsurface_color", numbers(&[0.36, 0.09, 0.04])),
        ("sheen", numbers(&[0.1])),
        ("sheen_roughness", numbers(&[0.3])),
        ("opacity", numbers(&[1.0, 0.0, 0.0])),
        ("thin_film_thickness", numbers(&[250.0])),
        ("emission", numbers(&[3.0])),
    ];
    let expected = OpenPbr {
        base_weight: 0.5,
        // To the power of 1.5, because half of the coat is there.
        base_color: vec3(0.125, 0.008, 0.001),
        specular_weight: 0.6,
        specular_color: Vec3::ZERO,
        // A tenth of the way to 1.
        specular_roughness: 0.46,
        // It shines out of a coat as it does out of air.
        specular_ior: 1.4 * 1.3,
        coat_weight: 0.5,
        coat_color: vec3(1.0, 0.5, 0.5),
        coat_roughness: 0.2,
        coat_ior: 1.6,
        coat_darkening: 0.0,
        subsurface_weight: 0.3,
        subsurface_color: vec3(0.216, 0.027, 0.008),
        // One centimeter.
        subsurface_radius: 0.01,
        subsurface_radius_scale: Vec3::ONE,
        fuzz_weight: 0.1,
        // To the power of 0.4, which makes OpenPBR's cloth look like that of Standard Surface.
        fuzz_roughness: 0.617801,
        thin_film_weight: 1.0,
        thin_film_thickness: 0.25,
        thin_film_ior: 1.5,
        emission_luminance: 3.0,
        geometry_opacity: 0.2722287,
        ..Default::default()
    };
    check(&one(STANDARD, &given), expected);
}

#[test]
fn metal_glass_and_skin_in_standard_surface() {
    let metal = [
        ("metalness", numbers(&[1.0])),
        ("specular", numbers(&[0.5])),
        ("base_color", numbers(&[0.9, 0.6, 0.2])),
        ("coat", numbers(&[1.0])),
        ("coat_roughness", numbers(&[0.0])),
        ("coat_affect_color", numbers(&[1.0])),
        ("specular_anisotropy", numbers(&[0.5])),
        ("specular_rotation", numbers(&[0.25])),
    ];
    let expected = OpenPbr {
        base_color: vec3(0.9, 0.6, 0.2),
        base_metalness: 1.0,
        specular_roughness: 0.2,
        specular_roughness_anisotropy: 0.5,
        specular_ior: 1.5 * 1.5,
        coat_weight: 1.0,
        coat_ior: 1.5,
        coat_darkening: 0.0,
        ..Default::default()
    };
    let seen = one(STANDARD, &metal);
    check(&seen, expected);
    // A quarter of a turn, clockwise when seen from above.
    let tangent = seen.tangent.unwrap();
    assert!(tangent.distance(Vec3::Z) < 1e-6, "{tangent}");
    // The same when only its coat is brushed.
    let coat = [
        ("coat", numbers(&[1.0])),
        ("coat_anisotropy", numbers(&[0.5])),
        ("coat_rotation", numbers(&[0.25])),
    ];
    let tangent = one(STANDARD, &coat).tangent.unwrap();
    assert!(tangent.distance(Vec3::Z) < 1e-6, "{tangent}");

    let glass = [
        ("transmission", numbers(&[1.0])),
        ("transmission_color", numbers(&[0.5, 0.6, 0.7])),
        ("transmission_depth", numbers(&[3.0])),
        ("transmission_dispersion", numbers(&[40.0])),
        ("coat", numbers(&[1.0])),
        ("thin_walled", numbers(&[1.0])),
    ];
    let expected = OpenPbr {
        specular_roughness: 0.2,
        transmission_weight: 1.0,
        transmission_color: vec3(0.5, 0.6, 0.7),
        transmission_depth: 0.03,
        transmission_dispersion_scale: 1.0,
        transmission_dispersion_abbe_number: 40.0,
        coat_weight: 1.0,
        coat_roughness: 0.1,
        coat_ior: 1.5,
        coat_darkening: 0.0,
        geometry_thin_walled: true,
        ..Default::default()
    };
    check(&one(STANDARD, &glass), expected);

    let skin = [
        ("subsurface", numbers(&[0.3])),
        ("subsurface_color", numbers(&[0.8, 0.5, 0.4])),
        ("subsurface_radius", numbers(&[1.0, 0.4, 0.2])),
        ("subsurface_scale", numbers(&[2.0])),
        ("subsurface_anisotropy", numbers(&[0.7])),
    ];
    let expected = OpenPbr {
        specular_roughness: 0.2,
        subsurface_weight: 0.3,
        subsurface_color: vec3(0.8, 0.5, 0.4),
        subsurface_radius: 0.02,
        subsurface_radius_scale: vec3(1.0, 0.4, 0.2),
        subsurface_scatter_anisotropy: 0.7,
        ..Default::default()
    };
    check(&one(STANDARD, &skin), expected);
}

#[test]
fn a_surface_that_only_shines() {
    let given = [
        ("emission", numbers(&[2.0])),
        ("emission_color", numbers(&[0.1, 0.2, 0.3])),
        ("opacity", numbers(&[0.5])),
    ];
    let expected = OpenPbr {
        base_weight: 0.0,
        specular_weight: 0.0,
        emission_luminance: 2.0,
        emission_color: vec3(0.1, 0.2, 0.3),
        geometry_opacity: 0.5,
        ..Default::default()
    };
    let seen = one("ND_surface_unlit", &given);
    check(&seen, expected);
    assert!(seen.is_unlit);
    // Others light what is around them, also when they do nothing else.
    let glowing = [
        ("base_weight", numbers(&[0.0])),
        ("emission_luminance", numbers(&[2.0])),
    ];
    assert!(!one(OPEN_PBR, &glowing).is_unlit);
    let seen = one("ND_surface_unlit", &[("transmission", numbers(&[0.5]))]);
    assert_eq!(
        seen.missing,
        ["The light that its unlit surface lets through is left out."]
    );
}

/// Changes one setting after the other, and looks whether anything becomes different. What is
/// left out has to be listed.
#[test]
fn no_setting_is_forgotten() {
    for identifier in [
        OPEN_PBR,
        STANDARD,
        "ND_UsdPreviewSurface_surfaceshader",
        "ND_surface_unlit",
    ] {
        let definition = library().definition(identifier).unwrap();
        // With a bit of every layer, so that all of them count.
        let mut names: Vec<_> = definition.inputs.iter().collect();
        names.extend(
            library()
                .definition("ND_standard_surface_surfaceshader_100")
                .unwrap()
                .inputs
                .iter(),
        );
        let names: Vec<_> = names
            .into_iter()
            .filter(|input| definition.input(&input.name).is_some())
            .collect();
        let value = |kind: Kind, [a, b, c]: [f32; 3]| match kind {
            Kind::Integer | Kind::Boolean => numbers(&[f32::from(a > 0.5)]),
            kind => numbers(&[a, b, c][..kind.count().unwrap()]),
        };
        let given: Vec<(&str, Given)> = names
            .iter()
            .filter(|input| input.kind != Kind::Boolean && input.kind != Kind::Integer)
            .map(|input| (&input.name[..], value(input.kind, [0.4, 0.3, 0.2])))
            .collect();
        let before = one(identifier, &given);
        for input in names {
            let mut given = given.clone();
            given.retain(|(name, _)| *name != input.name);
            // Below the threshold.
            let other = if input.name == "opacity" {
                [0.1; 3]
            } else {
                [0.7, 0.2, 0.6]
            };
            given.push((&input.name, value(input.kind, other)));
            let after = one(identifier, &given);
            // Occlusion is only for programs that do not follow light, and USD's own shine
            // counts only when it is asked for.
            let is_known = match &input.name[..] {
                "occlusion" | "specularColor" => true,
                // Means nothing beside a threshold.
                "opacityMode" => true,
                // Nobody has connected it.
                "displacement" => true,
                // These are listed whatever they are.
                "geometry_coat_tangent" | "transmission_extra_roughness" => {
                    !after.missing.is_empty()
                }
                "transmission" | "transmission_color" => !after.missing.is_empty(),
                _ => false,
            };
            assert!(
                is_known || after != before,
                "{} of {identifier}",
                input.name
            );
        }
    }
}

#[test]
fn whatever_else_a_material_has_is_listed() {
    let mut network = network(vec![node(PREVIEW, &[]), node(PREVIEW, &[])]);
    let other = Some(Link {
        node: 1,
        output: "out".into(),
    });
    let bumps = "Its bumps that move the surface itself are left out.";
    network.displacement = other.clone();
    for (identifier, height, missing) in [
        ("ND_displacement_float", &[0.0][..], None),
        ("ND_displacement_float", &[0.5], Some(bumps)),
        ("ND_displacement_vector3", &[0.0; 3], None),
        ("ND_displacement_vector3", &[0.0, 0.0, 0.5], Some(bumps)),
        // USD's surface can have them as well.
        (PREVIEW, &[], None),
        (PREVIEW, &[0.5], Some(bumps)),
        // This node is not known, and could do anything.
        ("Waves", &[], Some(bumps)),
    ] {
        let inputs = [("displacement", numbers(height))];
        let inputs = if height.is_empty() { &[] } else { &inputs[..] };
        network.nodes[1] = node(identifier, inputs);
        let found = see(&network).missing;
        assert_eq!(found, Vec::from_iter(missing), "{identifier} {height:?}");
    }
    network.displacement = None;
    network.volume = other;
    assert_eq!(
        see(&network).missing,
        ["What fills the inside of its shapes, such as fog, is left out."]
    );
}

#[test]
fn a_copy_can_bring_what_its_shape_does_not_have() {
    let network = network(vec![
        node(
            PREVIEW,
            &[
                ("roughness", link(1, "result")),
                ("metallic", link(2, "result")),
            ],
        ),
        node(
            "UsdPrimvarReader_float",
            &[("varname", text("wear")), ("fallback", numbers(&[0.5]))],
        ),
        node("UsdPrimvarReader_float", &[("varname", text("gold"))]),
    ]);
    let (look, _) = look(&network, library(), &mut Album::default(), &surroundings());
    let mut look = look.unwrap();
    let brought = [("wear", 0.25), ("nobody asks", 1.0)];
    let brought = brought.map(|(name, value)| (name.into(), Vec4::splat(value)));
    let other = look.with(&brought);
    let wear = |otherwise| Act::Named {
        name: "wear".into(),
        count: 1,
        otherwise: Vec4::splat(otherwise),
    };
    let mut steps = look.steps.iter_mut();
    let step = steps.find(|step| step.act == wear(0.5));
    step.unwrap().act = wear(0.25);
    assert_eq!(look, other, "nothing else is different");
}

#[test]
fn unknown_surfaces_have_no_look() {
    let network = network(vec![node("ND_surface", &[])]);
    let (look, missing) = look(&network, library(), &mut Album::default(), &surroundings());
    assert_eq!(look, None);
    assert_eq!(
        missing,
        ["Its node `ND_surface` is not a surface that can be shown."]
    );
}

/// Tests have 2 MB of stack, like all threads except the first one.
#[test]
fn a_surface_that_waits_for_itself_is_still_shown() {
    for (identifier, input) in [
        ("ND_standard_surface_surfaceshader", "base_color"),
        ("ND_open_pbr_surface_surfaceshader", "base_color"),
        ("ND_surface_unlit", "emission_color"),
        ("UsdPreviewSurface", "diffuseColor"),
    ] {
        let itself = network(vec![node(identifier, &[(input, link(0, "out"))])]);
        let (look, missing) = look(&itself, library(), &mut Album::default(), &surroundings());
        assert!(look.is_some(), "{identifier}: {missing:?}");
        assert_eq!(missing.len(), 1, "{identifier}: {missing:?}");
    }
}

#[test]
fn a_hole_in_an_unsupported_surface_still_lets_the_light_through() {
    // A window in Blender's Classroom export. Its scattering and emission
    // cannot contribute where the surface has no coverage at all.
    let portal = |opacity| {
        network(vec![
            node(
                "ND_surface",
                &[
                    ("bsdf", link(1, "out")),
                    ("edf", link(2, "out")),
                    ("opacity", numbers(&[opacity])),
                ],
            ),
            node("ND_multiply_bsdfF", &[]),
            node("ND_multiply_edfF", &[]),
        ])
    };
    let hole = see(&portal(0.0));
    assert_eq!(hole.settings.geometry_opacity, 0.0);
    assert_eq!(hole.settings.emission_luminance, 0.0);
    assert!(hole.missing.is_empty());
    let covered = portal(0.001);
    let (answer, notes) = look(&covered, library(), &mut Album::default(), &surroundings());
    assert!(answer.is_none());
    assert!(notes.iter().any(|n| n.contains("ND_surface")));
}

#[test]
fn a_surface_can_reflect_diffuse_light_and_emit_its_own() {
    let paint = network(vec![
        node(
            "ND_surface",
            &[
                ("bsdf", link(1, "out")),
                ("edf", link(2, "out")),
                ("opacity", numbers(&[0.75])),
            ],
        ),
        node(
            "ND_oren_nayar_diffuse_bsdf",
            &[
                ("color", link(3, "out")),
                ("weight", numbers(&[0.5])),
                ("roughness", numbers(&[0.])),
            ],
        ),
        node("ND_uniform_edf", &[("color", numbers(&[2., 1., 0.5]))]),
        node(
            "ND_constant_color3",
            &[("value", numbers(&[0.25, 0.5, 0.75]))],
        ),
    ]);
    let seen = see(&paint);
    assert!(!seen.is_unlit && seen.missing.is_empty());
    let values = seen.settings;
    assert_eq!(values.geometry_opacity, 0.75);
    assert_eq!(values.base_weight, 0.5);
    assert_eq!(values.base_color, vec3(0.25, 0.5, 0.75));
    assert_eq!(values.specular_weight, 0.);
    assert_eq!(
        values.emission_color * values.emission_luminance,
        vec3(2., 1., 0.5)
    );
}

#[test]
fn rough_or_mixed_lobes_keep_the_fallback_instead_of_a_partial_material() {
    for bsdf in [
        node(
            "ND_oren_nayar_diffuse_bsdf",
            &[("roughness", numbers(&[0.25]))],
        ),
        node("ND_mix_bsdf", &[]),
    ] {
        let paint = network(vec![
            node(
                "ND_surface",
                &[("bsdf", link(1, "out")), ("edf", link(2, "out"))],
            ),
            bsdf,
            node("ND_uniform_edf", &[]),
        ]);
        let (answer, notes) = look(&paint, library(), &mut Album::default(), &surroundings());
        assert!(answer.is_none());
        assert!(notes.iter().any(|n| n.contains("ND_surface")));
    }
}

#[test]
fn chiang_hair_keeps_fiber_inputs_and_cutout_opacity() {
    let paint = network(vec![
        node(
            "ND_surface",
            &[("bsdf", link(1, "out")), ("opacity", numbers(&[0.25]))],
        ),
        node(
            "ND_chiang_hair_bsdf",
            &[
                ("absorption_coefficient", link(2, "out")),
                ("ior", numbers(&[1.48])),
                ("roughness_TT", numbers(&[0.2, 0.3])),
                ("tint_R", numbers(&[1., 0.5, 0.])),
                ("cuticle_angle", numbers(&[0.52])),
                ("curve_direction", numbers(&[0., 0., 1.])),
            ],
        ),
        node(
            "ND_constant_vector3",
            &[("value", numbers(&[0.2, 0.4, 0.7]))],
        ),
    ]);
    let (look, notes) = look(&paint, library(), &mut Album::default(), &surroundings());
    assert!(notes.is_empty(), "{notes:?}");
    let look = look.unwrap();
    assert!(look.settings.geometry_thin_walled);
    assert_eq!(look.settings.geometry_opacity, 0.25);
    let values = make(&look.steps, &world());
    let value = |setting| {
        values[look
            .made
            .iter()
            .find(|(key, _)| *key == setting)
            .unwrap()
            .1
            .0 as usize]
    };
    assert_eq!(
        value(Setting::HairAbsorption).truncate(),
        vec3(0.2, 0.4, 0.7)
    );
    assert_eq!(value(Setting::HairIor).x, 1.48);
    assert_eq!(value(Setting::HairTintR).truncate(), vec3(1., 0.5, 0.));
    assert_eq!(value(Setting::HairCuticleAngle).x, 0.52);
    assert_eq!(value(Setting::HairRoughnessTt).to_array()[..2], [0.2, 0.3]);
    assert_eq!(value(Setting::Tangent).truncate().normalize(), Vec3::Y);
}

#[test]
fn subsurface_scattering_on_part_of_a_mesh_still_needs_a_boundary() {
    let needs = |radius| {
        let paint = network(vec![
            node(
                OPEN_PBR,
                &[
                    ("subsurface_weight", link(1, "out")),
                    ("subsurface_radius", numbers(&[radius])),
                ],
            ),
            node("ND_geompropvalue_float", &[("geomprop", text("heat"))]),
        ]);
        let (answer, notes) = look(&paint, library(), &mut Album::default(), &surroundings());
        assert!(notes.is_empty(), "{notes:?}");
        answer.unwrap().wants().needs_closed_surface
    };
    assert!(needs(1.));
    assert!(!needs(0.));
}

fn layers(paint: &Network) -> (OpenPbr, impl Fn(Setting) -> Vec4 + use<>) {
    let (answer, notes) = look(paint, library(), &mut Album::default(), &surroundings());
    assert!(notes.is_empty(), "{notes:?}");
    let result = answer.unwrap();
    let mut settings = result.settings;
    let values = make(&result.steps, &world());
    let mut extra = Vec::new();
    for (key, wire) in result.made {
        let value = values[wire.0 as usize];
        if !put(&mut settings, key, value) {
            extra.push((key, value));
        }
    }
    (settings, move |key| {
        extra.iter().find(|(setting, _)| *setting == key).unwrap().1
    })
}

#[test]
fn a_leaf_mixes_the_whole_reflecting_stack_with_diffuse_transmission() {
    let normal = numbers(&[0., 0., 1.]);
    let paint = network(vec![
        node(
            "ND_surface",
            &[
                ("bsdf", link(1, "out")),
                ("edf", link(7, "out")),
                ("opacity", numbers(&[0.625])),
            ],
        ),
        node(
            "ND_mix_bsdf",
            &[
                ("bg", link(2, "out")),
                ("fg", link(3, "out")),
                ("mix", link(9, "out")),
            ],
        ),
        node(
            "ND_layer_bsdf",
            &[("base", link(4, "out")), ("top", link(5, "out"))],
        ),
        node(
            "ND_translucent_bsdf",
            &[
                ("color", numbers(&[1., 0.5, 0.])),
                ("weight", numbers(&[0.5])),
                ("normal", normal.clone()),
            ],
        ),
        node(
            "ND_oren_nayar_diffuse_bsdf",
            &[
                ("normal", normal.clone()),
                ("color", numbers(&[0.25, 0.5, 1.])),
            ],
        ),
        node(
            "ND_dielectric_bsdf",
            &[
                ("ior", numbers(&[1.45])),
                ("weight", numbers(&[0.5])),
                ("roughness", link(6, "out")),
                ("normal", normal),
            ],
        ),
        node(
            "ND_roughness_anisotropy",
            &[("roughness", numbers(&[0.375]))],
        ),
        node(
            "ND_multiply_edfF",
            &[("in1", link(8, "out")), ("in2", numbers(&[0.25]))],
        ),
        node("ND_uniform_edf", &[("color", numbers(&[4., 2., 1.]))]),
        node("ND_constant_float", &[("value", numbers(&[0.25]))]),
    ]);
    let (s, extra) = layers(&paint);
    assert_eq!(s.base_color, vec3(0.25, 0.5, 1.));
    assert_eq!(
        (s.specular_weight, s.specular_ior, s.specular_roughness),
        (0.5, 1.45, 0.375)
    );
    assert_eq!(s.emission_color * s.emission_luminance, vec3(1., 0.5, 0.25));
    assert_eq!(s.geometry_opacity, 0.625);
    assert_eq!(extra(Setting::Normal).truncate().normalize(), Vec3::Y);
    assert_eq!(extra(Setting::ScatteringWeight).x, 0.75);
    assert_eq!(
        extra(Setting::DiffuseTransmission).truncate(),
        vec3(0.125, 0.0625, 0.)
    );
}

#[test]
fn adding_does_not_halve_the_lobes_and_a_mask_can_have_a_white_backing() {
    let mut paint = network(vec![
        node("ND_surface", &[("bsdf", link(1, "out"))]),
        node(
            "ND_mix_bsdf",
            &[
                ("bg", link(2, "out")),
                ("fg", link(3, "out")),
                ("mix", numbers(&[0.75])),
            ],
        ),
        node(
            "ND_oren_nayar_diffuse_bsdf",
            &[("color", numbers(&[1.; 3]))],
        ),
        node(
            "ND_add_bsdf",
            &[("in2", link(4, "out")), ("in1", link(5, "out"))],
        ),
        node(
            "ND_subsurface_bsdf",
            &[
                ("radius", numbers(&[5., 2., 1.])),
                ("anisotropy", numbers(&[0.125])),
            ],
        ),
        node("ND_translucent_bsdf", &[("color", numbers(&[0., 0.5, 0.]))]),
    ]);
    let (s, extra) = layers(&paint);
    assert_eq!(
        extra(Setting::DiffuseReflection).truncate(),
        Vec3::splat(0.25)
    );
    assert_eq!(extra(Setting::ScatteringWeight).x, 0.75);
    assert_eq!(
        extra(Setting::DiffuseTransmission).truncate(),
        Vec3::Y * 0.375
    );
    assert_eq!(s.subsurface_weight, 1.);
    assert_eq!(s.subsurface_radius, 0.01);
    assert_eq!(s.subsurface_radius_scale, vec3(5., 2., 1.));
    assert_eq!(s.subsurface_scatter_anisotropy, 0.125);
    paint.nodes[0].inputs[0].1 = link(3, "out");
    let (_, extra) = layers(&paint);
    assert_eq!(
        extra(Setting::DiffuseTransmission).truncate(),
        Vec3::Y * 0.5
    );
}

#[test]
fn a_cycle_a_second_transmission_or_an_active_sheen_declines_the_stack() {
    let mut paint = network(vec![
        node("ND_surface", &[("bsdf", link(1, "out"))]),
        node(
            "ND_mix_bsdf",
            &[
                ("bg", link(2, "out")),
                ("fg", link(3, "out")),
                ("mix", numbers(&[0.5])),
            ],
        ),
        node(
            "ND_layer_bsdf",
            &[("top", link(4, "out")), ("base", link(5, "out"))],
        ),
        node("ND_translucent_bsdf", &[]),
        node("ND_sheen_bsdf", &[("weight", numbers(&[0.]))]),
        node("ND_oren_nayar_diffuse_bsdf", &[]),
    ]);
    assert_eq!(layers(&paint).0.specular_weight, 0.);
    let rejected = |paint: &Network| {
        let (answer, notes) = look(paint, library(), &mut Album::default(), &surroundings());
        assert!(answer.is_none());
        assert!(notes.iter().any(|s| s.contains("ND_mix_bsdf")), "{notes:?}");
    };
    paint.nodes[4].inputs[0].1 = numbers(&[0.1]);
    rejected(&paint);
    paint.nodes[2] = node(
        "ND_add_bsdf",
        &[("in1", link(5, "out")), ("in2", link(3, "out"))],
    );
    rejected(&paint);
    paint.nodes[2] = node("ND_layer_bsdf", &[("base", link(2, "out"))]);
    rejected(&paint);
}
