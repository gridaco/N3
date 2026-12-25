//! What there is where nothing else is.

use std::f64::consts::PI;

use super::floor::{floor, floor_shot};
use super::lights::{Way, renderer_that_finds, seen, unseen};
use super::*;
use crate::scene::known::KnownDome;
use crate::{Light, LightForm};

/// However the light of a sky is found, the floor receives the same. The directions that the sky
/// chooses are not enough alone: they leave what is darker to the surface.
#[test]
fn a_floor_under_a_sky_with_a_picture() {
    let skies = [
        KnownDome::colorful(uvec2(8, 4)),
        KnownDome::sunny(uvec2(32, 16), vec3(100.0, 80.0, 50.0)),
        // The sun is on the horizon, and only a part of it shines on the floor.
        KnownDome::sunny(uvec2(32, 16), vec3(100.0, 80.0, 50.0)).turned(1.6),
        KnownDome::sunny(uvec2(64, 32), vec3(9e3, 8e3, 5e3)).turned(-0.4),
    ];
    let shot = Shot {
        size: uvec2(96, 64),
        ..floor_shot()
    };
    let right = skies.each_ref().map(|dome| {
        let given_back = dome.sum(|direction| direction.y.max(0.0)) / PI;
        given_back.as_vec3()
    });
    for search in searches() {
        for (way, limit) in [(Way::Both, 0.002), (Way::Met, 0.01)] {
            let mut renderer = renderer_that_finds(way, search);
            for (dome, right) in skies.iter().zip(right) {
                // Those who only wait to meet the sun meet it too rarely.
                if way == Way::Met && dome.size.x == 64 {
                    continue;
                }
                let mut scene =
                    scene_with(&renderer, &floor(), None, Vec3::ONE, DAffine3::IDENTITY);
                let light = dome.light(&mut scene);
                scene.add_light(light).unwrap();
                let (colors, _) = shot.draw(&mut renderer, &mut scene, 0, 256);
                let sum: Vec3 = colors.iter().sum();
                let off = (sum / colors.len() as f32 / right - 1.0)
                    .abs()
                    .max_element();
                assert!(off < limit, "{search:?}, {way:?}, {}: {off}", dome.size);
            }
        }
    }
}

/// The camera sees everything that is infinitely far away at once, but only a sun is a thing.
#[test]
fn what_is_far_away_adds_up() {
    let facing = |direction, angle: f32| LightForm::Sun { direction, angle };
    let shot = Shot {
        eye: DVec3::ZERO,
        target: DVec3::NEG_Z,
        half_width: 1.0,
        size: uvec2(16, 16),
    };
    let middle = 8 * 16 + 8;
    for search in searches() {
        let mut renderer = renderer(search);
        let mut scene = renderer.new_scene().unwrap();
        let backdrop = vec3(0.0, 0.0, 0.5);
        let light = Vec3::splat(9.0);
        let sky = Sky {
            light,
            backdrop: Some(backdrop),
        };
        scene.set_sky(sky).unwrap();
        let green = KnownDome::new(uvec2(4, 2), |_, _| vec3(0.0, 0.25, 0.0)).light(&mut scene);
        let red = KnownDome::new(uvec2(1, 1), |_, _| Vec3::X).light(&mut scene);
        let hidden = Light {
            seen_by_camera: false,
            ..red
        };
        for light in [green, green, hidden] {
            scene.add_light(light).unwrap();
        }
        let first = scene.add_light(seen(facing(Vec3::Z, 0.5), 2.0 * Vec3::X));
        let first = first.unwrap();
        scene
            .add_light(seen(facing(Vec3::Z, 0.4), 4.0 * Vec3::X))
            .unwrap();
        scene
            .add_light(unseen(facing(Vec3::Z, 0.4), Vec3::splat(8.0)))
            .unwrap();
        let (colors, hits) = shot.draw(&mut renderer, &mut scene, 2, 4);
        assert_eq!(colors[0], vec3(0.0, 0.5, 0.5));
        assert_eq!(colors[middle], vec3(6.0, 0.5, 0.5));
        assert_eq!((hits[0].seen, hits[0].depth), (None, f32::MAX));
        let sun = (Some(Seen::Light(first)), f32::MAX);
        assert_eq!((hits[middle].seen, hits[middle].depth), sun);

        // What has a place hides all of that.
        let lamp = LightForm::Ball {
            center: dvec3(0.0, 0.0, -3.0),
            radius: 0.5,
        };
        let lamp = scene.add_light(seen(lamp, Vec3::ONE)).unwrap();
        let (colors, hits) = shot.draw(&mut renderer, &mut scene, 2, 4);
        assert_eq!(colors[middle], Vec3::ONE);
        assert_eq!(hits[middle].seen, Some(Seen::Light(lamp)));
    }
}
