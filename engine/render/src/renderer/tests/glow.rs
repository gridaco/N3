//! Things that glow, and what they shine on.

use super::floor::{FloorPicture, Off, floor, floor_shot};
use super::lights::{Way, renderer_that_finds, seen};
use super::materials::{add, made_of};
use super::*;
use crate::scene::known::received_from;
use crate::{Guide, Guides, LightForm, ObjectId, OpenPbr, Setting, Space, Step};

/// Glows, and gives no other light back.
fn glowing(color: Vec3) -> Material {
    made_of(OpenPbr {
        base_weight: 0.0,
        specular_weight: 0.0,
        emission_luminance: 1.0,
        emission_color: color,
        ..Default::default()
    })
}

/// A square with sides of one meter, facing up.
pub(super) fn square() -> Mesh {
    let corners = [(-0.5, -0.5), (-0.5, 0.5), (0.5, 0.5), (0.5, -0.5)];
    let points = corners.map(|(x, z)| vec3(x, 0.0, z));
    (points.into(), vec![[0, 1, 2], [0, 2, 3]])
}

/// A flat disk of one meter, cut like a cake into so many pieces.
fn cake(pieces: u32) -> Mesh {
    let turn = |i: u32| 2.0 * PI * i as f32 / pieces as f32;
    let rim = (0..pieces).map(|i| 0.5 * vec3(turn(i).sin(), 0.0, turn(i).cos()));
    let points = std::iter::once(Vec3::ZERO).chain(rim).collect();
    let next = |i: u32| (i + 1) % pieces + 1;
    (points, (0..pieces).map(|i| [0, i + 1, next(i)]).collect())
}

pub(super) fn at(x: f64, y: f64, z: f64) -> DAffine3 {
    DAffine3::from_translation(dvec3(x, y, z))
}

pub(super) fn size(x: f64, y: f64, z: f64) -> DAffine3 {
    DAffine3::from_scale(dvec3(x, y, z))
}

fn turned(angle: f64) -> DAffine3 {
    DAffine3::from_rotation_z(angle) * DAffine3::from_rotation_y(0.4)
}

/// A triangle in the world, and the light that comes from both of its sides.
pub(super) type Lit = ([DVec3; 3], Vec3);

/// Seen from outside, all of them go around in the same direction.
pub(super) fn placed((points, triangles): &Mesh, to_world: DAffine3, light: Vec3) -> Vec<Lit> {
    let corner = |point: u32| to_world.transform_point3(points[point as usize].as_dvec3());
    let is_mirrored = to_world.matrix3.determinant() < 0.0;
    let triangle = |&[a, b, c]: &[u32; 3]| {
        let corners = if is_mirrored { [a, c, b] } else { [a, b, c] };
        (corners.map(corner), light)
    };
    triangles.iter().map(triangle).collect()
}

/// What the floor looks like below them. Nobody sees the back of a closed shape.
pub(super) fn floor_below(shot: &Shot, lit: &[Lit], is_closed: bool) -> FloorPicture {
    FloorPicture::new(shot, |point| {
        let gives = |([a, b, c], light): &Lit| {
            if is_closed && (b - a).cross(c - a).dot(point - a) <= 0.0 {
                return Vec3::ZERO;
            }
            received_from([*a, *b, *c], point, DVec3::Y) as f32 / PI * light
        };
        lit.iter().map(gives).sum()
    })
}

pub(super) fn shot() -> Shot {
    Shot {
        size: uvec2(96, 64),
        ..floor_shot()
    }
}

/// Points on whatever glows are chosen, and rays meet them. Each way alone has to give the right
/// picture, and so have both together.
pub(super) struct Ways(pub(super) Vec<(Way, Off, Renderer)>);

impl Ways {
    pub(super) fn new(search: RaySearch) -> Self {
        let precise = Off {
            total: 0.0015,
            typical: 0.01,
            worst: 0.06,
        };
        // Few rays meet what is small.
        let noisy = Off {
            total: 0.006,
            typical: 0.4,
            worst: 3.0,
        };
        let ways = [
            (Way::Both, precise),
            (Way::Chosen, precise),
            (Way::Met, noisy),
        ];
        let ways = ways.map(|(way, limits)| (way, limits, renderer_that_finds(way, search)));
        Self(ways.into())
    }

    /// Hangs things above the floor and compares it with what it should look like.
    pub(super) fn check(
        &mut self,
        name: &str,
        right: &FloorPicture,
        samples: u32,
        hang: impl Fn(&mut Scene) -> Vec<ObjectId>,
    ) {
        for (way, limits, renderer) in &mut self.0 {
            let mut scene = scene_with(renderer, &floor(), None, Vec3::ONE, DAffine3::IDENTITY);
            let ids = hang(&mut scene);
            let (colors, hits) = shot().draw(renderer, &mut scene, 0, samples);
            let shows_it = |pixel: usize| {
                let mut seen = ids.iter().map(|&id| Some(Seen::Object(id)));
                seen.any(|seen| hits[pixel].seen == seen)
            };
            let off = right.without(shows_it).compare(&colors);
            assert!(off.within(limits), "{name}, {way:?}: {off:?}");
        }
    }
}

#[test]
fn three_ways_to_find_glow_agree() {
    let mut sheared = size(-0.6, 0.3, 0.9);
    sheared.matrix3.y_axis.x = 0.25;
    let table = size(2.0, 1.0, 1.5);
    let flat = [
        ("a square from above", square(), turned(0.3) * table),
        ("a square from below", square(), turned(2.9) * table),
        ("a cake in thin slices", cake(3000), turned(0.6)),
    ];
    let on_the_floor = at(0.0, -0.7, 0.0);
    // No pixel shows it alone, but some would show it a little.
    let out_of_sight = at(0.0, 0.0, 4.5);
    let closed = [
        ("a panel", cube(), turned(0.5) * size(2.0, 0.04, 1.0)),
        ("a box", cube(), on_the_floor * size(0.6, 0.4, 0.8)),
        (
            "a mirrored and sheared ball",
            ball(24),
            turned(0.5) * sheared,
        ),
        ("a fine ball", ball(64), size(0.2, 0.2, 0.2)),
        ("dust", ball(24), out_of_sight * size(0.002, 0.002, 0.002)),
    ];
    let flat = flat.iter().map(|thing| (thing, false));
    let all: Vec<_> = flat
        .chain(closed.iter().map(|thing| (thing, true)))
        .collect();
    for search in searches() {
        let mut ways = Ways::new(search);
        for &((name, mesh, to_world), is_closed) in &all {
            if *name == "dust" {
                // Hardly any ray meets it.
                ways.0.retain(|(way, ..)| *way != Way::Met);
            }
            let to_world = at(0.0, 0.9, 0.0) * *to_world;
            let right = floor_below(&shot(), &placed(mesh, to_world, Vec3::ONE), is_closed);
            ways.check(name, &right, 1024, |scene| {
                vec![add(scene, mesh, glowing(Vec3::ONE), to_world)]
            });
        }
    }
}

/// A network can make every point glow differently. The light that arrives from there is what a
/// ray finds there, also when nobody can say in advance how bright it is on average.
#[test]
fn every_point_glows_as_its_network_says() {
    // Every piece counts as evenly bright. With so many, the sum is right to 0.03 %.
    const CUTS: u32 = 24;
    let (points, triangles) = square();
    let plane = at(0.0, 0.8, 0.0) * turned(0.4);
    let to_world = plane * size(2.0, 1.0, 1.5);
    let colors = [Vec3::X, Vec3::Y, Vec3::Z, Vec3::ONE];
    let shape = Shape {
        points: &points,
        triangles: &triangles,
        normals: None,
        named: &[("color", NamedValues::Three(Values::Points(&colors)))],
    };
    // Half of it is dark.
    let brightness = |x: f32| if x > 0.0 { 3.0 } else { 0.0 };
    let mut material = glowing(Vec3::ONE);
    let network = &mut material.network;
    let color = network.add(Step::Named {
        name: "color".into(),
        otherwise: glam::Vec4::ZERO,
    });
    network.set(Setting::EmissionColor, color);
    let half = network.clone();
    let place = network.add(Step::Position(Space::Shape));
    let [zero, three] = [0.0, 3.0].map(|value| network.add(Step::value(value)));
    let is_right = Step::Choose {
        this: place,
        that: zero,
        then: three,
        otherwise: zero,
    };
    let bright = network.add(is_right);
    network.set(Setting::EmissionLuminance, bright);
    let only_colors = Material {
        network: half,
        ..material.clone()
    };

    let pieces = |has_dark_half: bool| {
        let mut lit = Vec::new();
        for [a, b, c] in &triangles {
            let [a, b, c] = [a, b, c].map(|&corner| corner as usize);
            for i in 0..CUTS {
                for j in 0..2 * (CUTS - i) - 1 {
                    // Every row has triangles that stand like the large one, and others upside
                    // down between them.
                    let (j, is_down) = (j / 2, j % 2 == 1);
                    let corners = if is_down {
                        [(i + 1, j), (i + 1, j + 1), (i, j + 1)]
                    } else {
                        [(i, j), (i + 1, j), (i, j + 1)]
                    };
                    let weights = corners.map(|(i, j)| vec2(i as f32, j as f32) / CUTS as f32);
                    let of = |values: &[Vec3], weights: Vec2| {
                        let first = 1.0 - weights.x - weights.y;
                        first * values[a] + weights.x * values[b] + weights.y * values[c]
                    };
                    let middle = (weights[0] + weights[1] + weights[2]) / 3.0;
                    let mut light = of(&colors, middle);
                    if has_dark_half {
                        light *= brightness(of(&points, middle).x);
                    }
                    let corner =
                        |weights| to_world.transform_point3(of(&points, weights).as_dvec3());
                    lit.push((weights.map(corner), light));
                }
            }
        }
        lit
    };
    // Who chooses between them has to know something about both. They are in one plane, so none is
    // in the light of the other.
    let beside = plane * at(1.4, 0.0, 0.0) * size(0.5, 1.0, 0.5);
    let blue = vec3(0.1, 0.4, 2.0);
    for search in searches() {
        let mut ways = Ways::new(search);
        for (_, limits, _) in &mut ways.0 {
            // Few pixels are bright, so even the sum of all has noise. With 16 times as many
            // samples, it is as right as the pieces are.
            limits.total = limits.total.max(0.004);
        }
        for (name, material, has_dark_half) in [
            ("colors", &only_colors, false),
            ("half of it", &material, true),
        ] {
            let mut lit = pieces(has_dark_half);
            lit.extend(placed(&square(), beside, blue));
            let right = floor_below(&shot(), &lit, false);
            // Half of the choices fall on each of them, so it takes twice as many.
            ways.check(name, &right, 2048, |scene| {
                let object = Object {
                    shape: scene.add_shape(&shape).unwrap(),
                    material: scene.add_material(material.clone()).unwrap(),
                    to_world,
                };
                let known = add(scene, &square(), glowing(blue), beside);
                vec![scene.add_object(object).unwrap(), known]
            });
        }
    }
}

/// Some light goes through veils, and the rest is their own. Where two things are in the same
/// place, rays only ever meet one.
#[test]
fn what_glows_hides_what_is_behind_it() {
    // Flat, so that the whole floor sees the lower side.
    let above = |i: u32| at(0.0, 0.8 + 1e-4 * f64::from(i), 0.0) * size(2.0, 1.0, 1.5);
    let veil = |color: Vec3, opacity: f32, by_network: bool| {
        let mut material = glowing(color);
        if by_network {
            let opacity = material.network.add(Step::value(opacity));
            material.network.set(Setting::GeometryOpacity, opacity);
        } else {
            material.settings.geometry_opacity = opacity;
        }
        material
    };
    let light = |color: Vec3| floor_below(&shot(), &placed(&square(), above(0), color), false);
    let warm = vec3(1.0, 0.5, 0.2);
    for search in searches() {
        let mut ways = Ways::new(search);
        for by_network in [false, true] {
            let right = light(vec3(0.3, 0.7 * 0.5, 0.7 * 0.5));
            ways.check("three veils", &right, 1024, |scene| {
                [(Vec3::X, 0.3), (Vec3::Y, 0.5), (Vec3::Z, 1.0)]
                    .into_iter()
                    .zip(0..)
                    .map(|((color, opacity), i)| {
                        add(scene, &square(), veil(color, opacity, by_network), above(i))
                    })
                    .collect()
            });
        }
        ways.check("two in one place", &light(warm), 1024, |scene| {
            vec![
                add(scene, &square(), glowing(warm), above(0)),
                add(scene, &square(), glowing(warm), above(0)),
            ]
        });
        ways.check(
            "something dark before another",
            &light(warm),
            1024,
            |scene| {
                vec![
                    add(scene, &square(), glowing(warm), above(0)),
                    add(scene, &square(), glowing(Vec3::ZERO), above(1)),
                    add(scene, &square(), glowing(Vec3::ONE), above(2)),
                ]
            },
        );
        // Triangles this small are little more than edges, and there rounding is forgiven. It must
        // not take them through walls.
        let dust = at(0.0, 0.81, 0.0) * size(5e-4, 5e-4, 5e-4);
        ways.check("dust behind something", &light(warm), 1024, |scene| {
            vec![
                add(scene, &square(), glowing(warm), above(0)),
                add(scene, &ball(24), glowing(3e6 * Vec3::ONE), dust),
            ]
        });
    }
}

/// Every surface in this room glows, and the same light comes from everywhere. So each bounce adds
/// a known share, also in the corners.
#[test]
fn walls_that_glow_light_each_other() {
    let gray = vec3(0.8, 0.5, 0.2);
    let wall = made_of(OpenPbr {
        base_color: gray,
        specular_weight: 0.0,
        emission_luminance: 1.0,
        ..Default::default()
    });
    let shot = Shot {
        eye: dvec3(0.1, 0.2, 0.3),
        target: dvec3(-0.4, -0.1, -0.5),
        half_width: 1.0,
        size: uvec2(64, 64),
    };
    let room = turned(0.3) * size(-1.5, 1.0, 2.0);
    for search in searches() {
        for (way, _, mut renderer) in Ways::new(search).0 {
            for mesh in [cube(), ball(16)] {
                let mut scene = renderer.new_scene().unwrap();
                add(&mut scene, &mesh, wall.clone(), room);
                let mut right = Vec3::ONE;
                for bounces in 0..3 {
                    right = 1.0 + gray * right;
                    let (colors, _) = shot.draw(&mut renderer, &mut scene, bounces, 256);
                    let ours = colors.iter().sum::<Vec3>() / colors.len() as f32;
                    let off = (ours / right - 1.0).abs().max_element();
                    assert!(
                        off < 0.001,
                        "{way:?}, {bounces} bounces: {ours}, not {right}"
                    );
                }
            }
        }
    }
}

/// What noise removers learn about a picture is what paths meet. It makes no difference who else
/// could have found that, and nothing that was only chosen is in it.
#[test]
fn guides_show_what_paths_meet() {
    // In a mirror that is a little rough, light is found in both ways.
    let mirror = made_of(OpenPbr {
        base_metalness: 1.0,
        specular_roughness: 0.2,
        ..Default::default()
    });
    let warm = vec3(0.9, 0.5, 0.1);
    // It hangs above the picture, and is only seen in the mirror.
    let shot = Shot {
        eye: dvec3(0.0, 1.5, 2.5),
        target: dvec3(0.0, 0.0, 0.6),
        ..shot()
    };
    let [both, chosen, met] = [Way::Both, Way::Chosen, Way::Met].map(|way| {
        let mut renderer = renderer_that_finds(way, RaySearch::Software);
        let mut scene = scene_with(&renderer, &floor(), None, Vec3::ONE, DAffine3::IDENTITY);
        let on_the_floor = at(0.0, 1e-3, 0.0) * size(3.0, 1.0, 3.0);
        add(&mut scene, &square(), mirror.clone(), on_the_floor);
        add(&mut scene, &square(), glowing(warm), at(0.0, 0.7, 0.0));
        let mut picture = renderer.new_picture(shot.size, shot.camera()).unwrap();
        picture.set_guides(Guides::Still).unwrap();
        renderer.finish(&mut scene, &mut picture, 4).unwrap();
        picture.read_guide(Guide::SurfaceColor).unwrap()
    });
    assert!(both == chosen && both == met);
    let is_warm = |color: &&Vec3| color.x > 1.5 * color.y && color.y > 1.5 * color.z;
    let warm = both.iter().filter(is_warm).count();
    assert!(warm > both.len() / 20, "{warm}");
}

/// The programs with which surfaces choose what glows take a while to make, and more so when it has
/// layers. Until then, only rays that happen to meet it bring its light. The picture is as bright,
/// and says that it will start over.
#[test]
fn what_glows_shines_before_its_programs_are_ready() {
    let mut renderer = renderer(RaySearch::Software);
    let mut scene = scene_with(&renderer, &floor(), None, Vec3::ONE, DAffine3::IDENTITY);
    let lamp = LightForm::Ball {
        center: dvec3(0.0, 2.5, 0.0),
        radius: 0.3,
    };
    scene.add_light(seen(lamp, 4.0 * Vec3::ONE)).unwrap();
    // Both hang above the camera, which does not see them from there.
    let to_world = at(0.0, 3.0, 0.0) * size(9.0, 1.0, 9.0);
    let dark = Material::matte(Vec3::ZERO);
    let above = add(&mut scene, &square(), dark, to_world);
    let material = scene.object(above).unwrap().material;
    // Nobody sees this. But so, surfaces with a coat can choose what glows before anybody can say
    // how bright something with a coat is.
    let coated = made_of(OpenPbr {
        coat_weight: 1.0,
        ..Default::default()
    });
    add(&mut scene, &square(), coated, at(0.0, -9.0, 0.0));
    let camera = Shot {
        eye: dvec3(0.0, 2.0, 0.5),
        ..shot()
    };
    for coat_weight in [0.0, 0.01] {
        let mut bright = glowing(Vec3::ONE);
        bright.settings.coat_weight = coat_weight;
        scene.set_material(material, bright).unwrap();
        let mut live = renderer
            .new_live_picture(camera.size, camera.camera())
            .unwrap();
        let mut provisional = Vec::new();
        let start = std::time::Instant::now();
        let last = loop {
            assert!(start.elapsed().as_secs() < 60, "{provisional:?}");
            let budget = live.usual_budget(&scene);
            live.advance(&mut renderer, &mut scene, budget).unwrap();
            let everything = wgpu::PollType::wait_indefinitely();
            test_gpu().device.poll(everything).unwrap();
            if let Some(best) = live.best() {
                let colors = best.read_color().unwrap();
                let mean = colors.iter().sum::<Vec3>().x / colors.len() as f32;
                if !best.is_provisional() {
                    break mean;
                }
                provisional.push(mean);
            }
        };
        assert!(!provisional.is_empty());
        for mean in provisional {
            assert!((mean / last - 1.0).abs() < 0.05, "{mean}, then {last}");
        }
    }
}
