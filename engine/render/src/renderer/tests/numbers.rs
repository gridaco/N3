//! Numbers that are sound by themselves, but too large or too small for the card.

use std::f32::consts::TAU;

use super::floor::{floor, floor_shot};
use super::lights::{Way, renderer_that_finds, unseen};
use super::materials::{add, made_of};
use super::*;
use crate::{LightForm, OpenPbr, SceneError};

/// Samples with such numbers are counted and left out. All others stay as they are, also in
/// the same pixel.
#[test]
fn samples_that_break_are_left_out() {
    let samples = 4;
    let mut renderer = renderer_that_finds(Way::Met, RaySearch::Software);
    // A card that ends in the middle of a pixel.
    let points = [(-9.0, -9.0), (0.05, -9.0), (0.05, 9.0), (-9.0, 9.0)];
    let points = points.map(|(x, y)| vec3(x, y, 0.0)).to_vec();
    let card = (points, vec![[0, 1, 2], [0, 2, 3]]);
    let mut scene = scene_with(&renderer, &card, None, Vec3::ONE, DAffine3::IDENTITY);
    let shot = Shot {
        eye: dvec3(0.0, 0.0, 4.0),
        target: DVec3::ZERO,
        half_width: 0.1,
        size: uvec2(8, 8),
    };
    let mut picture = renderer.new_picture(shot.size, shot.camera()).unwrap();
    picture.set_bounces(0);
    // It is as bright as the sky and everywhere, so each sample that lands on the card finds
    // the same light twice.
    let all_around = LightForm::Sun {
        direction: Vec3::X,
        angle: TAU,
    };
    let sun = scene.add_light(unseen(all_around, Vec3::ONE)).unwrap();
    let mut draw = |light: f32, backdrop: Vec3| {
        let light = Vec3::splat(light);
        let backdrop = Some(backdrop);
        scene.set_sky(Sky { light, backdrop }).unwrap();
        scene.set_light(sun, unseen(all_around, light)).unwrap();
        renderer.finish(&mut scene, &mut picture, samples).unwrap();
        (picture.read_color().unwrap(), picture.broken_samples())
    };

    // First with light that tells how many samples land on the card.
    let (colors, broken) = draw(1.0, Vec3::ZERO);
    let found = colors.into_iter().sum::<Vec3>();
    let on_card = (samples as f32 * found.x / 2.0).round() as u32;
    assert_eq!(broken, 0);

    // Twice as much as the first is no number any more. Twice as much as the second still
    // is one, but the sum of all samples that a picture may have would not be.
    for (times, light) in [3e38, 4e33].into_iter().enumerate() {
        let (colors, broken) = draw(light, Vec3::ONE);
        assert_eq!(broken, (times as u32 + 1) * on_card);
        assert_eq!((colors[0], colors[7]), (Vec3::ZERO, Vec3::ONE));
        let nothing_between = |color: &Vec3| *color == Vec3::ZERO || *color == Vec3::ONE;
        assert!(colors.iter().all(nothing_between), "{colors:?}");
    }

    // This is about as bright as it gets.
    let light = Vec3::splat(1e33);
    let (colors, broken) = draw(1e33, light);
    assert_eq!(broken, 2 * on_card);
    assert_eq!((colors[0], colors[7]), (2.0 * light, light));
}

/// A surface that sent back more light than it gets would make a white room brighter with
/// every bounce. The program for matte things and the one for all others both know that.
#[test]
fn nothing_is_whiter_than_white() {
    let mut renderer = renderer(RaySearch::Software);
    for metalness in [0.0, 1e-6] {
        for (weight, color, right) in [
            (3.0, Vec3::splat(0.5), Vec3::splat(0.5)),
            (0.5, vec3(3.0, 1.0, -1.0), vec3(0.5, 0.5, 0.0)),
            (-1.0, Vec3::splat(-1.0), Vec3::ZERO),
        ] {
            let settings = OpenPbr {
                base_weight: weight,
                base_color: color,
                base_metalness: metalness,
                specular_weight: 0.0,
                ..Default::default()
            };
            let mut scene = renderer.new_scene().unwrap();
            scene.set_sky(Sky::even(Vec3::ONE)).unwrap();
            add(&mut scene, &floor(), made_of(settings), DAffine3::IDENTITY);
            let shot = Shot {
                half_width: 0.02,
                size: uvec2(8, 8),
                ..floor_shot()
            };
            let (colors, _) = shot.draw(&mut renderer, &mut scene, 0, 16);
            let error = largest_error(&colors, right);
            assert!(error < 1e-3, "off by {error}: {settings:?}");
        }
    }
}

/// Rays are turned into the space of an object's shape, and no way leads into a flat one.
#[test]
fn flat_objects_are_refused() {
    let renderer = renderer(RaySearch::Software);
    let mut scene = renderer.new_scene().unwrap();
    let (points, triangles) = cube();
    let shape = Shape {
        points: &points,
        triangles: &triangles,
        normals: None,
        named: &[],
    };
    let sound = Object {
        shape: scene.add_shape(&shape).unwrap(),
        material: scene.add_material(Material::default()).unwrap(),
        to_world: DAffine3::IDENTITY,
    };
    let id = scene.add_object(sound).unwrap();
    let version = scene.version();
    for size in [dvec3(1.0, 0.0, 1.0), DVec3::splat(1e13), DVec3::NAN] {
        let flat = Object {
            to_world: DAffine3::from_scale(size),
            ..sound
        };
        assert_eq!(scene.add_object(flat), Err(SceneError::Flattened));
        assert_eq!(scene.set_object(id, flat), Err(SceneError::Flattened));
    }
    assert_eq!(scene.version(), version);
}
