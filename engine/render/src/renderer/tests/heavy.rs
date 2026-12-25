//! Scenes that would keep the card busy for much too long, if nothing stopped them.

use glam::Vec4;

use super::networks::add;
use super::*;
use crate::picture::FULL_LOAD;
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

/// A large square under a white sky.
fn square_of(renderer: &Renderer, material: Material) -> Scene {
    let points = [(-9.0, -9.0), (9.0, -9.0), (9.0, 9.0), (-9.0, 9.0)];
    let points = points.map(|(x, y)| vec3(x, y, 0.0)).to_vec();
    let mut scene = renderer.new_scene().unwrap();
    add(&mut scene, &(points, vec![[0, 1, 2], [0, 2, 3]]), material);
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
    renderer.finish(&mut scene, &mut picture, 16).unwrap();

    picture.set_camera(AT_THE_SQUARE.camera());
    let edition = picture.edition();
    let mut given_up = 0;
    loop {
        renderer
            .submit(&mut scene, &mut picture, FULL_LOAD, SAMPLES, true)
            .unwrap();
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
    assert_ne!(picture.edition(), edition);

    assert_eq!(picture.broken_samples(), 0);
    let colors = picture.read_color().unwrap();
    assert!(largest_error(&colors, Vec3::splat(0.5)) < 1e-5);
    let film: Vec<[f32; 4]> = renderer.gpu.read(picture.film()).unwrap();
    // Nothing is missing, and nothing is there twice.
    assert!(film.iter().all(|pixel| pixel[3] == SAMPLES as f32));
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
    let film: Vec<[f32; 4]> = renderer.gpu.read(picture.film()).unwrap();
    assert!(film.iter().all(|pixel| pixel[3] == 1.0));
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

/// As many lamps as there may be, all in the same place. Every ray that crosses one of them
/// crosses all, and wants to know how likely it was to choose each.
#[test]
fn a_heap_of_lamps_is_not_too_much() {
    const COUNT: u32 = 1 << 14;
    let lamp = Light {
        form: LightForm::Ball {
            center: dvec3(0.0, 0.0, 2.0),
            radius: 1.0,
        },
        radiance: Vec3::ONE / COUNT as f32,
        beam: None,
        seen_by_camera: false,
    };
    let shot = Shot {
        eye: dvec3(0.0, 0.0, 0.9),
        half_width: 0.01,
        size: uvec2(64, 64),
        ..AT_THE_SQUARE
    };
    let mut renderer = renderer(RaySearch::Software);
    let mut scene = square_of(&renderer, Material::matte(Vec3::ONE));
    scene.set_sky(Sky::default()).unwrap();
    for _ in 0..COUNT {
        scene.add_light(lamp).unwrap();
    }
    let mut picture = renderer.new_picture(shot.size, shot.camera()).unwrap();
    renderer.finish(&mut scene, &mut picture, 64).unwrap();
    assert_eq!(picture.broken_samples(), 0);
    // They cover a quarter of what the floor sees of the sky, as the cosine weighs it.
    let colors = picture.read_color().unwrap();
    let mean = colors.iter().sum::<Vec3>() / colors.len() as f32;
    assert!((mean / 0.25 - 1.0).abs().max_element() < 0.003, "{mean}");
}

/// Some things take so long that nobody can wait for the answer. The picture says so.
#[test]
fn what_has_no_end_is_left_out() {
    let mut renderer = renderer(RaySearch::Software);
    // A ray has to visit all of these before it knows which is closest.
    let mut heap = square_of(&renderer, Material::matte(Vec3::ONE));
    let one = add(&mut heap, &ball(8), Material::matte(Vec3::ONE));
    let one = *heap.object(one).unwrap();
    for _ in 0..1 << 16 {
        heap.add_object(one).unwrap();
    }
    // Here every step looks through all the names.
    let mut network = Network::default();
    let mut sum = network.add(Step::value(1.0));
    for _ in 0..150 {
        let missing = network.add(Step::Named {
            name: "missing".into(),
            otherwise: Vec4::ONE,
        });
        sum = network.add(Step::Binary(Binary::Add, sum, missing));
    }
    network.set(Setting::BaseColor, sum);
    let names: Vec<String> = (0..2000).map(|i| i.to_string()).collect();
    let nothing = NamedValues::One(Values::Everywhere(0.0));
    let named: Vec<_> = names.iter().map(|name| (&**name, nothing)).collect();
    let mut list = renderer.new_scene().unwrap();
    let (points, triangles) = ball(8);
    let shape = Shape {
        points: &points,
        triangles: &triangles,
        normals: None,
        named: &named,
    };
    let material = Material {
        network,
        ..Material::matte(Vec3::ONE)
    };
    let object = Object {
        shape: list.add_shape(&shape).unwrap(),
        material: list.add_material(material).unwrap(),
        to_world: DAffine3::IDENTITY,
    };
    list.add_object(object).unwrap();

    for scene in [&mut heap, &mut list] {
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
