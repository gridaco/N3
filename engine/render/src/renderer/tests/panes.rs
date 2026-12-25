//! Panes without an inside: windows, and frosted glass that is one surface.

use std::f32::consts::PI;

use super::layers::{fresnel, leaning, seen_from, sun, white_scene};
use super::materials::made_of;
use super::*;
use crate::OpenPbr;

fn pane(color: Vec3, roughness: f32) -> OpenPbr {
    OpenPbr {
        transmission_weight: 1.0,
        transmission_color: color,
        specular_roughness: roughness,
        geometry_thin_walled: true,
        ..Default::default()
    }
}

const ROUGHNESSES: [f32; 5] = [0.0, 0.1, 0.3, 0.6, 1.0];

/// Nobody can see a clear pane under an even sky, however rough it is: what does not come back from
/// it goes through.
#[test]
fn white_panes_vanish() {
    let mut renderer = renderer(RaySearch::Software);
    for roughness in ROUGHNESSES {
        let clear = pane(Vec3::ONE, roughness);
        let dense = OpenPbr {
            specular_ior: 2.4,
            ..clear
        };
        // Lacquer on one side of it.
        let coated = OpenPbr {
            coat_weight: 1.0,
            ..clear
        };
        for (name, settings) in [("clear", clear), ("dense", dense), ("coated", coated)] {
            let mut scene = white_scene(&renderer, made_of(settings));
            for angle in [0.01, 45.0, 70.0, 85.0, 135.0] {
                let ours = seen_from(angle, &mut renderer, &mut scene, 256);
                assert!(
                    ours.abs_diff_eq(Vec3::ONE, 0.003),
                    "{name}, {roughness} rough, from {angle}: {ours}"
                );
            }
        }
    }
}

/// How much of the light a pane mirrors and lets through, after all ways back and forth between its
/// two sides.
fn shares(color: Vec3, degrees: f32) -> [Vec3; 2] {
    let ior = 1.5;
    let mirrors = Vec3::splat(fresnel(degrees, ior));
    let along = (degrees.to_radians().sin() / ior).asin().cos();
    let crosses = color.powf(1.0 / along);
    let rest = (Vec3::ONE - mirrors).powf(2.0) / (Vec3::ONE - (crosses * mirrors).powf(2.0));
    [mirrors + crosses * crosses * mirrors * rest, crosses * rest]
}

/// A black pane is half as good a mirror as a clear one, because it has no light from its other
/// side. And all of this does not depend on how rough the pane is.
#[test]
fn panes_share_light_with_what_is_behind_them() {
    let mut renderer = renderer(RaySearch::Software);
    let color = vec3(1.0, 0.6, 0.0);
    for roughness in ROUGHNESSES {
        let mut scene = white_scene(&renderer, made_of(pane(color, roughness)));
        scene.set_sky(Sky::default()).unwrap();
        // Half of the sky.
        scene.add_light(sun(Vec3::Y, PI)).unwrap();
        for angle in [0.01, 45.0, 75.0] {
            let [mirrored, through] = shares(color, angle);
            for (angle, right) in [(angle, mirrored), (180.0 - angle, through)] {
                let ours = seen_from(angle, &mut renderer, &mut scene, 256);
                assert!(
                    ours.abs_diff_eq(right, 0.0015),
                    "{roughness} rough, from {angle}: {ours}, not {right}"
                );
            }
        }
    }
}

/// What is seen through a frosted pane is half as blurred as what is seen in it.
#[test]
fn panes_blur_what_is_behind_them() {
    let mut renderer = renderer(RaySearch::Software);
    let roughness = 0.3_f32;
    // As if the pane was a mirror with this roughness, seen from its other side.
    let alpha = roughness.powi(2) * 3.4 * 0.5 / 1.5_f32.powi(3);
    let mut scene = white_scene(&renderer, made_of(pane(Vec3::ONE, roughness)));
    scene.set_sky(Sky::default()).unwrap();
    let lamp = scene.add_light(sun(Vec3::Y, 0.002)).unwrap();
    let [_, through] = shares(Vec3::ONE, 0.01);
    for away in [0.0, 5.0, 10.0, 20.0] {
        scene.set_light(lamp, sun(leaning(away), 0.002)).unwrap();
        let ours = seen_from(179.99, &mut renderer, &mut scene, 256);
        // The bumps that send it here lean by half of the angle.
        let slope = (away / 2.0).to_radians().tan() / alpha;
        let upright = (away / 2.0).to_radians().cos();
        let right = through / (4.0 * (alpha * upright * upright * (1.0 + slope * slope)).powi(2));
        assert!(
            ours.abs_diff_eq(right, 0.01 * right.x),
            "{away} away: {ours}, not {right}"
        );
    }
}
