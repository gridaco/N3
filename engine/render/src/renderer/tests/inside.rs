//! Light on its way through things.

use glam::DQuat;

use super::floor::{FloorPicture, Off, floor};
use super::holes::{glowing, sheet};
use super::lights::{Way, renderer_that_finds, seen, unseen};
use super::materials::{add, made_of};
use super::roles::seen_by;
use super::skin::both;
use super::*;
use crate::{Lens, LightForm, ObjectId, OpenPbr, Projection, Rays, Role, Setting, Space, Step};

/// A box of colored or cloudy glass. Its surface neither mirrors nor bends light, so that everybody
/// knows where the light goes.
#[derive(Debug, Clone, Copy)]
pub(super) struct Block {
    pub low: DVec3,
    pub high: DVec3,
    /// How much light is lost in it on every meter, and how much turns.
    pub absorption: Vec3,
    pub scattering: Vec3,
    /// Where to it turns, as a mean cosine.
    pub anisotropy: f32,
}

impl Block {
    /// Light does not turn in there.
    pub fn around(center: DVec3, size: DVec3, absorption: Vec3) -> Self {
        Self {
            low: center - 0.5 * size,
            high: center + 0.5 * size,
            absorption,
            scattering: Vec3::ZERO,
            anisotropy: 0.0,
        }
    }

    pub fn settings(&self) -> OpenPbr {
        let extinction = self.absorption + self.scattering;
        // The color is what is left after this way, and it may not be too dark.
        let depth = 1.0 / extinction.max_element().max(1.0);
        OpenPbr {
            transmission_weight: 1.0,
            transmission_color: (-depth * extinction).exp(),
            transmission_depth: depth,
            transmission_scatter: depth * self.scattering,
            transmission_scatter_anisotropy: self.anisotropy,
            specular_weight: 0.0,
            specular_roughness: 0.0,
            ..Default::default()
        }
    }

    pub fn add_to(&self, scene: &mut Scene, settings: OpenPbr) -> ObjectId {
        let middle = 0.5 * (self.low + self.high);
        let size = self.high - self.low;
        let to_world = DAffine3::from_scale_rotation_translation(size, DQuat::IDENTITY, middle);
        add(scene, &cube(), made_of(settings), to_world)
    }

    /// How far it is from there to where a ray goes in, and to where it gets out again.
    pub fn crossing(&self, from: DVec3, direction: DVec3) -> Option<[f64; 2]> {
        let [a, b] = [self.low, self.high].map(|corner| (corner - from) / direction);
        let into = a.min(b).max_element().max(0.0);
        let out = a.max(b).min_element();
        (into < out).then_some([into, out])
    }

    /// What is left of light that goes so far.
    fn left(&self, from: DVec3, direction: DVec3, way: f64) -> Vec3 {
        let [into, out] = self.crossing(from, direction).unwrap_or_default();
        let inside = (out.min(way) - into).max(0.0);
        (-self.absorption * inside as f32).exp()
    }
}

/// What is left of light after a way through all of them.
fn left_of_light(blocks: &[Block], from: DVec3, direction: DVec3, way: f64) -> Vec3 {
    let shares = blocks.iter().map(|block| block.left(from, direction, way));
    shares.product()
}

/// Whatever is around light takes its share, on all of its way through it, also if something
/// else is there as well.
#[test]
fn everything_around_light_takes_its_share() {
    // One of the colors loses nothing anywhere, so no path ends early, and nothing is noisy.
    let red = vec3(0.1, 0.0, 0.9);
    let blue = vec3(0.7, 0.0, 0.3);
    let at = |x: f64, y: f64, z: f64, size: f64, absorption: Vec3| {
        Block::around(dvec3(x, y, z), DVec3::splat(size), absorption)
    };
    let one = at(0.0, 0.0, 0.0, 2.0, red);
    // A path has room for four of them. Nothing but its own wall tells it about the last one.
    let five = (0..5).map(|i| {
        let (size, color) = (
            2.0 - 0.3 * f64::from(i),
            if i % 2 == 0 { red } else { blue },
        );
        at(0.1 * f64::from(i), 0.0, 0.0, size, 0.4 * color)
    });
    let scenes = [
        ("one", vec![one]),
        ("one in another", vec![one, at(0.2, -0.1, 0.3, 1.2, blue)]),
        ("two that overlap", vec![one, at(0.8, 0.3, 0.5, 1.6, blue)]),
        ("five in each other", five.collect()),
    ];
    // In all of them, but not in the last one of the five.
    let stone = at(-0.3, 0.2, 0.1, 0.3, Vec3::ZERO);
    let (sky, glow) = (vec3(1.0, 0.8, 0.9), vec3(0.5, 2.0, 1.5));
    let glowing = OpenPbr {
        base_weight: 0.0,
        specular_weight: 0.0,
        emission_luminance: 1.0,
        emission_color: glow,
        ..Default::default()
    };
    let outside = Shot {
        eye: dvec3(1.6, 1.3, 4.0),
        target: dvec3(0.1, 0.0, 0.0),
        half_width: 0.4,
        size: uvec2(128, 128),
    };
    // Around this one are all but the last of the five.
    let inside = Shot {
        eye: dvec3(0.1, 0.05, 0.5),
        target: dvec3(-0.3, 0.2, 0.1),
        half_width: 0.8,
        ..outside
    };
    for search in searches() {
        let mut renderer = renderer(search);
        for (name, blocks) in &scenes {
            let mut scene = renderer.new_scene().unwrap();
            scene.set_sky(Sky::even(sky)).unwrap();
            stone.add_to(&mut scene, glowing);
            for block in blocks {
                block.add_to(&mut scene, block.settings());
            }
            for shot in [&outside, &inside] {
                let (colors, _) = shot.draw(&mut renderer, &mut scene, 16, 64);
                let right = |place: Vec2| {
                    let direction = shot.ahead(place).normalize();
                    let (way, light) = match stone.crossing(shot.eye, direction) {
                        Some([into, _]) => (into, glow),
                        None => (f64::INFINITY, sky),
                    };
                    light * left_of_light(blocks, shot.eye, direction, way)
                };
                let (compared, wrong) = compare(shot, &colors, right, 0.02);
                assert!(compared > 10_000, "{name}: only {compared} pixels");
                assert!(wrong.is_empty(), "{search:?}, {name}: {wrong:?}");
            }
        }
    }
}

/// Things can have parts that stick in each other. Light that is in several of them is in the thing
/// only once.
#[test]
fn parts_of_one_thing_count_once() {
    let absorption = vec3(0.1, 0.0, 0.3);
    let settings = Block::around(DVec3::ZERO, DVec3::ONE, absorption).settings();
    let part = |size: f32| {
        let (points, triangles) = cube();
        (points.into_iter().map(|p| size * p).collect(), triangles)
    };
    // From -2 to 3.
    let parts = both(part(4.0), part(3.0), 1.5 * Vec3::Z);
    let shot = Shot {
        eye: dvec3(0.0, 0.0, 8.0),
        target: DVec3::ZERO,
        half_width: 0.1,
        size: uvec2(32, 32),
    };
    for search in searches() {
        let mut renderer = renderer(search);
        let mut scene = renderer.new_scene().unwrap();
        scene.set_sky(Sky::even(Vec3::ONE)).unwrap();
        add(&mut scene, &parts, made_of(settings), DAffine3::IDENTITY);
        let (colors, _) = shot.draw(&mut renderer, &mut scene, 8, 64);
        let off = largest_error(&colors, (-5.0 * absorption).exp());
        assert!(off < 0.01, "{search:?}: off by {off}");
    }
}

/// What a pixel shows, and what it should.
type Wrong = (usize, Vec3, Vec3);

/// Compares the pixels whose samples all see nearly the same. Returns how many those are, and which
/// of them are off by more than is allowed.
fn compare(
    shot: &Shot,
    colors: &[Vec3],
    right: impl Fn(Vec2) -> Vec3,
    allowed: f32,
) -> (usize, Vec<Wrong>) {
    let mut wrong = Vec::new();
    let mut compared = 0;
    for (i, &ours) in colors.iter().enumerate() {
        let middle = shot.middle_of(i);
        let all = right(middle);
        // Samples land up to a pixel and a half from the middle.
        let corners = [(-1.5, -1.5), (1.5, -1.5), (1.5, 1.5), (-1.5, 1.5)];
        let is_even = |&(x, y): &(f32, f32)| right(middle + vec2(x, y)).abs_diff_eq(all, 0.04);
        if corners.iter().all(is_even) {
            compared += 1;
            if !ours.abs_diff_eq(all, allowed) {
                wrong.push((i, ours, all));
            }
        }
    }
    (compared, wrong)
}

/// Light that comes to a point of a floor: from where, how far away, and how much of it.
type Arriving = (DVec3, f64, f32);

/// From a sky of one nit.
fn from_the_sky() -> Vec<Arriving> {
    const RINGS: u32 = 64;
    let directions = (0..RINGS * RINGS).map(|i| {
        let share = f64::from(i / RINGS) + 0.5;
        let turn = std::f64::consts::TAU * (f64::from(i % RINGS) + 0.5) / f64::from(RINGS);
        // Evenly by what they bring to the floor.
        let across = (share / f64::from(RINGS)).sqrt();
        let direction = dvec3(
            across * turn.cos(),
            (1.0 - across * across).sqrt(),
            across * turn.sin(),
        );
        (direction, f64::INFINITY, 1.0 / (RINGS * RINGS) as f32)
    });
    directions.collect()
}

/// From a ball of one nit.
fn from_a_ball(point: DVec3, center: DVec3, radius: f64) -> Vec<Arriving> {
    let directions = towards_a_ball(point, center, radius, 24).into_iter();
    directions
        .map(|(direction, way, angle)| (direction, way, direction.y as f32 * angle / PI))
        .collect()
}

/// So many times so many directions to a ball. Each comes with the way to it, and with the solid
/// angle that it stands for.
pub(super) fn towards_a_ball(
    point: DVec3,
    center: DVec3,
    radius: f64,
    side: u32,
) -> Vec<(DVec3, f64, f32)> {
    let away = (center - point).length();
    let axis = (center - point) / away;
    let (right, up) = axis.any_orthonormal_pair();
    let least = (1.0 - (radius / away).powi(2)).sqrt();
    let solid_angle = std::f64::consts::TAU * (1.0 - least) / f64::from(side * side);
    let towards = |[u, v]: [f64; 2]| {
        let along = 1.0 - u * (1.0 - least);
        let across = (1.0 - along * along).sqrt();
        let turn = std::f64::consts::TAU * v;
        let direction = along * axis + across * (turn.cos() * right + turn.sin() * up);
        let inside = (radius * radius - (away * across).powi(2)).max(0.0);
        (direction, away * along - inside.sqrt(), solid_angle as f32)
    };
    cells(side).map(towards).collect()
}

/// From a flat square of one nit that lies there and shines down.
fn from_a_panel(point: DVec3, center: DVec3, size: f64) -> Vec<Arriving> {
    const SIDE: u32 = 24;
    let area = (size * size / f64::from(SIDE * SIDE)) as f32;
    let from_cell = |[x, z]: [f64; 2]| {
        let way = center - point + size * dvec3(x - 0.5, 0.0, z - 0.5);
        let distance = way.length();
        let height = (way.y / distance) as f32;
        let share = height * height * area / (PI * (distance * distance) as f32);
        (way / distance, distance, share)
    };
    cells(SIDE).map(from_cell).collect()
}

/// The middles of so many times so many cells of a square.
fn cells(side: u32) -> impl Iterator<Item = [f64; 2]> {
    (0..side * side)
        .map(move |i| [i / side, i % side].map(|i| (f64::from(i) + 0.5) / f64::from(side)))
}

/// A white floor of four by four meters at height zero that something is around, and the view of
/// a camera above it.
const DEEP_FLOOR: Shot = Shot {
    eye: dvec3(0.3, 4.0, 2.4),
    target: dvec3(0.0, 0.0, 0.1),
    half_width: 0.26,
    size: uvec2(96, 64),
};

fn small_floor() -> (Mesh, DAffine3) {
    (floor(), DAffine3::from_scale(DVec3::splat(0.04)))
}

/// On its way to a floor in colored glass and back to the camera, light fades, however it was
/// found.
#[test]
fn a_floor_in_colored_glass() {
    let around = |size: DVec3, absorption| Block::around(dvec3(0.0, 0.6, 0.0), size, absorption);
    let blocks = [
        around(dvec3(6.0, 2.4, 6.0), vec3(0.1, 0.5, 0.9)),
        around(dvec3(5.0, 1.8, 5.0), vec3(0.6, 0.3, 0.0)),
    ];
    // Beside what the camera sees.
    let (center, size) = (dvec3(-1.75, 0.7, 0.2), 0.3);
    let lamp = LightForm::Ball {
        center,
        radius: size as f32,
    };
    let glowing = OpenPbr {
        base_weight: 0.0,
        specular_weight: 0.0,
        emission_luminance: 1.0,
        ..Default::default()
    };
    let panel =
        DAffine3::from_translation(center) * DAffine3::from_scale(DVec3::splat(size / 100.0));
    let precise = Off {
        total: 0.003,
        typical: 0.015,
        worst: 0.08,
    };
    let noisy = Off {
        total: 0.015,
        typical: 0.5,
        worst: 5.0,
    };
    let cases = [
        ("a sky", Way::Both, precise),
        ("a lamp", Way::Both, precise),
        ("a lamp", Way::Chosen, precise),
        ("a lamp", Way::Met, noisy),
        ("a panel", Way::Both, precise),
        ("a panel", Way::Chosen, precise),
        ("a panel", Way::Met, noisy),
    ];
    let shot = DEEP_FLOOR;
    let from_sky = from_the_sky();
    for search in searches() {
        for (light, way, limits) in &cases {
            let mut renderer = renderer_that_finds(*way, search);
            let (mesh, to_world) = small_floor();
            let mut scene = scene_with(&renderer, &mesh, None, Vec3::ONE, to_world);
            for block in blocks {
                block.add_to(&mut scene, block.settings());
            }
            match *light {
                "a sky" => scene.set_sky(Sky::even(Vec3::ONE)).unwrap(),
                "a lamp" => drop(scene.add_light(unseen(lamp, Vec3::ONE)).unwrap()),
                _ => drop(add(&mut scene, &floor(), made_of(glowing), panel)),
            }
            let right = FloorPicture::new(&shot, |point| {
                let arriving = match *light {
                    "a sky" => from_sky.clone(),
                    "a lamp" => from_a_ball(point, center, size),
                    _ => from_a_panel(point, center, size),
                };
                let light = arriving.into_iter().map(|(direction, way, share)| {
                    share * left_of_light(&blocks, point, direction, way)
                });
                let to_eye = shot.eye - point;
                let way = to_eye.length();
                light.sum::<Vec3>() * left_of_light(&blocks, point, to_eye / way, way)
            });
            // Paths that carry little end early, so what is seen through both is noisy.
            let samples = if *light == "a sky" { 4096 } else { 1024 };
            let (colors, _) = shot.draw(&mut renderer, &mut scene, 8, samples);
            let off = right.compare(&colors);
            assert!(off.within(limits), "{search:?}, {light}, {way:?}: {off:?}");
        }
    }
}

/// On a wide plain, rays start a little above the ground. What is in that gap takes its share of the
/// light, too.
#[test]
fn light_fades_right_above_a_wide_plain() {
    let drink = Block::around(
        dvec3(0.0, 0.3, 0.0),
        dvec3(3.0, 1.0, 3.0),
        vec3(1.0, 8.0, 20.0),
    );
    let (center, radius) = (dvec3(0.0, 0.5, 0.0), 0.1);
    let shot = Shot {
        eye: dvec3(0.3, 0.3, 0.3),
        target: DVec3::ZERO,
        half_width: 0.3,
        size: uvec2(64, 48),
    };
    let mut renderer = renderer(RaySearch::Software);
    let plain = DAffine3::from_scale(DVec3::splat(10.0));
    let mut scene = scene_with(&renderer, &floor(), None, Vec3::ONE, plain);
    drink.add_to(&mut scene, drink.settings());
    let lamp = LightForm::Ball {
        center,
        radius: radius as f32,
    };
    scene.add_light(unseen(lamp, Vec3::splat(100.0))).unwrap();
    let right = FloorPicture::new(&shot, |point| {
        let arriving = from_a_ball(point, center, radius).into_iter();
        let light = arriving
            .map(|(direction, way, share)| share * left_of_light(&[drink], point, direction, way));
        let to_eye = shot.eye - point;
        let way = to_eye.length();
        100.0 * light.sum::<Vec3>() * left_of_light(&[drink], point, to_eye / way, way)
    });
    let (colors, _) = shot.draw(&mut renderer, &mut scene, 1, 1024);
    let off = right.compare(&colors);
    let limits = Off {
        total: 0.01,
        typical: 0.01,
        worst: 0.02,
    };
    assert!(off.within(&limits), "{off:?}");
}

/// Rough glass finds lamps on both sides of its surface, and what is between them takes its share
/// of the light. It has to be the same if paths only meet the lamps by chance.
#[test]
fn rough_glass_finds_lamps_on_both_sides() {
    let block = Block::around(DVec3::ZERO, DVec3::splat(2.0), vec3(0.2, 0.6, 1.2));
    let rough = OpenPbr {
        specular_weight: 1.0,
        specular_roughness: 0.6,
        ..block.settings()
    };
    // Light has just been in something else when it gets there, and must not take one for the other.
    let pane = Block::around(3.0 * DVec3::Z, dvec3(3.0, 3.0, 0.5), vec3(1.2, 0.1, 0.4));
    // One of them is in the block, and the other one behind it.
    let lamps = [DVec3::ZERO, dvec3(0.3, 0.0, -2.0)].map(|center| LightForm::Ball {
        center,
        radius: 0.4,
    });
    let shot = Shot {
        eye: dvec3(1.0, 1.5, 5.0),
        target: DVec3::ZERO,
        half_width: 0.2,
        size: uvec2(64, 64),
    };
    for search in searches() {
        let [met, chosen, both] = [Way::Met, Way::Chosen, Way::Both].map(|way| {
            let mut renderer = renderer_that_finds(way, search);
            let mut scene = renderer.new_scene().unwrap();
            block.add_to(&mut scene, rough);
            pane.add_to(&mut scene, pane.settings());
            for lamp in lamps {
                scene.add_light(unseen(lamp, Vec3::ONE)).unwrap();
            }
            let (colors, _) = shot.draw(&mut renderer, &mut scene, 16, 1024);
            colors.iter().sum::<Vec3>() / colors.len() as f32
        });
        for ours in [chosen, both] {
            let off = (ours / met - 1.0).abs().max_element();
            assert!(off < 0.01, "{search:?}: {ours}, not {met}");
        }
    }
}

/// Water needs no walls. Once below its surface, light is in it, down to the floor and back, or
/// forever.
#[test]
fn a_lake_without_walls() {
    let absorption = vec3(0.2, 0.7, 1.5);
    // The surface is a sheet, one hundred meters wide.
    let water = Block {
        low: dvec3(-50.0, -1e6, -50.0),
        high: dvec3(50.0, 0.7, 50.0),
        ..Block::around(DVec3::ZERO, DVec3::ONE, absorption)
    };
    let shot = Shot {
        half_width: 0.8,
        ..DEEP_FLOOR
    };
    let from_sky = from_the_sky();
    let right = FloorPicture::new(&shot, |point| {
        if point.x.abs().max(point.z.abs()) > 2.0 {
            return Vec3::ZERO;
        }
        let light = from_sky
            .iter()
            .map(|(direction, way, share)| *share * water.left(point, *direction, *way));
        let to_eye = shot.eye - point;
        light.sum::<Vec3>() * water.left(point, to_eye.normalize(), to_eye.length())
    });
    for search in searches() {
        let mut renderer = renderer(search);
        let (mesh, to_world) = small_floor();
        let mut scene = scene_with(&renderer, &mesh, None, Vec3::ONE, to_world);
        let surface = DAffine3::from_translation(0.7 * DVec3::Y);
        add(&mut scene, &floor(), made_of(water.settings()), surface);
        scene.set_sky(Sky::even(Vec3::ONE)).unwrap();
        let (colors, _) = shot.draw(&mut renderer, &mut scene, 8, 1024);
        let off = right.compare(&colors);
        let limits = Off {
            total: 0.003,
            typical: 0.015,
            worst: 0.08,
        };
        assert!(off.within(&limits), "{search:?}: {off:?}");
    }
}

/// The camera can be below the surface of such water. Where it looks into the depth, light would have
/// come from endlessly far, and nothing is left of it.
#[test]
fn a_camera_in_water_without_walls() {
    let absorption = vec3(0.2, 0.0, 1.5);
    let water = Block::around(DVec3::ZERO, DVec3::ONE, absorption);
    // The surface leans, or the box around it would be flat, and the camera not in it.
    let surface = DAffine3::from_rotation_x(0.8);
    let up = surface.transform_vector3(DVec3::Y);
    let depth = 0.6;
    for search in searches() {
        let mut renderer = renderer(search);
        let mut scene = renderer.new_scene().unwrap();
        scene.set_sky(Sky::even(Vec3::ONE)).unwrap();
        add(&mut scene, &floor(), made_of(water.settings()), surface);
        for looks_up in [true, false] {
            let eye = -depth * up;
            let shot = Shot {
                eye,
                target: if looks_up { eye + up } else { eye - up },
                half_width: 0.5,
                size: uvec2(32, 32),
            };
            let (colors, _) = shot.draw(&mut renderer, &mut scene, 4, 64);
            for (i, ours) in colors.into_iter().enumerate() {
                let way = depth * shot.ahead(shot.middle_of(i)).length();
                let left = (-absorption * way as f32).exp();
                let right = if looks_up { left } else { Vec3::Y };
                assert!(
                    ours.abs_diff_eq(right, 0.01),
                    "{search:?}, up: {looks_up}, pixel {i}: {ours}, not {right}"
                );
            }
        }
    }
}

/// Not all paths of a picture begin in the same place, and some can begin in what others begin beside.
#[test]
fn paths_are_in_what_is_around_their_own_start() {
    const SIZE: UVec2 = uvec2(96, 96);
    let block = |x: f64, size: f64, absorption: Vec3| {
        Block::around(dvec3(x, 0.1, 0.0), DVec3::splat(size), absorption)
    };
    let red = vec3(0.4, 0.0, 1.5);
    let blue = vec3(1.2, 0.0, 0.3);
    // One is beside the middle, and one around it. Two are in each other, and one is far to the left.
    let scenes = [
        vec![block(0.8, 1.2, red)],
        vec![
            block(0.4, 1.0, red),
            block(0.5, 0.64, blue),
            block(-0.9, 0.7, blue),
        ],
    ];
    let to_world = DAffine3::from_translation(0.2 * DVec3::Z);
    let flat = Camera::centered(to_world, Projection::Parallel, 1.5, 1.0);
    let ahead = Camera {
        near: 0.5,
        ..Camera::centered(to_world, Projection::Perspective, 2.0, 1.0)
    };
    let flat_and_ahead = Camera { near: 0.4, ..flat };
    // Lines through the edge of the lens begin half a meter away from its middle.
    let blurred = Camera {
        lens: Some(Lens {
            radius: 0.5,
            focus: 1.0,
        }),
        ..Camera::centered(to_world, Projection::Perspective, 0.6, 1.0)
    };
    let blurred_ahead = Camera {
        near: 0.3,
        ..blurred
    };
    // From the middle of the lens and from all over it.
    let spots: Vec<Vec2> = (0..400)
        .map(|i| {
            let turn = 2.399_963 * i as f32;
            ((i as f32 + 0.5) / 400.0).sqrt() * vec2(turn.cos(), turn.sin())
        })
        .collect();
    let shot = Shot {
        eye: DVec3::ZERO,
        target: DVec3::NEG_Z,
        half_width: 1.0,
        size: SIZE,
    };
    for blocks in &scenes {
        let mut renderer = renderer(RaySearch::Software);
        let mut scene = renderer.new_scene().unwrap();
        scene.set_sky(Sky::even(Vec3::ONE)).unwrap();
        for block in blocks {
            block.add_to(&mut scene, block.settings());
        }
        for camera in [flat, ahead, flat_and_ahead, blurred, blurred_ahead] {
            let mut picture = renderer.new_picture(SIZE, camera).unwrap();
            picture.set_bounces(12);
            let samples = if camera.lens.is_some() { 256 } else { 16 };
            renderer.finish(&mut scene, &mut picture, samples).unwrap();
            let colors = picture.read_color().unwrap();
            let light_of = |place: Vec2, spot: Vec2| {
                let share = place / SIZE.as_vec2();
                let share = vec2(share.x, 1.0 - share.y);
                let window = camera.window_low + (camera.window_high - camera.window_low) * share;
                let bent = camera.lens.map_or(Vec2::ZERO, |lens| spot / lens.focus);
                let (start, ahead) = match camera.projection {
                    Projection::Parallel => (window, Vec2::ZERO),
                    Projection::Perspective => (spot, window - bent),
                };
                let start = to_world.transform_point3(start.extend(0.0).as_dvec3());
                let ahead = to_world.transform_vector3(ahead.extend(-1.0).as_dvec3());
                let start = start + f64::from(camera.near) * ahead;
                left_of_light(blocks, start, ahead.normalize(), f64::INFINITY)
            };
            let right = |place: Vec2| {
                let Some(lens) = camera.lens else {
                    return light_of(place, Vec2::ZERO);
                };
                let all = spots.iter().map(|spot| light_of(place, lens.radius * spot));
                all.sum::<Vec3>() / spots.len() as f32
            };
            let allowed = if camera.lens.is_some() { 0.06 } else { 0.01 };
            let (compared, wrong) = compare(&shot, &colors, right, allowed);
            assert!(compared > 7000, "{camera:?}: only {compared} pixels");
            assert!(wrong.is_empty(), "{camera:?}: {wrong:?}");
        }
    }
}

/// Light that turns in a cloud does so from where its own path begins.
#[test]
fn half_of_a_flat_view_begins_in_a_cloud() {
    let mut cloud = Block::around(0.8 * DVec3::X, DVec3::splat(1.2), vec3(0.4, 0.2, 0.0));
    cloud.scattering = vec3(1.0, 2.0, 3.0);
    let mut renderer = renderer(RaySearch::Software);
    let mut scene = renderer.new_scene().unwrap();
    scene.set_sky(Sky::even(Vec3::ONE)).unwrap();
    cloud.add_to(&mut scene, cloud.settings());
    let whole = Camera::centered(DAffine3::IDENTITY, Projection::Parallel, 1.6, 1.0);
    // A quarter of its width, all of it in the cloud.
    let part = Camera {
        window_low: vec2(0.4, -0.4),
        window_high: vec2(1.2, 0.4),
        ..whole
    };
    let mut draw = |camera, size, samples| {
        let mut picture = renderer.new_picture(size, camera).unwrap();
        picture.set_bounces(24);
        renderer.finish(&mut scene, &mut picture, samples).unwrap();
        picture.read_color().unwrap()
    };
    let colors = draw(whole, uvec2(64, 64), 512);
    let expected = draw(part, uvec2(16, 16), 512).into_iter().sum::<Vec3>() / 256.0;
    let part_from = |x: usize| {
        let pixels = (24..40).flat_map(move |y| (x..x + 16).map(move |x| 64 * y + x));
        pixels.map(|pixel| colors[pixel])
    };
    let inside = part_from(40).sum::<Vec3>() / 256.0;
    assert!(
        inside.abs_diff_eq(expected, 0.01),
        "{inside}, not {expected}"
    );
    assert!(
        expected.x < 0.8,
        "{expected} is hardly less than there is around it"
    );
    // Nothing is there but the sky.
    assert!(part_from(8).all(|color| color.abs_diff_eq(Vec3::ONE, 1e-5)));
}

/// Around a level surface is no box that a camera could be in, so nobody tells it that it is in the
/// water. Light learns that where it comes to the surface. From below, that is a perfect mirror at
/// flat angles, and light from a wall in the water stays in it all the way to the camera.
#[test]
fn a_lake_mirrors_what_is_in_it() {
    let absorption = vec3(0.1, 0.0, 0.2);
    let water = OpenPbr {
        specular_weight: 1.0,
        ..Block::around(DVec3::ZERO, DVec3::ONE, absorption).settings()
    };
    let glowing = OpenPbr {
        base_weight: 0.0,
        specular_weight: 0.0,
        emission_luminance: 1.0,
        ..Default::default()
    };
    // Every line of sight meets the surface long before the wall.
    let wall = Block::around(dvec3(7.0, -5.0, 0.0), dvec3(2.0, 9.9, 9.0), Vec3::ZERO);
    let shot = Shot {
        eye: -DVec3::Y,
        target: dvec3(2.0, 0.0, 0.0),
        half_width: 0.15,
        size: uvec2(32, 32),
    };
    for search in searches() {
        let mut renderer = renderer(search);
        let mut scene = renderer.new_scene().unwrap();
        add(&mut scene, &floor(), made_of(water), DAffine3::IDENTITY);
        wall.add_to(&mut scene, glowing);
        let (colors, _) = shot.draw(&mut renderer, &mut scene, 4, 64);
        for (i, ours) in colors.into_iter().enumerate() {
            // The mirror only turns the way upside down.
            let way = 6.0 / shot.ahead(shot.middle_of(i)).normalize().x;
            let right = (-absorption * way as f32).exp();
            assert!(
                ours.abs_diff_eq(right, 0.01),
                "{search:?}, pixel {i}: {ours}, not {right}"
            );
        }
    }
}

/// Where the surface of glass is only half there, half of the light passes it by. It is not in
/// the glass then, and gets out of it like it came in. The other half has met the glass and stays
/// in it until it meets it again.
#[test]
fn glass_that_is_half_there() {
    let absorption = vec3(0.1, 0.5, 0.9);
    let there = 0.6_f32;
    let block = Block::around(dvec3(0.0, 0.6, 0.0), dvec3(6.0, 1.8, 6.0), absorption);
    let half = OpenPbr {
        geometry_opacity: there,
        ..block.settings()
    };
    // Above it.
    let (center, size) = (dvec3(0.4, 2.4, -0.1), 0.6);
    let lamp = LightForm::Ball {
        center,
        radius: size as f32,
    };
    let shot = Shot {
        eye: 1.8 * DEEP_FLOOR.eye,
        half_width: 0.14,
        ..DEEP_FLOOR
    };
    let right = FloorPicture::new(&shot, |point| {
        let arriving = from_a_ball(point, center, size);
        let (mut all, mut left) = (Vec3::ZERO, Vec3::ZERO);
        for (direction, way, share) in arriving {
            all += share;
            left += share * block.left(point, direction, way);
        }
        let to_eye = shot.eye - point;
        let seen_through = block.left(point, to_eye.normalize(), to_eye.length());
        there * seen_through * left + (1.0 - there) * ((1.0 - there) * all + there * left)
    });
    for search in searches() {
        let mut renderer = renderer(search);
        let (mesh, to_world) = small_floor();
        let mut scene = scene_with(&renderer, &mesh, None, Vec3::ONE, to_world);
        block.add_to(&mut scene, half);
        scene.add_light(unseen(lamp, Vec3::ONE)).unwrap();
        let (colors, _) = shot.draw(&mut renderer, &mut scene, 8, 4096);
        let off = right.compare(&colors);
        let limits = Off {
            total: 0.005,
            typical: 0.03,
            worst: 0.15,
        };
        assert!(off.within(&limits), "{search:?}: {off:?}");
    }
}

/// Light that came in through the front of the glass is in it until it meets its surface again,
/// also where that has a hole.
#[test]
fn walls_have_no_holes_from_inside() {
    // Green loses nothing, so no path ends early, and nothing is noisy.
    let block = Block::around(DVec3::ZERO, DVec3::ONE, vec3(0.4, 0.0, 0.9));
    let mut glass = made_of(block.settings());
    // The front is there, and the back is not.
    let network = &mut glass.network;
    let place = network.add(Step::Position(Space::Shape));
    let nothing = network.add(Step::value(0.0));
    let front_only = Step::Choose {
        this: network.add(Step::Pick(place, [2; 4])),
        that: nothing,
        then: network.add(Step::value(1.0)),
        otherwise: nothing,
    };
    let there = network.add(front_only);
    network.set(Setting::GeometryOpacity, there);
    let shot = Shot {
        eye: 5.0 * DVec3::Z,
        target: DVec3::ZERO,
        half_width: 0.01,
        size: uvec2(16, 16),
    };
    let right = block.left(shot.eye, DVec3::NEG_Z, 10.0);
    for search in searches() {
        let mut renderer = renderer(search);
        let mut scene = renderer.new_scene().unwrap();
        add(&mut scene, &cube(), glass.clone(), DAffine3::IDENTITY);
        // Two meters behind the glass.
        let behind = DAffine3::from_translation(-2.5 * DVec3::Z);
        add(&mut scene, &sheet(), glowing(Vec3::ONE, 1.0), behind);
        let (colors, _) = shot.draw(&mut renderer, &mut scene, 8, 4);
        for color in colors {
            assert!(
                color.abs_diff_eq(right, 1e-3),
                "{search:?}: {color}, not {right}"
            );
        }
    }
}

/// What rays do not see takes nothing from them, also when they are in it.
#[test]
fn glass_that_some_rays_do_not_see() {
    let block = Block::around(
        dvec3(0.0, 0.6, 0.0),
        dvec3(6.0, 2.4, 6.0),
        vec3(0.1, 0.5, 0.9),
    );
    // In it, beside what the camera sees.
    let (center, size) = (dvec3(-1.75, 0.7, 0.2), 0.3);
    let lamp = LightForm::Ball {
        center,
        radius: size as f32,
    };
    let limits = Off {
        total: 0.004,
        typical: 0.015,
        worst: 0.08,
    };
    let shot = DEEP_FLOOR;
    let from_sky = from_the_sky();
    // Who does not see it, and whether it takes something on the way to the floor, and on the one
    // from there to the camera.
    let matte = Rays::MATTE | Rays::SHADOW;
    let cases = [
        ("a lamp", Rays::SHADOW, false, true),
        ("a sky", matte, false, true),
        ("a sky and a mirror", matte, false, true),
        ("a sky", Rays::GLASS, true, false),
        ("a sky", Rays::CAMERA, true, false),
    ];
    for search in searches() {
        for (light, blind, comes_in, gets_out) in cases {
            let mut renderer = renderer(search);
            let (mesh, to_world) = small_floor();
            let mut scene = scene_with(&renderer, &mesh, None, Vec3::ONE, to_world);
            let glass = block.add_to(&mut scene, block.settings());
            scene.set_role(glass, seen_by(!blind)).unwrap();
            if light == "a lamp" {
                scene.add_light(unseen(lamp, Vec3::ONE)).unwrap();
            } else {
                scene.set_sky(Sky::even(Vec3::ONE)).unwrap();
            }
            if light == "a sky and a mirror" {
                // It stands beside the glass and leans, so that it shows the floor more of the same
                // sky. Matte rays get there without noticing that they left the glass, and mirrored
                // ones would see it.
                let mirror = OpenPbr {
                    base_color: Vec3::ONE,
                    base_metalness: 1.0,
                    specular_roughness: 0.0,
                    ..Default::default()
                };
                let to_world = DAffine3::from_translation(7.0 * DVec3::X)
                    * DAffine3::from_rotation_z(std::f64::consts::FRAC_PI_4)
                    * DAffine3::from_scale(DVec3::splat(0.1));
                add(&mut scene, &floor(), made_of(mirror), to_world);
            }
            let left = |takes: bool, point: DVec3, direction: DVec3, way: f64| {
                if takes {
                    block.left(point, direction, way)
                } else {
                    Vec3::ONE
                }
            };
            let right = FloorPicture::new(&shot, |point| {
                let arriving = match light {
                    "a lamp" => from_a_ball(point, center, size),
                    _ => from_sky.clone(),
                };
                let light = arriving
                    .into_iter()
                    .map(|(direction, way, share)| share * left(comes_in, point, direction, way));
                let to_eye = shot.eye - point;
                let way = to_eye.length();
                light.sum::<Vec3>() * left(gets_out, point, to_eye / way, way)
            });
            let (colors, _) = shot.draw(&mut renderer, &mut scene, 8, 1024);
            let off = right.compare(&colors);
            assert!(
                off.within(&limits),
                "{search:?}, {light}, {blind:?}: {off:?}"
            );
        }
    }
}

/// A camera is not in what it does not see, whether that has such a role or the picture leaves it
/// out. And what it is in covers all that is behind, also if that is nothing.
#[test]
fn only_what_the_camera_sees_is_around_it() {
    let absorption = vec3(0.3, 0.0, 0.8);
    let block = Block::around(DVec3::ZERO, DVec3::splat(4.0), absorption);
    let shot = Shot {
        eye: dvec3(0.3, -0.2, 0.5),
        target: dvec3(0.3, -0.2, -1.0),
        half_width: 0.5,
        size: uvec2(32, 32),
    };
    let over_nothing = Sky {
        light: Vec3::ONE,
        backdrop: None,
    };
    for search in searches() {
        let mut renderer = renderer(search);
        let mut scene = renderer.new_scene().unwrap();
        scene.set_sky(over_nothing).unwrap();
        let glass = block.add_to(&mut scene, block.settings());
        // The same without a wall in front of the camera, and once more with fog in it. In that, some
        // paths go straight to where nothing is, because one color does not turn.
        let fog = Block {
            scattering: vec3(0.5, 0.0, 0.2),
            ..block
        };
        let [mut open, mut foggy] = [block, fog].map(|block| {
            let mut open = renderer.new_scene().unwrap();
            open.set_sky(over_nothing).unwrap();
            let mut mesh = cube();
            mesh.1.drain(..2);
            let to_world = DAffine3::from_scale(DVec3::splat(4.0));
            add(&mut open, &mesh, made_of(block.settings()), to_world);
            open
        });
        let mut picture = renderer.new_picture(shot.size, shot.camera()).unwrap();
        // The darkest and the brightest of each color, and how much is covered.
        let mut draw = |scene: &mut Scene, picture: &mut Picture| {
            renderer.finish(scene, picture, 4).unwrap();
            let colors = picture.read_color().unwrap().into_iter();
            let (low, high) = colors.fold((Vec3::INFINITY, Vec3::ZERO), |(low, high), color| {
                (low.min(color), high.max(color))
            });
            let alphas = picture.read_alpha().unwrap();
            assert!(alphas.iter().all(|alpha| *alpha == alphas[0]));
            (low, high, alphas[0])
        };
        let nothing = (Vec3::ZERO, Vec3::ZERO, 0.0);

        // Through the walls it sees the light of the sky.
        let (low, high, alpha) = draw(&mut scene, &mut picture);
        assert!(high.x < 0.65 && low.y > 0.999 && high.z < 0.35 && alpha == 1.0);
        picture.leave_out(&[Seen::Object(glass)]);
        assert_eq!(draw(&mut scene, &mut picture), nothing, "{search:?}");
        picture.leave_out(&[]);
        scene.set_role(glass, seen_by(!Rays::CAMERA)).unwrap();
        assert_eq!(draw(&mut scene, &mut picture), nothing, "{search:?}");

        let black = (Vec3::ZERO, Vec3::ZERO, 1.0);
        assert_eq!(draw(&mut open, &mut picture), black, "{search:?}");
        assert_eq!(draw(&mut foggy, &mut picture).2, 1.0, "{search:?}");
    }
}

/// Programs for scenes with holes, with roles or with orders look for all of that in between, but
/// what they find has to be the same.
#[test]
fn every_program_that_searches_finds_the_same_inside() {
    let shot = Shot {
        eye: dvec3(0.0, 0.5, 3.0),
        target: DVec3::ZERO,
        half_width: 0.5,
        size: uvec2(48, 48),
    };
    let absorption = vec3(0.05, 0.2, 0.1);
    for search in searches() {
        let mut renderer = renderer(search);
        // Something that nobody ever sees, but the program has to know that such things are there.
        let mut draw = |unseen: Option<(f32, Role)>| {
            let mut scene = renderer.new_scene().unwrap();
            scene.set_sky(Sky::even(vec3(0.5, 0.7, 1.0))).unwrap();
            // Three things in each other, and the camera is in the largest one, which is cloudy.
            let glass = OpenPbr {
                transmission_weight: 1.0,
                transmission_color: (-absorption).exp(),
                transmission_depth: 1.0,
                specular_roughness: 0.1,
                ..Default::default()
            };
            let cloudy = OpenPbr {
                transmission_scatter: 0.2 * absorption,
                ..glass
            };
            let at = |x: f64, size: f64| {
                DAffine3::from_translation(x * DVec3::X) * DAffine3::from_scale(DVec3::splat(size))
            };
            let skin = OpenPbr {
                subsurface_weight: 1.0,
                subsurface_radius: 0.2,
                ..Default::default()
            };
            add(&mut scene, &cube(), made_of(cloudy), at(0.0, 8.0));
            add(&mut scene, &ball(24), made_of(skin), at(-1.0, 0.3));
            add(&mut scene, &ball(24), made_of(glass), at(0.3, 1.0));
            add(
                &mut scene,
                &ball(24),
                Material::matte(Vec3::ONE),
                at(0.4, 0.5),
            );
            if let Some((opacity, role)) = unseen {
                let mut material = Material::matte(Vec3::ONE);
                material.settings.geometry_opacity = opacity;
                let id = add(&mut scene, &ball(8), material, at(-0.5, 0.7));
                scene.set_role(id, role).unwrap();
            }
            let (colors, _) = shot.draw(&mut renderer, &mut scene, 6, 4);
            let demands = scene.demands();
            (colors, [demands.holes, demands.roles, demands.orders])
        };
        let (right, demands) = draw(None);
        assert_eq!(demands, [false; 3]);
        let mean = right.iter().sum::<Vec3>() / right.len() as f32;
        assert!(
            mean.min_element() > 0.05 && mean.max_element() < 0.6,
            "{mean}"
        );
        let unseen = seen_by(Rays::empty());
        let cases = [
            (0.0, Role::default(), [true, false, false]),
            (1.0, unseen, [false, true, false]),
            (1.0, Role { order: 1, ..unseen }, [false, true, true]),
        ];
        for (opacity, role, right_demands) in cases {
            let (ours, demands) = draw(Some((opacity, role)));
            assert_eq!(demands, right_demands);
            // Where some rays see more than others, each begins a little earlier and so rounds
            // differently.
            let rounding = if demands[1] { 1e-4 } else { 0.0 };
            let mut pairs = ours.iter().zip(&right);
            let is_same = pairs.all(|(a, b)| a.abs_diff_eq(*b, rounding));
            assert!(is_same, "{search:?}, {demands:?}");
        }
    }
}

/// To remember what each path is in takes time and room, so it is only done where light changes
/// in something.
#[test]
fn only_colored_glass_is_remembered() {
    let mut renderer = renderer(RaySearch::Software);
    let mut scene = renderer.new_scene().unwrap();
    let clear = OpenPbr {
        transmission_weight: 1.0,
        ..Default::default()
    };
    let colored = OpenPbr {
        transmission_color: vec3(1.0, 1.0, 0.9),
        transmission_depth: 0.1,
        ..clear
    };
    let id = add(&mut scene, &cube(), made_of(clear), DAffine3::IDENTITY);
    let row = scene.object(id).unwrap().material;
    let mut demands = |material: Material| {
        scene.set_material(row, material).unwrap();
        scene.demands().insides
    };
    let not = [
        ("clear glass", clear),
        (
            "a color of the surface",
            OpenPbr {
                transmission_depth: 0.0,
                ..colored
            },
        ),
        (
            "a pane without an inside",
            OpenPbr {
                geometry_thin_walled: true,
                ..colored
            },
        ),
        (
            "no light gets in",
            OpenPbr {
                transmission_weight: 0.0,
                ..colored
            },
        ),
    ];
    for (name, settings) in not {
        assert!(!demands(made_of(settings)), "{name}");
    }
    assert!(demands(made_of(colored)));
    // Nobody knows what comes out of a network.
    let mut material = made_of(OpenPbr::default());
    for setting in [
        Setting::TransmissionWeight,
        Setting::TransmissionDepth,
        Setting::TransmissionColor,
    ] {
        assert!(!demands(material.clone()));
        let value = material.network.add(Step::value(0.5));
        material.network.set(setting, value);
    }
    assert!(demands(material));

    let shot = Shot {
        size: uvec2(8, 8),
        ..DEEP_FLOOR
    };
    for (settings, remembers) in [(clear, false), (colored, true)] {
        scene.set_material(row, made_of(settings)).unwrap();
        shot.draw(&mut renderer, &mut scene, 2, 1);
        assert_eq!(renderer.waiting.room.insides, remembers);
    }
}

/// Light fades on its way through colored glass, and some of it turns. In a picture that has no
/// time for this, it goes on straight. The corners of a flat wall are farther away than its middle.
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
        let mut picture = renderer.new_picture(shot.size, shot.camera()).unwrap();
        picture.set_turns(Some(0));
        renderer.finish(&mut scene, &mut picture, 64).unwrap();
        let colors = picture.read_color().unwrap();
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

/// So does the light of a lamp that the camera sees in the same glass. It hides everything else.
#[test]
fn a_lamp_in_sight_from_inside_of_colored_glass() {
    let absorption = vec3(0.3, 0.8, 0.0);
    let block = Block::around(DVec3::ZERO, DVec3::splat(4.0), absorption);
    let lamp = LightForm::Rectangle {
        center: dvec3(0.0, 0.0, -1.5),
        right: -3.6 * Vec3::X,
        up: 3.6 * Vec3::Y,
    };
    let shot = Shot {
        eye: DVec3::ZERO,
        target: DVec3::NEG_Z,
        half_width: 0.95,
        size: uvec2(64, 64),
    };
    for search in searches() {
        let mut renderer = renderer(search);
        let mut scene = renderer.new_scene().unwrap();
        scene.set_sky(Sky::even(Vec3::ONE)).unwrap();
        block.add_to(&mut scene, block.settings());
        scene.add_light(seen(lamp, Vec3::ONE)).unwrap();
        for near in [0.0, 0.7] {
            let camera = Camera {
                near,
                ..shot.camera()
            };
            let mut picture = renderer.new_picture(shot.size, camera).unwrap();
            renderer.finish(&mut scene, &mut picture, 64).unwrap();
            let colors = picture.read_color().unwrap();
            for (i, ours) in colors.into_iter().enumerate() {
                let way = shot.ahead(shot.middle_of(i)).length() as f32 * (1.5 - near);
                let right = (-absorption * way).exp();
                assert!(
                    ours.abs_diff_eq(right, 0.01),
                    "{search:?}, from {near} on, pixel {i}: {ours}, not {right}"
                );
            }
        }
    }
}

/// Lines of sight that run side by side start in different places, but all in the same things. A
/// camera is not in what is above it. And if it is close to a ball of glass, it is not in that,
/// although it is in the box around it.
#[test]
fn cameras_know_what_they_are_in() {
    let absorption = vec3(0.3, 0.8, 0.0);
    let block = Block::around(DVec3::ZERO, DVec3::splat(4.0), absorption);
    let shot = Shot {
        eye: dvec3(0.3, -0.2, 0.5),
        target: dvec3(0.3, -0.2, -1.0),
        half_width: 0.8,
        size: uvec2(32, 32),
    };
    for search in searches() {
        let mut renderer = renderer(search);
        let mut scene = renderer.new_scene().unwrap();
        scene.set_sky(Sky::even(Vec3::ONE)).unwrap();
        // A clear pane in the way, so that the last stretch is not all of it.
        let pane = Block::around(-DVec3::Z, dvec3(3.0, 3.0, 0.5), Vec3::ZERO);
        let above = Block::around(
            shot.eye + 1.4 * DVec3::Y,
            dvec3(1.0, 0.2, 1.0),
            2.0 * Vec3::ONE,
        );
        for block in [block, pane, above] {
            block.add_to(&mut scene, block.settings());
        }
        // Where the camera begins to see counts, not where it is: the last one is outside.
        for (back, near) in [(0.0, 0.0), (0.0, 0.7), (2.0, 1.2)] {
            let eye = shot.eye + f64::from(back) * DVec3::Z;
            let mut camera = Shot { eye, ..shot }.camera();
            camera.projection = Projection::Parallel;
            camera.near = near;
            let mut picture = renderer.new_picture(shot.size, camera).unwrap();
            renderer.finish(&mut scene, &mut picture, 64).unwrap();
            let right = (-absorption * (2.5 + back - near)).exp();
            let off = largest_error(&picture.read_color().unwrap(), right);
            assert!(
                off < 0.012,
                "{search:?}, {back} back, from {near} on: off by {off}"
            );
        }

        let mut scene = renderer.new_scene().unwrap();
        scene.set_sky(Sky::even(Vec3::ONE)).unwrap();
        add(
            &mut scene,
            &ball(64),
            made_of(block.settings()),
            DAffine3::IDENTITY,
        );
        let shot = Shot {
            eye: DVec3::splat(0.8),
            target: DVec3::splat(2.0),
            ..shot
        };
        let (colors, _) = shot.draw(&mut renderer, &mut scene, 2, 1);
        assert_eq!(largest_error(&colors, Vec3::ONE), 0.0, "{search:?}");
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
