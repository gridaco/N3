//! Scenes that would keep the card busy for much too long, if nothing stopped them.

use glam::Vec4;

use super::lights::change;
use super::networks::add;
use super::*;
use crate::picture::{Exposed, FULL_LOAD};
use crate::renderer::steps::{SOURCES, Sources};
use crate::{Binary, Error, Light, LightForm, Network, Setting, Space, Step};

/// To find out how gray this is takes almost as long as a material may take.
const LABORIOUS_STEPS: u32 = 250 * 16 + 500;

fn laborious_gray() -> Material {
    let mut network = Network::default();
    let place = network.add(Step::Position(Space::Shape));
    let lacunarity = network.add(Step::value(2.0));
    let diminish = network.add(Step::value(0.5));
    let gray = network.add(Step::value(0.5));
    let mut darkest = gray;
    for _ in 0..250 {
        let noise = network.add(Step::Noise {
            place,
            octaves: 16,
            lacunarity,
            diminish,
        });
        darkest = network.add(Step::Binary(Binary::Minimum, darkest, noise));
    }
    let color = network.add(Step::Binary(Binary::Maximum, darkest, gray));
    network.set(Setting::BaseColor, color);
    Material {
        network,
        ..Material::matte(Vec3::ONE)
    }
}

fn large_square() -> Mesh {
    let points = [(-9.0, -9.0), (9.0, -9.0), (9.0, 9.0), (-9.0, 9.0)];
    let points = points.map(|(x, y)| vec3(x, y, 0.0)).to_vec();
    (points, vec![[0, 1, 2], [0, 2, 3]])
}

/// It is under a white sky.
fn square_of(renderer: &Renderer, material: Material) -> Scene {
    let mut scene = renderer.new_scene().unwrap();
    add(&mut scene, &large_square(), material);
    scene.set_sky(Sky::even(Vec3::ONE)).unwrap();
    scene
}

/// Everything it sees is the square, and white after it has turned around.
const AT_THE_SQUARE: Shot = Shot {
    eye: dvec3(0.0, 0.0, 4.0),
    target: DVec3::ZERO,
    half_width: 0.1,
    size: uvec2(1024, 512),
};
const AT_THE_SKY: Shot = Shot {
    target: dvec3(0.0, 0.0, 8.0),
    ..AT_THE_SQUARE
};

/// Nobody can know that the next slices are hundreds of times as much work as the last ones.
/// But the card notices.
#[test]
fn what_is_too_much_comes_in_smaller_pieces() {
    const SAMPLES: u32 = 2;
    let mut renderer = renderer(RaySearch::Software);
    let mut scene = square_of(&renderer, laborious_gray());
    let mut picture = renderer
        .new_picture(AT_THE_SKY.size, AT_THE_SKY.camera())
        .unwrap();
    picture.keep_layers(true).unwrap();
    picture.keep_masks(true).unwrap();
    renderer.finish(&mut scene, &mut picture, 16).unwrap();

    picture.set_camera(AT_THE_SQUARE.camera());
    let mut edition = None;
    let mut given_up = 0;
    loop {
        renderer
            .submit(&mut scene, &mut picture, FULL_LOAD, SAMPLES, true)
            .unwrap();
        // That of the first slices.
        edition.get_or_insert(picture.edition());
        if picture.oldest_slice().is_none() {
            break;
        }
        let everything = wgpu::PollType::wait_indefinitely();
        renderer.gpu.device.poll(everything).unwrap();
        for [most, work, waited] in picture.counted() {
            // Whoever is at work when the limit is reached stops soon after.
            assert!(work < most / 4 * 5, "{work} of {most}");
            if work < most {
                // Nobody sees more than one surface.
                let steps = LABORIOUS_STEPS..LABORIOUS_STEPS + 100;
                assert!(steps.contains(&waited), "{waited}");
            } else {
                given_up += 1;
            }
        }
    }
    assert!(given_up > 0);
    // Who has made something of the parts that are drawn again can see that they were.
    assert_ne!(Some(picture.edition()), edition);

    assert_eq!(picture.broken_samples(), 0);
    let colors = picture.read_color().unwrap();
    assert!(largest_error(&colors, Vec3::splat(0.5)) < 1e-5);
    for film in [picture.film(), picture.artwork()] {
        let film: Vec<Exposed> = renderer.gpu.read(film).unwrap();
        // Nothing is missing, and nothing is there twice.
        assert!(film.iter().all(|pixel| u32::from(pixel.samples) == SAMPLES));
    }
    let square = picture.read_first_hits().unwrap()[0].seen.unwrap();
    let mask = picture.read_mask(&[square]).unwrap();
    assert!(mask.iter().all(|mask| *mask == 1.0));
}

/// A pass ends with its slowest thread. So that one counts, whichever it is.
#[test]
fn everybody_waits_for_one_slow_pixel() {
    let shot = Shot {
        size: uvec2(8, 8),
        ..AT_THE_SQUARE
    };
    let mut renderer = renderer(RaySearch::Software);
    for slow in [uvec2(0, 0), uvec2(5, 2), uvec2(7, 7)] {
        let mut scene = square_of(&renderer, Material::matte(Vec3::ONE));
        // Right in front of the square, and as large as one pixel.
        let corner = |x: u32, y: u32| {
            let at = uvec2(x, y).as_vec2() / 8.0 - 0.5;
            vec3(at.x, -at.y, 0.0) * (2.0 * 4.0 * shot.half_width) + 0.001 * Vec3::Z
        };
        let UVec2 { x, y } = slow;
        let points = [(x, y + 1), (x + 1, y + 1), (x + 1, y), (x, y)];
        let points = points.map(|(x, y)| corner(x, y)).to_vec();
        let pixel = (points, vec![[0, 1, 2], [0, 2, 3]]);
        add(&mut scene, &pixel, laborious_gray());

        let mut picture = renderer.new_picture(shot.size, shot.camera()).unwrap();
        picture.set_place_in_pixel(Some(Vec2::ZERO));
        renderer
            .submit(&mut scene, &mut picture, FULL_LOAD, 1, true)
            .unwrap();
        let everything = wgpu::PollType::wait_indefinitely();
        renderer.gpu.device.poll(everything).unwrap();
        let counted = picture.counted();
        let [[_, _, waited]] = counted[..] else {
            panic!("{counted:?}");
        };
        let steps = LABORIOUS_STEPS..LABORIOUS_STEPS + 100;
        assert!(steps.contains(&waited), "{slow}: {waited}");
        let colors = picture.read_color().unwrap();
        let place = (slow.y * 8 + slow.x) as usize;
        assert!(colors[place].abs_diff_eq(Vec3::splat(0.5), 1e-5), "{slow}");
    }
}

/// Whoever is done with a ray takes the next one. With eight times as many rays every thread has
/// more to do, but nobody waits longer.
#[test]
fn nobody_waits_as_long_as_there_are_rays_for_all() {
    let mut renderer = renderer(RaySearch::Software);
    let mut scene = square_of(&renderer, Material::matte(Vec3::ONE));
    add(&mut scene, &ball(16), Material::matte(Vec3::ONE));
    let mut waited = |size: UVec2| {
        let shot = Shot {
            size,
            half_width: 0.4,
            ..AT_THE_SQUARE
        };
        let mut picture = renderer.new_picture(size, shot.camera()).unwrap();
        // From then on it is known that a whole sample is not too much at once.
        renderer.finish(&mut scene, &mut picture, 16).unwrap();
        renderer
            .submit(&mut scene, &mut picture, FULL_LOAD, 17, true)
            .unwrap();
        let everything = wgpu::PollType::wait_indefinitely();
        renderer.gpu.device.poll(everything).unwrap();
        let counted = picture.counted();
        assert_eq!(counted.len(), 1);
        counted[0][2]
    };
    let one_ray_each = waited(uvec2(256, 256));
    let eight_rays_each = waited(uvec2(1024, 512));
    assert!(
        eight_rays_each < 2 * one_ray_each,
        "{one_ray_each} {eight_rays_each}"
    );
}

/// Threads that have done enough take no more rays. If all of them stop, some rays are left, and
/// what they would have found must not be missing from the picture.
#[test]
fn rays_that_nobody_takes_come_back() {
    const SAMPLES: u32 = 4;
    let lazy = |source: &str| {
        let enough = "const ENOUGH_STEPS = MOST_STEPS / 4u;";
        assert_eq!(source.matches(enough).count(), 1);
        source.replace(enough, "const ENOUGH_STEPS = 1u;")
    };
    let draw = |sources, material| {
        let mut renderer = renderer(RaySearch::Software);
        change(&mut renderer, sources);
        let mut scene = square_of(&renderer, material);
        let mut picture = renderer
            .new_picture(AT_THE_SQUARE.size, AT_THE_SQUARE.camera())
            .unwrap();
        renderer.finish(&mut scene, &mut picture, SAMPLES).unwrap();
        assert_eq!(picture.broken_samples(), 0);
        let film: Vec<Exposed> = renderer.gpu.read(picture.film()).unwrap();
        assert!(film.iter().all(|pixel| u32::from(pixel.samples) == SAMPLES));
        let receipt: Vec<u32> = renderer.gpu.read(picture.receipt()).unwrap();
        assert!(*receipt.last().unwrap() > 0, "nothing was left");
        picture.read_color().unwrap()
    };
    // One ray for each thread, or one path that goes below. That is not enough for large slices.
    let search = &lazy(SOURCES.search);
    let matte = Material::matte(Vec3::splat(0.5));
    let colors = draw(Sources { search, ..SOURCES }, matte);
    assert!(largest_error(&colors, Vec3::splat(0.5)) < 1e-5);

    let walk_below = &lazy(SOURCES.walk_below);
    // All light that goes below this comes out again.
    let mut skin = Material::matte(Vec3::ONE);
    skin.settings.subsurface_weight = 1.0;
    skin.settings.subsurface_color = Vec3::ONE;
    let sources = Sources {
        walk_below,
        ..SOURCES
    };
    let colors = draw(sources, skin);
    let mean = colors.iter().sum::<Vec3>() / colors.len() as f32;
    assert!(mean.abs_diff_eq(Vec3::ONE, 0.002), "{mean}");
}

/// Nobody wants to see it any more, so it must not end up in what is drawn now.
#[test]
fn what_is_too_much_does_not_come_back_after_a_change() {
    let mut renderer = renderer(RaySearch::Software);
    let mut scene = square_of(&renderer, laborious_gray());
    let mut picture = renderer
        .new_picture(AT_THE_SKY.size, AT_THE_SKY.camera())
        .unwrap();
    renderer.finish(&mut scene, &mut picture, 16).unwrap();
    picture.set_camera(AT_THE_SQUARE.camera());
    renderer
        .submit(&mut scene, &mut picture, FULL_LOAD, 1, true)
        .unwrap();
    // The card is still at it.
    picture.set_camera(AT_THE_SKY.camera());
    renderer.finish(&mut scene, &mut picture, 1).unwrap();
    let colors = picture.read_color().unwrap();
    assert!(largest_error(&colors, Vec3::ONE) < 1e-5);
    let film: Vec<Exposed> = renderer.gpu.read(picture.film()).unwrap();
    assert!(film.iter().all(|pixel| pixel.samples == 1));
    let receipt: Vec<u32> = renderer.gpu.read(picture.receipt()).unwrap();
    let given_up = receipt.last().unwrap();
    assert!(*given_up > 0);
}

/// Every state is shown whole or not at all, also when the card gives up a part of it.
#[test]
fn a_surprise_is_shown_whole() {
    let mut renderer = renderer(RaySearch::Software);
    let mut scene = square_of(&renderer, laborious_gray());
    let mut live = renderer
        .new_live_picture(AT_THE_SKY.size, AT_THE_SKY.camera())
        .unwrap();
    for shot in [AT_THE_SKY, AT_THE_SQUARE] {
        live.set_camera(shot.camera());
        let mut shown = 0;
        for call in 0.. {
            assert!(call < 10_000, "it never comes");
            let budget = live.usual_budget(&scene);
            live.advance(&mut renderer, &mut scene, budget).unwrap();
            let everything = wgpu::PollType::wait_indefinitely();
            renderer.gpu.device.poll(everything).unwrap();
            let Some(best) = live.best() else {
                continue;
            };
            let colors = match best.read_color() {
                Err(Error::NotDrawnYet) => continue,
                colors => colors.unwrap(),
            };
            let is_sky = *best.camera() == AT_THE_SKY.camera();
            let color = if is_sky { 1.0 } else { 0.5 };
            assert!(largest_error(&colors, Vec3::splat(color)) < 1e-5);
            shown += u32::from(*best.camera() == shot.camera());
            if shown == 4 {
                break;
            }
        }
    }
}

/// So many lamps, all in the same place.
fn add_a_heap_of_lamps(scene: &mut Scene, count: u32) {
    let lamp = Light {
        form: LightForm::Ball {
            center: dvec3(0.0, 0.0, 2.0),
            radius: 1.0,
        },
        radiance: Vec3::ONE / count as f32,
        beam: None,
        seen_by_camera: false,
    };
    for _ in 0..count {
        scene.add_light(lamp).unwrap();
    }
}

/// Every ray that crosses one of these lamps crosses all, and wants to know how likely it was to
/// choose each.
#[test]
fn a_heap_of_lamps_is_not_too_much() {
    let shot = Shot {
        eye: dvec3(0.0, 0.0, 0.9),
        half_width: 0.01,
        size: uvec2(64, 64),
        ..AT_THE_SQUARE
    };
    let mut renderer = renderer(RaySearch::Software);
    let mut scene = square_of(&renderer, Material::matte(Vec3::ONE));
    scene.set_sky(Sky::default()).unwrap();
    add_a_heap_of_lamps(&mut scene, 1 << 11);
    let mut picture = renderer.new_picture(shot.size, shot.camera()).unwrap();
    renderer.finish(&mut scene, &mut picture, 64).unwrap();
    assert_eq!(picture.broken_samples(), 0);
    // They cover a quarter of what the floor sees of the sky, as the cosine weighs it.
    let colors = picture.read_color().unwrap();
    let mean = colors.iter().sum::<Vec3>() / colors.len() as f32;
    assert!((mean / 0.25 - 1.0).abs().max_element() < 0.003, "{mean}");
}

/// It has a network that looks through a list of 2,000 names in each of its steps.
fn add_with_a_long_list(scene: &mut Scene, mesh: &Mesh, setting: Setting, to_world: DAffine3) {
    let mut network = Network::default();
    let mut sum = network.add(Step::value(1.0));
    for _ in 0..50 {
        let missing = network.add(Step::Named {
            name: "missing".into(),
            otherwise: Vec4::ONE,
        });
        sum = network.add(Step::Binary(Binary::Add, sum, missing));
    }
    network.set(setting, sum);
    let names: Vec<String> = (0..2000).map(|i| i.to_string()).collect();
    let nothing = NamedValues::One(Values::Everywhere(0.0));
    let named: Vec<_> = names.iter().map(|name| (&**name, nothing)).collect();
    let shape = Shape {
        points: &mesh.0,
        triangles: &mesh.1,
        normals: None,
        named: &named,
    };
    let mut material = Material::matte(Vec3::ONE);
    material.settings.emission_luminance = 1.0;
    let object = Object {
        shape: scene.add_shape(&shape).unwrap(),
        material: (scene.add_material(Material {
            network,
            ..material
        }))
        .unwrap(),
        to_world,
    };
    scene.add_object(object).unwrap();
}

/// Some things take so long that nobody can wait for the answer. The picture says so.
#[test]
fn what_has_no_end_is_left_out() {
    let mut renderer = renderer(RaySearch::Software);
    // A ray has to visit all of these before it knows which is closest.
    let mut heap = square_of(&renderer, Material::matte(Vec3::ONE));
    let one = add(&mut heap, &ball(8), Material::matte(Vec3::ONE));
    let one = *heap.object(one).unwrap();
    for _ in 0..1 << 14 {
        heap.add_object(one).unwrap();
    }
    let mut list = renderer.new_scene().unwrap();
    add_with_a_long_list(&mut list, &ball(8), Setting::BaseColor, DAffine3::IDENTITY);
    // Every ray crosses all of these, and what it finds behind them would be too dark if it did
    // not know about some.
    let mut lamps = square_of(&renderer, Material::matte(Vec3::ONE));
    add_a_heap_of_lamps(&mut lamps, 1 << 14);

    for scene in [&mut heap, &mut list, &mut lamps] {
        let shot = Shot {
            size: uvec2(8, 8),
            ..AT_THE_SQUARE
        };
        let mut picture = renderer.new_picture(shot.size, shot.camera()).unwrap();
        renderer.finish(scene, &mut picture, 1).unwrap();
        assert_eq!(picture.broken_samples(), 64);
        assert_eq!(picture.samples(), 1);
        assert_eq!(picture.read_color().unwrap(), [Vec3::ZERO; 64]);
    }
}

/// The light of such a thing is missing where it shines, even if no path comes along there.
#[test]
fn what_glows_without_end_spoils_the_sample() {
    let mut renderer = renderer(RaySearch::Software);
    let mut scene = square_of(&renderer, Material::matte(Vec3::ONE));
    scene.set_sky(Sky::default()).unwrap();
    let above = DAffine3::from_translation(dvec3(0.0, 0.0, 9.0));
    add_with_a_long_list(&mut scene, &large_square(), Setting::EmissionColor, above);
    let shot = Shot {
        size: uvec2(8, 8),
        ..AT_THE_SQUARE
    };
    let mut picture = renderer.new_picture(shot.size, shot.camera()).unwrap();
    // Paths end at the square, and only ask how much light arrives.
    picture.set_bounces(0);
    renderer.finish(&mut scene, &mut picture, 1).unwrap();
    assert_eq!(picture.broken_samples(), 64);
}

/// Only the lamp behind such a thing cannot be reached, and the path itself goes on. But without
/// this lamp the sample would be too dark, so all of it is left out.
#[test]
fn a_lamp_behind_something_without_end_spoils_the_sample() {
    let mut renderer = renderer(RaySearch::Software);
    let mut scene = square_of(&renderer, Material::matte(Vec3::ONE));
    // Far above the camera light falls between two small sails, 16,384 times in the same place.
    let sail = |x: f32| {
        [
            vec3(x, -1.0, 100.0),
            vec3(x, 1.0, 100.0),
            vec3(x, 0.0, 101.0),
        ]
    };
    let sails = ([sail(-1.0), sail(1.0)].concat(), vec![[0, 1, 2], [3, 4, 5]]);
    let one = add(&mut scene, &sails, Material::matte(Vec3::ONE));
    let one = *scene.object(one).unwrap();
    for _ in 0..1 << 14 {
        scene.add_object(one).unwrap();
    }
    // What leaves the square meets a ceiling, unless it goes through the opening in its middle.
    let corners = [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)];
    let around = |size: f32| corners.map(|(x, y)| vec3(size * x, size * y, 5.0));
    let ceiling = [around(0.5), around(1000.0)].concat();
    let sides = (0..4).flat_map(|k| {
        let next = (k + 1) % 4;
        [[k, next, 4 + next], [k, 4 + next, 4 + k]]
    });
    add(
        &mut scene,
        &(ceiling, sides.collect()),
        Material::matte(Vec3::ONE),
    );
    let sun = Light {
        form: LightForm::Sun {
            direction: Vec3::NEG_Z,
            angle: 0.001,
        },
        radiance: Vec3::ONE,
        beam: None,
        seen_by_camera: false,
    };
    scene.add_light(sun).unwrap();

    let shot = Shot {
        size: uvec2(8, 8),
        ..AT_THE_SQUARE
    };
    let mut picture = renderer.new_picture(shot.size, shot.camera()).unwrap();
    renderer.finish(&mut scene, &mut picture, 1).unwrap();
    assert_eq!(picture.broken_samples(), 64);
    assert_eq!(picture.read_color().unwrap(), [Vec3::ZERO; 64]);
}
