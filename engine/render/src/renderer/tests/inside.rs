//! Pictures from inside of things.

use super::materials::{add, made_of};
use super::*;
use crate::OpenPbr;

/// Light fades on its way through colored glass, and some of it is scattered. That goes on
/// straight here. The corners of a flat wall are farther away than its middle.
#[test]
fn a_white_sky_from_inside_of_colored_glass() {
    // What is left after one meter.
    let color = vec3(0.9, 0.5, 0.2);
    let scatter = vec3(0.05, 0.0, 0.3);
    let glass = OpenPbr {
        transmission_weight: 1.0,
        transmission_color: color,
        transmission_depth: 1.0,
        transmission_scatter: scatter,
        // Its surface neither mirrors nor bends light.
        specular_weight: 0.0,
        specular_roughness: 0.0,
        ..Default::default()
    };
    let shot = Shot {
        eye: DVec3::ZERO,
        target: DVec3::NEG_Z,
        half_width: 0.95,
        size: uvec2(64, 64),
    };
    let two_meters = DAffine3::from_scale(DVec3::splat(2.0));
    for search in searches() {
        let mut renderer = renderer(search);
        let mut scene = renderer.new_scene().unwrap();
        scene.set_sky(Sky::even(Vec3::ONE)).unwrap();
        add(&mut scene, &cube(), made_of(glass), two_meters);
        let (colors, _) = shot.draw(&mut renderer, &mut scene, 2, 64);
        for (i, ours) in colors.into_iter().enumerate() {
            let way = shot.ahead(shot.middle_of(i)).length() as f32;
            let right = (way * (color.map(f32::ln) + scatter)).exp();
            assert!(
                ours.abs_diff_eq(right, 0.01),
                "{search:?}, pixel {i}: {ours}, not {right}"
            );
        }
    }
}

/// Where everything glows alike and nothing gets out, each bounce adds its share of light, and
/// all of them together are known.
#[test]
fn a_closed_room_that_glows() {
    let gray = vec3(0.8, 0.5, 0.2);
    let glowing = OpenPbr {
        base_color: gray,
        specular_weight: 0.0,
        emission_luminance: 1.0,
        ..Default::default()
    };
    let right = 1.0 / (1.0 - gray);
    let shot = Shot {
        eye: dvec3(0.1, 0.2, 0.3),
        target: dvec3(-0.4, -0.1, -0.5),
        half_width: 1.0,
        size: uvec2(64, 64),
    };
    for search in searches() {
        let mut renderer = renderer(search);
        let mut scene = renderer.new_scene().unwrap();
        add(&mut scene, &cube(), made_of(glowing), DAffine3::IDENTITY);
        let (colors, _) = shot.draw(&mut renderer, &mut scene, 100, 64);
        let ours = colors.iter().sum::<Vec3>() / colors.len() as f32;
        // Where a path ends is left to chance, so some noise remains.
        assert!(
            ours.abs_diff_eq(right, 0.03),
            "{search:?}: {ours}, not {right}"
        );
    }
}
