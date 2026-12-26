//! What a host may overdo or get wrong. It gets an error, not a wrong picture or a panic.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use super::lights::unseen;
use super::*;
use crate::{Error, Lens, LightForm, SceneError};

/// A white square under a white sky. Anything that looks at it is all white.
fn white_scene(renderer: &Renderer) -> Scene {
    let points = [(-9.0, -9.0), (9.0, -9.0), (9.0, 9.0), (-9.0, 9.0)];
    let points = points.map(|(x, y)| vec3(x, y, 0.0)).to_vec();
    let square = (points, vec![[0, 1, 2], [0, 2, 3]]);
    let mut scene = scene_with(renderer, &square, None, Vec3::ONE, DAffine3::IDENTITY);
    scene.set_sky(Sky::even(Vec3::ONE)).unwrap();
    scene
}

const SHOT: Shot = Shot {
    eye: dvec3(0.0, 0.0, 4.0),
    target: DVec3::ZERO,
    half_width: 0.1,
    size: uvec2(8, 8),
};

fn assert_white(picture: &Picture) {
    let colors = picture.read_color().unwrap();
    assert!(largest_error(&colors, Vec3::ONE) < 1e-5, "{colors:?}");
}

/// Metal gives a device only a few of some things, and a device that asks for more is lost
/// for good.
#[test]
fn hundreds_of_pictures_can_share_a_card() {
    let gpu = open_gpu(|limits| limits);
    let is_lost = Arc::new(AtomicBool::new(false));
    let lost = is_lost.clone();
    gpu.device
        .set_device_lost_callback(move |_, _| lost.store(true, Ordering::Relaxed));
    let mut renderer = Renderer::new(&gpu.device, &gpu.queue, RaySearch::Software).unwrap();
    let mut scene = white_scene(&renderer);
    let mut pictures = Vec::new();
    for _ in 0..200 {
        let mut picture = renderer.new_picture(SHOT.size, SHOT.camera()).unwrap();
        renderer.finish(&mut scene, &mut picture, 1).unwrap();
        pictures.push(picture);
    }
    assert_white(&pictures[0]);
    assert_white(&pictures[199]);
    assert!(!is_lost.load(Ordering::Relaxed));
}

#[test]
fn pictures_need_pixels_and_room_for_them() {
    let renderer = renderer(RaySearch::Software);
    let new = |size| renderer.new_picture(size, SHOT.camera()).map(drop);
    assert!(matches!(new(uvec2(8, 0)), Err(Error::NoPixels)));
    let huge = new(uvec2(200_000, 200_000));
    assert!(matches!(huge, Err(Error::OutOfMemory { .. })), "{huge:?}");
    let live = renderer.new_live_picture(UVec2::ZERO, SHOT.camera());
    assert!(matches!(live.map(drop), Err(Error::NoPixels)));
}

#[test]
fn cameras_need_numbers_but_no_ends() {
    let mut renderer = renderer(RaySearch::Software);
    let mut scene = white_scene(&renderer);
    let mut picture = renderer.new_picture(SHOT.size, SHOT.camera()).unwrap();
    for projection in [Projection::Perspective, Projection::Parallel] {
        let sound = Camera {
            projection,
            ..SHOT.camera()
        };
        let nowhere = DAffine3::from_translation(dvec3(f64::NAN, 0.0, 0.0));
        let flat = DAffine3::from_scale(dvec3(1.0, 1.0, 0.0));
        let window = |edge| Camera {
            window_low: vec2(edge, 0.0),
            ..sound
        };
        let behind = |radius, focus| Camera {
            lens: Some(Lens { radius, focus }),
            ..sound
        };
        for broken in [
            Camera {
                to_world: nowhere,
                ..sound
            },
            Camera {
                to_world: flat,
                ..sound
            },
            window(f32::INFINITY),
            window(-1e13),
            Camera {
                near: f32::NAN,
                ..sound
            },
            Camera {
                far: f32::NAN,
                ..sound
            },
            behind(f32::NAN, 1.0),
            behind(-0.1, 1.0),
            behind(f32::INFINITY, 1.0),
            behind(0.1, 0.0),
            behind(0.1, -1.0),
            behind(0.1, f32::NAN),
        ] {
            picture.set_camera(broken);
            let refused = renderer.finish(&mut scene, &mut picture, 1);
            assert!(matches!(refused, Err(Error::NoCamera)), "{broken:?}");
        }
        for (near, far) in [
            (0.0, f32::INFINITY),
            (-1.0, 100.0),
            (f32::NEG_INFINITY, f32::MAX),
        ] {
            picture.set_camera(Camera { near, far, ..sound });
            renderer.finish(&mut scene, &mut picture, 1).unwrap();
            assert_white(&picture);
        }
    }
    assert_eq!(picture.broken_samples(), 0);
}

#[test]
fn colors_that_are_no_numbers_are_refused() {
    let renderer = renderer(RaySearch::Software);
    let mut scene = white_scene(&renderer);
    let gray = scene.add_material(Material::default()).unwrap();
    let version = scene.version();
    for wrong in [Vec3::NAN, vec3(0.0, f32::INFINITY, 0.0)] {
        let material = Material::matte(wrong);
        let not_finite = |refused| {
            let Err(Error::Scene(why)) = refused else {
                return false;
            };
            matches!(why, SceneError::NotFinite { .. })
        };
        assert!(not_finite(scene.add_material(material.clone()).map(drop)));
        assert!(not_finite(scene.set_material(gray, material)));
        let sky = scene.set_sky(Sky::even(wrong));
        assert!(not_finite(sky.map_err(Error::from)));
    }
    assert_eq!(scene.version(), version);
}

/// Every bounce takes the card some time, even when no path is left.
#[test]
fn endless_bounces_end() {
    let mut renderer = renderer(RaySearch::Software);
    let mut scene = white_scene(&renderer);
    let mut picture = renderer.new_picture(SHOT.size, SHOT.camera()).unwrap();
    picture.set_bounces(u32::MAX);
    renderer.finish(&mut scene, &mut picture, 1).unwrap();
    assert_white(&picture);
}

/// Both scenes went through the same steps, so nothing but their content tells them apart.
#[test]
fn a_picture_can_show_another_scene() {
    let mut renderer = renderer(RaySearch::Software);
    let mut picture = renderer.new_picture(SHOT.size, SHOT.camera()).unwrap();
    for color in [Vec3::X, Vec3::Y] {
        let mut scene = renderer.new_scene().unwrap();
        scene.set_sky(Sky::even(color)).unwrap();
        renderer.finish(&mut scene, &mut picture, 1).unwrap();
        assert_eq!(picture.read_color().unwrap()[0], color);
    }
}

/// What is written for one renderer does not wait for the work of another. So a scene would look empty.
#[test]
fn others_refuse_scenes_and_pictures() {
    let (mut one, mut other) = (renderer(RaySearch::Software), renderer(RaySearch::Software));
    let mut scenes = [&one, &other].map(white_scene);
    let mut pictures = [&one, &other].map(|one| one.new_picture(SHOT.size, SHOT.camera()).unwrap());
    for (scene, picture) in [(1, 0), (0, 1)] {
        let (scene, picture) = (&mut scenes[scene], &mut pictures[picture]);
        for renderer in [&mut one, &mut other] {
            let refused = renderer.finish(scene, picture, 1);
            assert!(matches!(refused, Err(Error::OtherRenderer)), "{refused:?}");
        }
    }
    for (renderer, (scene, picture)) in [&mut one, &mut other]
        .into_iter()
        .zip(scenes.iter_mut().zip(&mut pictures))
    {
        renderer.finish(scene, picture, 1).unwrap();
        assert_white(picture);
    }
}

/// Whoever adds up pictures with the seeds 0, 1, 2 and so on wants their noise to cancel
/// out. If each only moved the same noise around, neighbors would end up alike.
#[test]
fn seeds_in_a_row_are_unrelated() {
    const SEEDS: u32 = 32;
    let mut renderer = renderer(RaySearch::Software);
    let mut scene = white_scene(&renderer);
    scene.set_sky(Sky::default()).unwrap();
    // So large and so close that the square looks evenly lit, but with much noise.
    let lamp = unseen(
        LightForm::Rectangle {
            center: dvec3(0.0, 0.0, 6.0),
            right: 6.0 * Vec3::X,
            up: 6.0 * Vec3::Y,
        },
        Vec3::ONE,
    );
    scene.add_light(lamp).unwrap();
    let size = uvec2(256, 64);
    let shot = Shot {
        half_width: 0.001,
        size,
        ..SHOT
    };
    let mut sums = vec![0.0; (size.x * size.y) as usize];
    let mut picture = renderer.new_picture(size, shot.camera()).unwrap();
    picture.set_bounces(0);
    for seed in 0..SEEDS {
        picture.set_seed(seed);
        renderer.finish(&mut scene, &mut picture, 1).unwrap();
        for (sum, color) in sums.iter_mut().zip(picture.read_color().unwrap()) {
            *sum += color.x;
        }
    }
    let mean = sums.iter().sum::<f32>() / sums.len() as f32;
    let off: Vec<f32> = sums.iter().map(|sum| sum - mean).collect();
    let variance = off.iter().map(|off| off * off).sum::<f32>() / off.len() as f32;
    let rows = off.chunks_exact(size.x as usize);
    let pairs = rows.flat_map(|row| row.windows(2));
    let alike = pairs.map(|pair| pair[0] * pair[1]).sum::<f32>() / off.len() as f32;
    assert!(variance > 0.0);
    assert!((alike / variance).abs() < 0.05, "{}", alike / variance);
}

/// The host closed the device, or somebody unplugged the card.
#[test]
fn everything_says_when_the_device_is_gone() {
    let gpu = open_gpu(|limits| limits);
    let mut renderer = Renderer::new(&gpu.device, &gpu.queue, RaySearch::Software).unwrap();
    let mut scene = white_scene(&renderer);
    let mut picture = renderer.new_picture(SHOT.size, SHOT.camera()).unwrap();
    renderer.finish(&mut scene, &mut picture, 1).unwrap();
    gpu.device.destroy();
    let budget = std::time::Duration::from_millis(1);
    let (points, triangles) = ball(64);
    let shape = Shape {
        points: &points,
        triangles: &triangles,
        normals: None,
        named: &[],
    };
    let answers = [
        renderer.advance(&mut scene, &mut picture, budget),
        renderer.finish(&mut scene, &mut picture, 2),
        picture.read_color().map(drop),
        renderer.new_picture(SHOT.size, SHOT.camera()).map(drop),
        scene.add_shape(&shape).map(drop),
        renderer.new_scene().map(drop),
    ];
    for (i, answer) in answers.into_iter().enumerate() {
        assert!(matches!(answer, Err(Error::DeviceLost)), "{i}: {answer:?}");
    }
}
