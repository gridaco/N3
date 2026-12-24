//! Numbers that are sound by themselves, but too large or too small for the card.

use super::*;
use crate::SceneError;

/// Samples with such numbers are counted and left out. All others stay as they are, also in
/// the same pixel.
#[test]
fn samples_that_break_are_left_out() {
    let samples = 4;
    let mut renderer = renderer(RaySearch::Software);
    // A card that ends in the middle of a pixel.
    let points = [(-9.0, -9.0), (0.05, -9.0), (0.05, 9.0), (-9.0, 9.0)];
    let points = points.map(|(x, y)| vec3(x, y, 0.0)).to_vec();
    let card = (points, vec![[0, 1, 2], [0, 2, 3]]);
    let color = Vec3::splat(2.0);
    let mut scene = scene_with(&renderer, &card, None, color, DAffine3::IDENTITY);
    let shot = Shot {
        eye: dvec3(0.0, 0.0, 4.0),
        target: DVec3::ZERO,
        half_width: 0.1,
        size: uvec2(8, 8),
    };
    let mut picture = renderer.new_picture(shot.size, shot.camera()).unwrap();
    picture.set_bounces(0);
    let mut draw = |scene: &mut Scene, picture: &mut Picture| {
        renderer.finish(scene, picture, samples).unwrap();
        picture.read_color().unwrap()
    };

    // First with light that tells how many samples land on the card. Each finds two.
    let countable = Sky {
        light: Vec3::ONE,
        backdrop: Vec3::ZERO,
    };
    scene.set_sky(countable).unwrap();
    let found = draw(&mut scene, &mut picture).into_iter().sum::<Vec3>();
    let on_card = (samples as f32 * found.x / 2.0).round() as u32;
    assert_eq!(picture.broken_samples(), 0);

    // Twice as much as this is no number any more.
    let too_bright = Sky {
        light: Vec3::splat(3e38),
        backdrop: Vec3::ONE,
    };
    scene.set_sky(too_bright).unwrap();
    let colors = draw(&mut scene, &mut picture);
    assert_eq!(picture.broken_samples(), on_card);
    assert_eq!((colors[0], colors[7]), (Vec3::ZERO, Vec3::ONE));
    let nothing_between = |color: &Vec3| *color == Vec3::ZERO || *color == Vec3::ONE;
    assert!(colors.iter().all(nothing_between), "{colors:?}");

    // And these lines of sight are too long to have a direction.
    picture.set_camera(Camera {
        to_world: DAffine3::from_scale(DVec3::splat(1e30)),
        window_low: Vec2::splat(-1e30),
        window_high: Vec2::splat(1e30),
        ..shot.camera()
    });
    let colors = draw(&mut scene, &mut picture);
    let all = samples * shot.size.element_product();
    assert_eq!(picture.broken_samples(), on_card + all);
    assert_eq!(largest_error(&colors, Vec3::ZERO), 0.0);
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
        colors: None,
    };
    let sound = Object {
        shape: scene.add_shape(&shape).unwrap(),
        material: scene.add_material(Material::default()).unwrap(),
        to_world: DAffine3::IDENTITY,
    };
    let id = scene.add_object(sound).unwrap();
    let version = scene.version();
    // The second one has a volume, but none that the card can count with.
    for size in [dvec3(1.0, 0.0, 1.0), DVec3::splat(1e-13), DVec3::NAN] {
        let flat = Object {
            to_world: DAffine3::from_scale(size),
            ..sound
        };
        assert_eq!(scene.add_object(flat), Err(SceneError::Flattened));
        assert_eq!(scene.set_object(id, flat), Err(SceneError::Flattened));
    }
    assert_eq!(scene.version(), version);
}
