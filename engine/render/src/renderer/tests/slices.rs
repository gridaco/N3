//! How many paths a slice has must not show.

use std::time::Duration;

use super::holes::sheet;
use super::lights::unseen;
use super::materials::add;
use super::*;
use crate::{Binary, LightForm, OpenPbr, Setting, Space, Step, Unary};

/// Has as many pixels as a slice may have paths. Much of it shows only the sky.
const SHOT: Shot = Shot {
    eye: dvec3(0.0, 1.0, 5.0),
    target: DVec3::ZERO,
    half_width: 0.9,
    size: uvec2(1024, 512),
};

/// A matte ball and a shiny one on a floor, with a lamp above them.
fn balls_on_a_floor(renderer: &Renderer) -> Scene {
    let shiny = Material {
        settings: OpenPbr::default(),
        ..Default::default()
    };
    let at = |x, y, z| DAffine3::from_translation(dvec3(x, y, z));
    let floor = DAffine3::from_scale_rotation_translation(
        DVec3::splat(3.0),
        glam::DQuat::from_rotation_x(-0.5 * std::f64::consts::PI),
        dvec3(0.0, -1.0, 0.0),
    );
    let mut scene = renderer.new_scene().unwrap();
    add(
        &mut scene,
        &ball(64),
        Material::matte(Vec3::splat(0.7)),
        at(-1.2, 0.0, 0.0),
    );
    add(&mut scene, &ball(64), shiny, at(1.2, 0.0, 0.0));
    add(
        &mut scene,
        &sheet(),
        Material::matte(Vec3::splat(0.5)),
        floor,
    );
    let lamp = LightForm::Rectangle {
        center: dvec3(0.0, 3.0, 1.0),
        right: Vec3::Z,
        up: Vec3::X,
    };
    scene.add_light(unseen(lamp, Vec3::splat(5.0))).unwrap();
    scene.set_sky(Sky::even(Vec3::splat(0.2))).unwrap();
    scene
}

/// Hangs up a cloth in front of the balls. It has round holes, and between them it lets half of
/// the light through.
fn hang_up_a_net(scene: &mut Scene) {
    let mut net = Material::matte(Vec3::splat(0.6));
    let place = net.network.add(Step::Position(Space::Shape));
    let often = net.network.add(Step::value(20.0));
    let place = net
        .network
        .add(Step::Binary(Binary::Multiply, place, often));
    let wave = net.network.add(Step::Unary(Unary::Sine, place));
    let [x, y] = [0, 1].map(|axis| net.network.add(Step::Pick(wave, [axis; 4])));
    let both = net.network.add(Step::Binary(Binary::Multiply, x, y));
    let half = net.network.add(Step::value(0.5));
    let there = net.network.add(Step::Binary(Binary::Minimum, both, half));
    net.network.set(Setting::GeometryOpacity, there);
    let place = DAffine3::from_translation(dvec3(0.0, 0.0, 1.8));
    add(scene, &sheet(), net, place);
}

/// Puts a small ball that glows in front of the others.
fn light_a_bulb(scene: &mut Scene) {
    let bulb = Material {
        settings: OpenPbr {
            emission_luminance: 20.0,
            ..Default::default()
        },
        ..Default::default()
    };
    let small = DAffine3::from_scale(DVec3::splat(0.1));
    let place = DAffine3::from_translation(dvec3(0.0, 0.5, 1.2)) * small;
    add(scene, &ball(16), bulb, place);
}

/// Puts colored glass in front of the balls, and more of it around the shiny one.
fn pour_a_drink(scene: &mut Scene) {
    pour(scene, 0.0);
}

/// The same, but cloudy.
fn pour_milk(scene: &mut Scene) {
    pour(scene, 0.3);
}

fn pour(scene: &mut Scene, scatter: f32) {
    let drink = |color: Vec3| Material {
        settings: OpenPbr {
            transmission_weight: 1.0,
            transmission_color: color,
            transmission_depth: 0.5,
            transmission_scatter: Vec3::splat(scatter),
            ..Default::default()
        },
        ..Default::default()
    };
    let around = |size: f64, x: f64, z: f64| {
        DAffine3::from_translation(dvec3(x, 0.0, z)) * DAffine3::from_scale(DVec3::splat(size))
    };
    add(
        scene,
        &ball(64),
        drink(vec3(0.9, 0.3, 0.2)),
        around(1.1, 1.2, 0.0),
    );
    add(
        scene,
        &cube(),
        drink(vec3(0.2, 0.6, 0.9)),
        around(0.8, 0.5, 1.4),
    );
}

/// Puts something of wax in front of the balls.
fn light_a_candle(scene: &mut Scene) {
    let wax = Material {
        settings: OpenPbr {
            subsurface_weight: 0.9,
            subsurface_color: vec3(0.9, 0.8, 0.5),
            subsurface_radius: 0.2,
            ..Default::default()
        },
        ..Default::default()
    };
    let small = DAffine3::from_scale(dvec3(0.3, 1.2, 0.3));
    let place = DAffine3::from_translation(dvec3(-0.4, -0.4, 1.0)) * small;
    add(scene, &cube(), wax, place);
}

fn hang_a_hair(scene: &mut Scene) {
    let shape = scene
        .add_curves(&super::curves::wire(&[0.1, 0.02]))
        .unwrap();
    let material = scene
        .add_material(Material::hair(vec3(0.2, 0.5, 0.9)))
        .unwrap();
    scene
        .add_object(Object {
            shape,
            material,
            to_world: DAffine3::from_translation(dvec3(0., 0., 1.5)),
        })
        .unwrap();
}

/// Threads that search take one ray after the other. No ray gets lost, and none counts twice,
/// whether each has a thread of its own or many share one.
#[test]
fn slices_of_all_sizes_draw_the_same() {
    type Change = fn(&mut Scene);
    let changes: [(&str, &[Change]); 7] = [
        ("solid", &[]),
        ("a net", &[hang_up_a_net]),
        ("a bulb", &[light_a_bulb]),
        ("a drink", &[pour_a_drink]),
        ("milk", &[pour_milk]),
        ("a candle", &[light_a_candle]),
        (
            "everything",
            &[hang_up_a_net, light_a_bulb, pour_milk, light_a_candle],
        ),
    ];
    for search in searches() {
        let mut renderer = renderer(search);
        let hair: (&str, &[Change]) = ("a hair", &[hang_a_hair]);
        let extra = (search == RaySearch::Software).then_some(hair);
        for (what, changes) in changes.into_iter().chain(extra) {
            let mut scene = balls_on_a_floor(&renderer);
            for change in changes {
                change(&mut scene);
            }
            let new_picture = |renderer: &mut Renderer| {
                let mut picture = renderer.new_picture(SHOT.size, SHOT.camera()).unwrap();
                picture.set_bounces(4);
                picture
            };
            let film = |renderer: &Renderer, picture: &Picture| -> Vec<[u32; 4]> {
                assert_eq!((picture.samples(), picture.broken_samples()), (1, 0));
                renderer.gpu.read(picture.film()).unwrap()
            };
            let everything = wgpu::PollType::wait_indefinitely();

            // A real warm-up leaves a used film, but a busy card may have learned to split
            // even this picture. Start the comparison at a known pace.
            let mut large = new_picture(&mut renderer);
            renderer.finish(&mut scene, &mut large, 8).unwrap();
            large.set_seed(1);
            large.use_pace_after_sky();
            renderer
                .submit(&mut scene, &mut large, Duration::from_millis(1000), 1, true)
                .unwrap();
            renderer.gpu.device.poll(everything.clone()).unwrap();
            let counted = large.counted();
            assert_eq!(counted.len(), 1, "{search:?}, {what}");
            let [limit, work, _] = counted[0];
            assert!(work < limit, "{search:?}, {what}: {work} of {limit}");
            let at_once = film(&renderer, &large);

            // Without any time, there is only the least progress that a slice may be.
            let mut small = new_picture(&mut renderer);
            small.set_seed(1);
            let mut slices = 0;
            while small.samples() == 0 {
                renderer
                    .submit(&mut scene, &mut small, Duration::ZERO, 1, true)
                    .unwrap();
                renderer.gpu.device.poll(everything.clone()).unwrap();
                slices += small.counted().len();
            }
            assert!(slices >= 500, "{slices}");
            let in_pieces = film(&renderer, &small);
            let differ = std::iter::zip(&at_once, &in_pieces).filter(|(a, b)| a != b);
            assert_eq!(differ.count(), 0, "{search:?}, {what}");
        }
    }
}
