//! Coats and skins, and normals that lean.

use std::f32::consts::PI;

use super::floor::floor;
use super::lights::unseen;
use super::materials::{add, made_of};
use super::*;
use crate::{Light, LightForm, OpenPbr, Setting, Step};

/// A direction above the floor. It leans towards +Z, where the camera is, by so many degrees.
/// More than a right angle is below the floor.
fn leaning(degrees: f32) -> Vec3 {
    let (sine, cosine) = degrees.to_radians().sin_cos();
    vec3(0.0, cosine, sine)
}

/// How bright the middle of a floor looks on average, to a camera at this angle.
fn seen_from(degrees: f32, renderer: &mut Renderer, scene: &mut Scene, samples: u32) -> Vec3 {
    let shot = Shot {
        eye: 5.0 * leaning(degrees).as_dvec3(),
        target: DVec3::ZERO,
        half_width: 0.02,
        size: uvec2(16, 16),
    };
    let (colors, _) = shot.draw(renderer, scene, 4, samples);
    colors.iter().sum::<Vec3>() / colors.len() as f32
}

/// A floor and a sky that is evenly white.
fn white_scene(renderer: &Renderer, material: Material) -> Scene {
    let mut scene = renderer.new_scene().unwrap();
    scene.set_sky(Sky::even(Vec3::ONE)).unwrap();
    add(&mut scene, &floor(), material, DAffine3::IDENTITY);
    scene
}

/// A round part of the sky, `width` radians wide. What faces it gets as much light as from a
/// whole white sky.
fn sun(towards: Vec3, width: f32) -> Light {
    let form = LightForm::Sun {
        direction: -towards,
        angle: width,
    };
    unseen(form, Vec3::splat((width / 2.0).sin().powi(-2)))
}

/// A matte base with a coat over it. Each has its own normal.
fn coated(color: Vec3, base: Vec3, (weight, roughness, coat): (f32, f32, Vec3)) -> Material {
    let mut material = Material::matte(color);
    material.settings.coat_weight = weight;
    material.settings.coat_roughness = roughness;
    let network = &mut material.network;
    for (setting, normal) in [(Setting::Normal, base), (Setting::CoatNormal, coat)] {
        let normal = network.add(Step::color(normal));
        network.set(setting, normal);
    }
    material
}

/// The share of light that clear lacquer reflects at an angle, by Fresnel's formulas.
fn fresnel(degrees: f32, ior: f32) -> f32 {
    let angle = degrees.to_radians();
    let (outside, inside) = (angle.cos(), (angle.sin() / ior).asin().cos());
    let across = (outside - ior * inside) / (outside + ior * inside);
    let along = (inside - ior * outside) / (inside + ior * outside);
    (across * across + along * along) / 2.0
}

/// A smooth coat is a mirror, whatever the base below it looks like: scratched metal and carbon
/// under clear lacquer are like that. The other way round, the coat may have bumps of its own.
#[test]
fn a_coat_shines_by_its_own_normal() {
    for search in searches() {
        let mut renderer = renderer(search);
        // From below, an opaque floor looks the same.
        for angle in [20.0, 50.0, 65.0, 130.0] {
            for (base, coat) in [
                (0.0, 0.0),
                (45.0, 0.0),
                (-45.0, 0.0),
                (0.0, 15.0),
                (0.0, -15.0),
            ] {
                let lacquer = (1.0, 0.0, leaning(coat));
                let material = coated(Vec3::ZERO, leaning(base), lacquer);
                let mut scene = white_scene(&renderer, material);
                let ours = seen_from(angle, &mut renderer, &mut scene, 256);
                let normal = if angle < 90.0 { coat } else { coat + 180.0 };
                let mirrored = leaning(2.0 * normal - angle);
                let right = if mirrored.y * leaning(angle).y > 0.0 {
                    fresnel(angle - normal, 1.6)
                } else {
                    0.0
                };
                assert!(
                    ours.abs_diff_eq(Vec3::splat(right), 0.002),
                    "{search:?}, seen at {angle}, base at {base}, coat at {coat}: {ours}, not {right}"
                );
            }
        }
    }
}

/// A coat that is hardly there takes nothing away from the base, however far its normal leans.
#[test]
fn a_base_gets_all_the_light_above_it() {
    let color = vec3(0.8, 0.5, 0.2);
    for search in searches() {
        let mut renderer = renderer(search);
        let hardly = (1e-3, 0.0, leaning(-60.0));
        let mut scene = white_scene(&renderer, coated(color, Vec3::Y, hardly));
        let ours = seen_from(20.0, &mut renderer, &mut scene, 64);
        assert!(ours.abs_diff_eq(color, 0.003), "{search:?}: {ours}");
    }
}

/// A bump in the coat can point so far to the side that it would mirror what is below the floor.
#[test]
fn light_does_not_get_below_a_floor_through_its_coat() {
    // A coat that leans back by 45 degrees would mirror a line of sight at 30 degrees to there.
    let lamp = LightForm::Ball {
        center: -5.0 * leaning(60.0).as_dvec3(),
        radius: 1.0,
    };
    for search in searches() {
        let mut renderer = renderer(search);
        for roughness in [0.0, 0.3] {
            let bumpy = (1.0, roughness, leaning(-45.0));
            let mut scene = white_scene(&renderer, coated(Vec3::ZERO, Vec3::Y, bumpy));
            scene.set_sky(Sky::default()).unwrap();
            scene.add_light(unseen(lamp, Vec3::ONE)).unwrap();
            let ours = seen_from(30.0, &mut renderer, &mut scene, 64);
            assert_eq!(ours, Vec3::ZERO, "{search:?}, {roughness} rough");
        }
    }
}

/// Light that gets under a skin comes out again in the color of the skin. No light gets under
/// that of metal.
#[test]
fn skin_has_a_color_of_its_own() {
    let skin = OpenPbr {
        base_weight: 0.5,
        base_color: vec3(0.2, 0.4, 1.0),
        subsurface_weight: 1.0,
        subsurface_color: vec3(0.8, 0.5, 0.2),
        specular_weight: 0.0,
        ..Default::default()
    };
    let half = OpenPbr {
        subsurface_weight: 0.5,
        ..skin
    };
    // Seen from straight above, smooth metal reflects exactly its color.
    let gold = OpenPbr {
        base_color: vec3(1.0, 0.6, 0.1),
        base_metalness: 1.0,
        specular_roughness: 0.0,
        subsurface_weight: 1.0,
        subsurface_color: Vec3::Z,
        ..Default::default()
    };
    let cases = [
        (skin, skin.subsurface_color),
        (half, (0.5 * skin.base_color + skin.subsurface_color) / 2.0),
        (gold, gold.base_color),
    ];
    let mut renderer = renderer(RaySearch::Software);
    for (settings, right) in cases {
        let mut scene = white_scene(&renderer, made_of(settings));
        let ours = seen_from(0.01, &mut renderer, &mut scene, 16);
        assert!(
            ours.abs_diff_eq(right, 0.002),
            "{ours}, not {right}: {settings:?}"
        );
    }
}

/// What gets into a leaf comes out on both sides, and the anisotropy says how much on which.
#[test]
fn a_leaf_glows_against_the_light() {
    let leaf = OpenPbr {
        base_weight: 0.5,
        base_color: vec3(0.2, 0.4, 1.0),
        subsurface_weight: 0.5,
        subsurface_color: vec3(0.8, 0.5, 0.2),
        subsurface_scatter_anisotropy: 0.5,
        specular_weight: 0.0,
        geometry_thin_walled: true,
        ..Default::default()
    };
    let skin = 0.5 * leaf.subsurface_color;
    let front = 0.25 * leaf.base_color + 0.25 * skin;
    let behind = 0.75 * skin;
    let mut renderer = renderer(RaySearch::Software);
    let mut scene = white_scene(&renderer, made_of(leaf));
    scene.set_sky(Sky::default()).unwrap();
    scene.add_light(sun(Vec3::Y, 0.1)).unwrap();
    for (angle, right) in [
        (0.01, front),
        (30.0, front),
        (150.0, behind),
        (179.99, behind),
    ] {
        let ours = seen_from(angle, &mut renderer, &mut scene, 64);
        assert!(
            ours.abs_diff_eq(right, 0.005),
            "from {angle}: {ours}, not {right}"
        );
    }
}

/// A floor in the dark that is not shiny, and whose normal comes from a network. Nothing but
/// a trace of metal makes sure that it is left to Adobe's code.
fn leaning_floor(renderer: &Renderer, color: Vec3, degrees: f32, metalness: f32) -> Scene {
    let mut material = Material::matte(color);
    material.settings.base_metalness = metalness;
    let normal = material.network.add(Step::color(leaning(degrees)));
    material.network.set(Setting::Normal, normal);
    let mut scene = white_scene(renderer, material);
    scene.set_sky(Sky::default()).unwrap();
    scene
}

/// Networks have normals that point outside. A floor without an inside still looks the same from
/// below, when the light comes from there as well.
#[test]
fn bumps_look_the_same_from_behind() {
    let color = vec3(0.8, 0.5, 0.2);
    let right = 20_f32.to_radians().cos() * color;
    let mut renderer = renderer(RaySearch::Software);
    for metalness in [0.0, 1e-6] {
        let mut scene = leaning_floor(&renderer, color, 30.0, metalness);
        let light = scene.add_light(sun(Vec3::Y, 0.1)).unwrap();
        for (from, eye) in [(50.0, 10.0), (230.0, 190.0)] {
            scene.set_light(light, sun(leaning(from), 0.1)).unwrap();
            let ours = seen_from(eye, &mut renderer, &mut scene, 64);
            assert!(
                ours.abs_diff_eq(right, 0.002),
                "from {eye}, {metalness}: {ours}, not {right}"
            );
        }
    }
}

/// A normal can lean so far that a viewer sees the floor from behind it. It then turns back,
/// until it is at a right angle to the view. Only matte things look the same from everywhere.
#[test]
fn normals_turn_back_into_view() {
    let color = vec3(0.8, 0.5, 0.2);
    let mut renderer = renderer(RaySearch::Software);
    for (metalness, leans) in [(0.0, 45_f32), (1e-6, 10.0)] {
        let mut scene = leaning_floor(&renderer, color, -45.0, metalness);
        let light = scene.add_light(sun(Vec3::Y, PI)).unwrap();
        let ours = seen_from(80.0, &mut renderer, &mut scene, 256);
        // All light comes from above, and what leans gets less of it.
        let right = (1.0 + leans.to_radians().cos()) / 2.0 * color;
        assert!(
            ours.abs_diff_eq(right, 0.002),
            "{metalness}: {ours}, not {right}"
        );
        // The floor itself keeps light from below away.
        scene.set_light(light, sun(Vec3::NEG_Y, PI)).unwrap();
        let ours = seen_from(80.0, &mut renderer, &mut scene, 256);
        assert_eq!(ours, Vec3::ZERO, "{metalness}");
    }

    // A coat turns back as well. Seen from the edge, lacquer mirrors everything, and what this
    // one would show is below the floor.
    let lacquer = (1.0, 0.0, leaning(-45.0));
    let mut scene = white_scene(&renderer, coated(color, Vec3::Y, lacquer));
    let ours = seen_from(80.0, &mut renderer, &mut scene, 64);
    assert!(ours.max_element() < 0.01, "{ours}");
}
