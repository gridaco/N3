//! Pictures of things with nothing behind them.

use glam::Mat3;

use super::holes::{glowing, sheet};
use super::lights::{seen, unseen};
use super::materials::{add, made_of};
use super::*;
use crate::{Guide, Guides, LightForm, OpenPbr, Texture};

/// Nothing is behind the things, and their light is known.
fn over_nothing(renderer: &Renderer, light: Vec3) -> Scene {
    let mut scene = renderer.new_scene().unwrap();
    let backdrop = None;
    scene.set_sky(Sky { light, backdrop }).unwrap();
    scene
}

/// Colors, and how much of each pixel is covered.
fn draw(
    renderer: &mut Renderer,
    scene: &mut Scene,
    camera: Camera,
    samples: u32,
) -> Vec<(Vec3, f32)> {
    let mut picture = renderer.new_picture(uvec2(32, 32), camera).unwrap();
    renderer.finish(scene, &mut picture, samples).unwrap();
    assert_eq!(picture.broken_samples(), 0);
    let alpha = picture.read_alpha().unwrap();
    picture
        .read_color()
        .unwrap()
        .into_iter()
        .zip(alpha)
        .collect()
}

/// White things under a white sky are as bright as that, so the colors say how much of each
/// pixel a sheet covers. And that is known.
#[test]
fn a_sheet_that_is_partly_there() {
    // Shows four by four meters, and the sheet has two by two.
    let to_world = DAffine3::from_translation(2.0 * DVec3::Z);
    let camera = Camera::centered(to_world, Projection::Parallel, 2.0, 1.0);
    for search in searches() {
        let mut renderer = renderer(search);
        for there in [1.0, 0.25] {
            let mut scene = over_nothing(&renderer, Vec3::splat(0.5));
            let mut white = Material::matte(Vec3::ONE);
            white.settings.geometry_opacity = there;
            add(&mut scene, &sheet(), white, DAffine3::IDENTITY);
            let pixels = draw(&mut renderer, &mut scene, camera, 1024);
            for (i, &(color, alpha)) in pixels.iter().enumerate() {
                let off = (color - 0.5 * alpha).abs().max_element();
                assert!(off < 1e-6, "{search:?}, pixel {i}: {color} with {alpha}");
                // Samples land up to a pixel and a half from the middle.
                let place = uvec2(i as u32 % 32, i as u32 / 32).as_vec2() + 0.5;
                let from_edge = 8.0 - (place - 16.0).abs().max_element();
                if from_edge > 1.5 {
                    assert!((alpha - there).abs() < 0.005, "pixel {i}: {alpha}");
                } else if from_edge < -1.5 {
                    assert_eq!(alpha, 0.0, "pixel {i}");
                }
            }
            let covered: f32 = pixels.iter().map(|(_, alpha)| alpha).sum();
            assert!((covered / (256.0 * there) - 1.0).abs() < 0.002, "{covered}");
        }
    }
}

/// Whoever lays such a picture over a color gets what the camera would see with that backdrop.
#[test]
fn a_picture_can_be_laid_over_anything() {
    let shot = Shot {
        eye: dvec3(0.0, 0.0, 6.0),
        target: DVec3::ZERO,
        half_width: 0.5,
        size: uvec2(32, 32),
    };
    let mirror = made_of(OpenPbr {
        base_metalness: 1.0,
        specular_roughness: 0.1,
        ..Default::default()
    });
    let glass = made_of(OpenPbr {
        transmission_weight: 1.0,
        specular_roughness: 0.0,
        ..Default::default()
    });
    let milk = made_of(OpenPbr {
        transmission_weight: 1.0,
        transmission_color: vec3(0.6, 0.8, 0.9),
        transmission_depth: 0.2,
        transmission_scatter: vec3(0.4, 0.2, 0.0),
        ..Default::default()
    });
    let wax = made_of(OpenPbr {
        subsurface_weight: 1.0,
        subsurface_radius: 0.2,
        ..Default::default()
    });
    let lamp = LightForm::Rectangle {
        center: dvec3(1.5, 1.5, 0.0),
        right: Vec3::NEG_X,
        up: Vec3::Y,
    };
    let sun = LightForm::Sun {
        direction: vec3(0.25, -0.25, 1.0),
        angle: 0.1,
    };
    let backdrop = vec3(0.7, 0.2, 0.4);
    for search in searches() {
        let mut renderer = renderer(search);
        let mut scene = over_nothing(&renderer, vec3(0.1, 0.2, 0.3));
        let at = |x, y| DAffine3::from_translation(dvec3(x, y, 0.0));
        let ball = ball(24);
        add(&mut scene, &ball, Material::matte(Vec3::ONE), at(-1.5, 1.5));
        add(&mut scene, &ball, mirror.clone(), at(-1.5, -1.5));
        add(&mut scene, &ball, glass.clone(), at(1.5, -1.5));
        let small = DAffine3::from_scale(DVec3::splat(0.4));
        add(&mut scene, &ball, milk.clone(), at(0.0, -1.6) * small);
        add(&mut scene, &ball, wax.clone(), at(0.0, 1.6) * small);
        add(&mut scene, &sheet(), glowing(Vec3::X, 0.4), at(0.0, 0.0));
        scene.add_light(seen(lamp, Vec3::ONE)).unwrap();
        scene.add_light(seen(sun, Vec3::splat(2.0))).unwrap();
        let above = LightForm::Ball {
            center: 5.0 * DVec3::Y,
            radius: 1.0,
        };
        scene.add_light(unseen(above, Vec3::ONE)).unwrap();
        let ours = draw(&mut renderer, &mut scene, shot.camera(), 16);
        let is_there = |least: f32, most: f32| {
            let mut alphas = ours.iter().map(|(_, alpha)| *alpha);
            alphas.any(|alpha| alpha >= least && alpha <= most)
        };
        assert!(is_there(0.0, 0.0) && is_there(0.1, 0.9) && is_there(1.0, 1.0));

        let light = vec3(0.1, 0.2, 0.3);
        let sky = Sky {
            light,
            backdrop: Some(backdrop),
        };
        scene.set_sky(sky).unwrap();
        let theirs = draw(&mut renderer, &mut scene, shot.camera(), 16);
        for (i, ((color, alpha), (right, covered))) in ours.into_iter().zip(theirs).enumerate() {
            assert_eq!(covered, 1.0);
            let laid = color + (1.0 - alpha) * backdrop;
            assert!(
                laid.abs_diff_eq(right, 1e-5),
                "{search:?}, pixel {i}: {laid}, not {right}"
            );
        }
    }
}

/// Colors that no screen can show have numbers below zero, and are still there.
#[test]
fn a_backdrop_may_have_any_color() {
    let camera = Camera::centered(DAffine3::IDENTITY, Projection::Perspective, 0.2, 1.0);
    let mut renderer = renderer(RaySearch::Software);
    let mut scene = renderer.new_scene().unwrap();
    let backdrop = vec3(-0.5, 1.0, -0.25);
    scene.set_sky(Sky::even(backdrop)).unwrap();
    let pixels = draw(&mut renderer, &mut scene, camera, 2);
    assert!(pixels.iter().all(|pixel| *pixel == (backdrop, 1.0)));
}

/// Where nothing is, its color is black for the guides, however much of it a pixel shows.
#[test]
fn guides_of_what_is_partly_there() {
    let to_world = DAffine3::from_translation(2.0 * DVec3::Z);
    let camera = Camera::centered(to_world, Projection::Parallel, 0.5, 1.0);
    let mut renderer = renderer(RaySearch::Software);
    let mut scene = over_nothing(&renderer, Vec3::ONE);
    let color = vec3(0.5, 0.25, 1.0);
    let mut veil = Material::matte(color);
    veil.settings.geometry_opacity = 0.5;
    add(&mut scene, &sheet(), veil, DAffine3::IDENTITY);
    let mut picture = renderer.new_picture(uvec2(4, 4), camera).unwrap();
    picture.set_guides(Guides::Still).unwrap();
    renderer.finish(&mut scene, &mut picture, 64).unwrap();
    let alphas = picture.read_alpha().unwrap();
    let colors = picture.read_guide(Guide::SurfaceColor).unwrap();
    for (alpha, seen) in alphas.into_iter().zip(colors) {
        assert!(alpha > 0.3 && alpha < 0.7, "{alpha}");
        assert!(seen.abs_diff_eq(alpha * color, 1e-3), "{seen} with {alpha}");
    }
}

/// The camera sees no more of the sky than what is meant for it. That hides what is behind.
#[test]
fn what_shines_from_far_away_is_solid() {
    let white = [255; 4 * 2];
    let picture = Texture {
        size: uvec2(2, 1),
        format: wgpu::TextureFormat::Rgba8Unorm,
        bytes: &white,
    };
    let camera = Camera::centered(DAffine3::IDENTITY, Projection::Perspective, 0.2, 1.0);
    let mut renderer = renderer(RaySearch::Software);
    // By default, there is black everywhere.
    let mut scene = renderer.new_scene().unwrap();
    let pixels = draw(&mut renderer, &mut scene, camera, 1);
    assert!(pixels.iter().all(|pixel| *pixel == (Vec3::ZERO, 1.0)));

    for what in ["seen", "unseen"] {
        let light = if what == "seen" { seen } else { unseen };
        let mut scene = over_nothing(&renderer, Vec3::ONE);
        let sun = LightForm::Sun {
            direction: Vec3::Z,
            angle: 0.2,
        };
        scene.add_light(light(sun, Vec3::X)).unwrap();
        let pixels = draw(&mut renderer, &mut scene, camera, 16);
        let middle = pixels[16 * 32 + 16];
        assert_eq!(pixels[0], (Vec3::ZERO, 0.0), "beside a sun that is {what}");
        let right = if what == "seen" {
            (Vec3::X, 1.0)
        } else {
            (Vec3::ZERO, 0.0)
        };
        assert_eq!(middle, right, "in a sun that is {what}");

        let dome = LightForm::Dome {
            picture: scene.add_texture(&picture).unwrap(),
            to_world: Mat3::IDENTITY,
        };
        scene.add_light(light(dome, Vec3::Y)).unwrap();
        let pixels = draw(&mut renderer, &mut scene, camera, 16);
        let right = if what == "seen" {
            (Vec3::Y, 1.0)
        } else {
            (Vec3::ZERO, 0.0)
        };
        assert_eq!(pixels[0], right, "in a sky with a picture that is {what}");
    }
}
