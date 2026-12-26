//! Things that touch each other: a glass on a table, and a drink up to its walls. Between them is an
//! endlessly thin gap, so everything looks as if they were a little apart.

use glam::DQuat;

use super::floor::floor;
use super::lights::unseen;
use super::materials::{add, made_of};
use super::roles::{order, seen_by};
use super::skin::both;
use super::*;
use crate::{LightForm, ObjectId, OpenPbr, Rays, Role};

/// One of several plates that lie on each other.
#[derive(Debug, Clone, Copy)]
struct Plate {
    thickness: f64,
    ior: f32,
    /// How much light is lost in it on every meter.
    absorption: Vec3,
}

impl Plate {
    fn settings(&self) -> OpenPbr {
        // The color is what is left after this way, and it may not be too dark.
        let depth = 1.0 / self.absorption.max_element().max(1e-3);
        OpenPbr {
            transmission_weight: 1.0,
            transmission_color: (-depth * self.absorption).exp(),
            transmission_depth: depth,
            specular_ior: self.ior,
            specular_roughness: 0.0,
            ..Default::default()
        }
    }
}

/// What comes straight up from plates under a white sky, the lowest one first, if they lie on
/// something black that glows. Light goes back and forth between all of their sides.
fn seen_from_above(plates: &[Plate], glow: Vec3) -> Vec3 {
    let mut up = glow;
    let mut mirrored = Vec3::ZERO;
    for plate in plates {
        let share = ((plate.ior - 1.0) / (plate.ior + 1.0)).powi(2);
        let left = (-plate.thickness as f32 * plate.absorption).exp();
        for way in [Vec3::ONE, left] {
            up *= way;
            mirrored *= way * way;
            let rest = (1.0 - share) / (1.0 - share * mirrored);
            up *= rest;
            mirrored = share + (1.0 - share) * rest * mirrored;
        }
    }
    up + mirrored
}

/// Puts plates on a table that is so wide, one on the other. `place` takes all of it to its place in
/// the world, and there, light gets as far in them as it does here.
fn stack(
    scene: &mut Scene,
    plates: &[Plate],
    (table, width): (Material, f64),
    place: DAffine3,
    from_top: bool,
) {
    let grows = place.transform_vector3(DVec3::Y).length() as f32;
    let size = 0.4;
    let mut parts = vec![(table, width, -0.1, 0.0)];
    let mut top = 0.0;
    for plate in plates {
        let there = Plate {
            absorption: plate.absorption / grows,
            ..*plate
        };
        parts.push((made_of(there.settings()), size, top, top + plate.thickness));
        top += plate.thickness;
    }
    if from_top {
        parts.reverse();
    }
    for (i, (material, size, low, high)) in parts.into_iter().enumerate() {
        // Each is turned in another way, so that rounding differs.
        let turn = DAffine3::from_rotation_y([0.0, 0.7, 1.9, 2.5][i % 4]);
        if size > 1.0 {
            // The points of something large are that far apart, and each is rounded on its own. In its
            // middle that would add up to nothing. And there is only its upper side, so that light
            // that gets below it is lost.
            let wide = size / 100.0;
            let middle = DAffine3::from_translation(dvec3(0.13 * size, high, 0.22 * size));
            let to_world = place * middle * DAffine3::from_scale(DVec3::splat(wide)) * turn;
            let (points, triangles) = floor();
            let there = |point: Vec3| to_world.transform_point3(point.as_dvec3()).as_vec3();
            let plain = (points.into_iter().map(there).collect(), triangles);
            add(scene, &plain, material, DAffine3::IDENTITY);
            continue;
        }
        let middle = DVec3::Y * (low + high) / 2.0;
        let form = dvec3(size, high - low, size);
        let to_world =
            place * DAffine3::from_scale_rotation_translation(form, DQuat::IDENTITY, middle) * turn;
        add(scene, &cube(), material, to_world);
    }
}

/// Where stacks stand: as they are, turned and stretched, mirrored, far away, small and large.
fn places() -> [(&'static str, DAffine3); 6] {
    let turned = DAffine3::from_rotation_z(0.4) * DAffine3::from_rotation_x(-0.8);
    let at = DAffine3::from_translation;
    let sized = |size: f64| DAffine3::from_scale(DVec3::splat(size));
    [
        ("as it is", DAffine3::IDENTITY),
        ("turned", at(dvec3(0.3, 1.7, -0.9)) * turned),
        (
            "mirrored",
            turned * DAffine3::from_scale(dvec3(-1.0, 1.0, 1.0)),
        ),
        ("far away", at(dvec3(300.0, -70.0, 550.0)) * turned),
        ("small", at(dvec3(0.1, 0.0, 0.2)) * turned * sized(0.02)),
        ("large", turned * sized(500.0)),
    ]
}

/// A camera that looks straight down on such a stack.
fn from_above(place: DAffine3) -> Shot {
    Shot {
        eye: place.transform_point3(dvec3(0.02, 2.0, 0.02)),
        target: place.transform_point3(dvec3(0.01, 0.0, 0.02)),
        half_width: 0.005,
        size: uvec2(96, 96),
    }
}

const CLEAR: Plate = Plate {
    thickness: 0.1,
    ior: 1.5,
    absorption: Vec3::ZERO,
};
const GLASS: Plate = Plate {
    thickness: 0.02,
    ior: 1.5,
    absorption: vec3(9.0, 3.0, 1.0),
};
const DRINK: Plate = Plate {
    thickness: 0.06,
    ior: 1.33,
    absorption: vec3(1.0, 9.0, 20.0),
};
const DENSE: Plate = Plate {
    thickness: 0.03,
    ior: 2.2,
    absorption: vec3(5.0, 0.0, 12.0),
};
/// Light notices every tenth of a millimeter in there.
const DARK_FILM: Plate = Plate {
    thickness: 0.002,
    ior: 1.5,
    absorption: vec3(200.0, 30.0, 100.0),
};
/// What the table gives off, where it glows.
const GLOW: Vec3 = vec3(3.0, 2.0, 1.0);

/// How far a stack is from what is right, at worst in one of the colors. The table glows and is so
/// wide. `add_more` puts something else into the scene.
fn stack_is_off(
    renderer: &mut Renderer,
    plates: &[Plate],
    (glow, width): (Vec3, f64),
    (place, from_top): (DAffine3, bool),
    add_more: impl Fn(&mut Scene),
) -> f32 {
    let table = OpenPbr {
        base_weight: 0.0,
        specular_weight: 0.0,
        emission_luminance: 1.0,
        emission_color: glow,
        ..Default::default()
    };
    let mut scene = renderer.new_scene().unwrap();
    scene.set_sky(Sky::even(Vec3::ONE)).unwrap();
    stack(&mut scene, plates, (made_of(table), width), place, from_top);
    add_more(&mut scene);
    let (colors, _) = from_above(place).draw(renderer, &mut scene, 40, 6);
    let ours = colors.iter().sum::<Vec3>() / colors.len() as f32;
    (ours / seen_from_above(plates, glow) - 1.0)
        .abs()
        .max_element()
}

/// Light that leaves something meets what touches it, and nothing else. And it knows afterwards
/// what it is in.
#[test]
fn plates_that_touch_let_as_much_light_through_as_they_should() {
    let stacks: [(&str, &[Plate]); 5] = [
        ("a block", &[CLEAR]),
        ("a dark film", &[DARK_FILM]),
        ("a drink in a glass", &[GLASS, DRINK]),
        ("one glass on another", &[GLASS, GLASS]),
        ("many", &[GLASS, DRINK, DENSE, DRINK, GLASS]),
    ];
    let mut renderer = renderer(RaySearch::Software);
    let mut wrong = Vec::new();
    for (name, place) in places() {
        for (what, plates) in stacks {
            for glow in [Vec3::ZERO, GLOW] {
                for from_top in [false, true] {
                    let (table, at) = ((glow, 0.4), (place, from_top));
                    let off = stack_is_off(&mut renderer, plates, table, at, |_| ());
                    if off > 0.02 {
                        wrong.push(format!("{what}, {name}, {glow}, {from_top}: {off}"));
                    }
                }
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// Rounding moves a plain of kilometers further up or down than other things. Light that leaves what
/// lies on it meets it nevertheless, and nothing that is above a thin glass.
#[test]
fn plates_lie_on_a_wide_plain() {
    let thin = Plate {
        thickness: 0.002,
        ..GLASS
    };
    let mut renderer = renderer(RaySearch::Software);
    let mut wrong = Vec::new();
    for (what, plates) in [("a block", &[CLEAR][..]), ("a drink", &[thin, DRINK])] {
        for turn in 0..16 {
            let turned = f64::from(turn as u32);
            let axis = dvec3(turned.sin(), (1.7 * turned).cos(), 0.3);
            let place = DAffine3::from_axis_angle(axis.normalize(), 1.3 * turned + 0.4);
            let place = DAffine3::from_translation(axis) * place;
            let plain = (GLOW, [1e3, 1e4][turn / 2 % 2]);
            let off = stack_is_off(&mut renderer, plates, plain, (place, turn % 2 == 0), |_| ());
            if off > 0.02 {
                wrong.push(format!("{what}, turned {turn} times: {off}"));
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// This lamp has triangles that are hardly larger than what rounding does to them that far from
/// zero. What lies on it covers it nevertheless.
#[test]
fn what_lies_on_a_lamp_covers_it() {
    const SIDE: u32 = 40;
    const ROW: u32 = SIDE + 1;
    let points = (0..ROW * ROW).map(|i| {
        let [across, along] = [i % ROW, i / ROW].map(|n| n as f32 / SIDE as f32 - 0.5);
        vec3(across, 0.0, along)
    });
    let squares = (0..SIDE * SIDE).map(|i| i / SIDE * ROW + i % SIDE);
    let triangles = squares.flat_map(|i| [[i, i + ROW, i + ROW + 1], [i, i + ROW + 1, i + 1]]);
    let lamp = (points.collect(), triangles.collect());
    let black = OpenPbr {
        base_weight: 0.0,
        specular_weight: 0.0,
        ..Default::default()
    };
    let glowing = OpenPbr {
        emission_luminance: 100.0,
        ..black
    };
    let sheet = OpenPbr {
        geometry_thin_walled: true,
        ..black
    };
    let white = Material::matte(Vec3::ONE).settings;
    let (_, place) = places()[3];
    let mut renderer = renderer(RaySearch::Software);
    // How wide the sheet is: once it is far too small to cover the lamp.
    let brightest = [0.001, 0.4].map(|width| {
        let mut scene = renderer.new_scene().unwrap();
        for (mesh, settings, size, middle) in [
            (&lamp, glowing, dvec3(0.1, 1.0, 0.1), DVec3::ZERO),
            (
                &floor(),
                sheet,
                dvec3(width / 100.0, 1.0, width / 100.0),
                DVec3::ZERO,
            ),
            (&cube(), white, DVec3::splat(0.1), dvec3(-0.1, 0.1, 0.0)),
        ] {
            let at = DAffine3::from_translation(middle) * DAffine3::from_scale(size);
            add(&mut scene, mesh, made_of(settings), place * at);
        }
        let (colors, _) = from_the_side(place).draw(&mut renderer, &mut scene, 16, 4);
        colors
            .into_iter()
            .map(Vec3::max_element)
            .fold(0.0, f32::max)
    });
    assert!(brightest[0] > 1.0 && brightest[1] == 0.0, "{brightest:?}");
}

/// There is a program for scenes with holes, one for those in which some rays see more than others,
/// and one for those in which some things are in front of others.
#[test]
fn every_program_that_searches_knows_what_touches() {
    let adds: [(&str, f32, Role); 3] = [
        ("something with holes", 0.5, Role::default()),
        ("something unseen", 1.0, seen_by(!Rays::CAMERA)),
        ("something in front of others", 1.0, order(1)),
    ];
    let mut renderer = renderer(RaySearch::Software);
    let mut wrong = Vec::new();
    for (name, place) in &places()[..2] {
        for (what, opacity, role) in adds {
            let aside = |scene: &mut Scene| {
                let mut material = Material::matte(Vec3::ZERO);
                material.settings.geometry_opacity = opacity;
                let size = DAffine3::from_scale(DVec3::splat(1e-3));
                let at = DAffine3::from_translation(dvec3(1.0, 1.0, 1.0));
                let object = add(scene, &cube(), material, *place * at * size);
                scene.set_role(object, role).unwrap();
            };
            for glow in [Vec3::ZERO, GLOW] {
                let plates = [GLASS, DRINK, DENSE];
                let (table, at) = ((glow, 0.4), (*place, true));
                let off = stack_is_off(&mut renderer, &plates, table, at, aside);
                if off > 0.02 {
                    wrong.push(format!("{what}, {name}, {glow}: {off}"));
                }
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// Skin without any shine, in which light gets so far on average until it turns or is lost.
fn skin(color: Vec3, way: f32) -> OpenPbr {
    OpenPbr {
        subsurface_weight: 1.0,
        subsurface_color: color,
        subsurface_radius: way,
        subsurface_radius_scale: Vec3::ONE,
        specular_weight: 0.0,
        ..Default::default()
    }
}

fn clear_glass() -> OpenPbr {
    OpenPbr {
        transmission_weight: 1.0,
        specular_roughness: 0.0,
        ..Default::default()
    }
}

/// Things that lie on each other: how wide and how high each of them is, and where its lower side
/// is. Something without any height is a sheet.
type Pile = Vec<(OpenPbr, f64, f64, f64)>;

fn pile(scene: &mut Scene, things: &Pile, place: DAffine3) -> Vec<ObjectId> {
    let mut put = |&(settings, width, height, low): &(OpenPbr, f64, f64, f64)| {
        let (mesh, size) = if height == 0.0 {
            (floor(), dvec3(width / 100.0, 1.0, width / 100.0))
        } else {
            (cube(), dvec3(width, height, width))
        };
        let middle = DVec3::Y * (low + height / 2.0);
        let to_world =
            place * DAffine3::from_scale_rotation_translation(size, DQuat::IDENTITY, middle);
        add(scene, &mesh, made_of(settings), to_world)
    };
    things.iter().map(&mut put).collect()
}

/// The pixels in a row.
const SIDE: u32 = 192;

/// A picture of a pile, with the table around it.
fn from_the_side(place: DAffine3) -> Shot {
    Shot {
        eye: place.transform_point3(dvec3(0.5, 0.8, 1.2)),
        target: place.transform_point3(dvec3(0.0, 0.05, 0.0)),
        half_width: 0.16,
        size: uvec2(SIDE, SIDE),
    }
}

/// Between white things that touch each other, no light gets lost and none is made up. So nobody can
/// see them under an even sky.
#[test]
fn white_things_that_touch_vanish() {
    let glass = clear_glass();
    let candle = skin(Vec3::ONE, 0.03);
    let milk = OpenPbr {
        transmission_color: Vec3::splat((-1.0f32).exp()),
        transmission_depth: 0.03,
        transmission_scatter: Vec3::ONE,
        ..glass
    };
    let pane = OpenPbr {
        geometry_thin_walled: true,
        ..glass
    };
    let frosted = OpenPbr {
        specular_roughness: 0.4,
        ..pane
    };
    let piles: [(&str, Pile); 6] = [
        ("a candle", vec![(candle, 0.2, 0.1, 0.0)]),
        ("milk", vec![(milk, 0.2, 0.1, 0.0)]),
        ("glass", vec![(glass, 0.2, 0.1, 0.0)]),
        (
            "a candle on glass",
            vec![(glass, 0.3, 0.02, 0.0), (candle, 0.2, 0.08, 0.02)],
        ),
        (
            "milk on a candle",
            vec![(candle, 0.3, 0.03, 0.0), (milk, 0.2, 0.08, 0.03)],
        ),
        (
            "a candle on panes",
            vec![
                (pane, 0.4, 0.05, 0.0),
                (frosted, 0.3, 0.0, 0.05),
                (candle, 0.2, 0.05, 0.05),
            ],
        ),
    ];
    let mut renderer = renderer(RaySearch::Software);
    let mut wrong = Vec::new();
    // Each in another place.
    for ((what, things), (name, place)) in piles.iter().zip(places()) {
        let size = place.transform_vector3(DVec3::Y).length() as f32;
        let mut there: Pile = vec![(Material::matte(Vec3::ONE).settings, 1.0, 0.0, 0.0)];
        there.extend(things.iter().map(|&(settings, width, height, low)| {
            let settings = OpenPbr {
                subsurface_radius: size * settings.subsurface_radius,
                transmission_depth: size * settings.transmission_depth,
                ..settings
            };
            (settings, width, height, low)
        }));
        let mut scene = renderer.new_scene().unwrap();
        scene.set_sky(Sky::even(Vec3::ONE)).unwrap();
        pile(&mut scene, &there, place);
        let (colors, _) = from_the_side(place).draw(&mut renderer, &mut scene, 100, 4);
        let ours = colors.iter().sum::<Vec3>() / colors.len() as f32;
        if !ours.abs_diff_eq(Vec3::ONE, 0.004) {
            wrong.push(format!("{what}, {name}: {ours}"));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// How wide and how high things are that stand on each other, and the rays that see the one at the
/// top.
type Tower = (&'static str, Vec<(OpenPbr, f64, f64)>, Rays);

/// Whether things touch or are a tenth of a millimeter apart makes no difference that anybody could
/// see: not to the light from lamps, not to that from things that glow, and not to shadows. A strong
/// lamp is below the ground, and nothing of its light may come through.
#[test]
fn things_that_touch_look_as_if_they_were_a_little_apart() {
    let candle = skin(vec3(0.9, 0.5, 0.3), 0.02);
    let matte = Material::matte(vec3(0.7, 0.4, 0.2)).settings;
    let glass = OpenPbr {
        transmission_color: vec3(0.5, 0.7, 0.9),
        transmission_depth: 0.1,
        ..clear_glass()
    };
    let rough = OpenPbr {
        specular_roughness: 0.5,
        ..glass
    };
    let milk = OpenPbr {
        transmission_depth: 0.03,
        transmission_scatter: vec3(0.6, 0.5, 0.1),
        ..glass
    };
    let glowing = OpenPbr {
        emission_luminance: 2.0,
        ..matte
    };
    let frosted = OpenPbr {
        geometry_thin_walled: true,
        ..rough
    };
    let ground = (matte, 1000.0, 0.0);
    let lamp = (glowing, 0.5, 0.0);
    let all = Rays::all();
    let towers: [Tower; 9] = [
        ("a candle", vec![ground, (candle, 0.2, 0.1)], all),
        (
            "a candle on glass that only throws a shadow",
            vec![ground, (glass, 0.3, 0.02), (candle, 0.2, 0.08)],
            !Rays::CAMERA,
        ),
        ("milk", vec![ground, (milk, 0.2, 0.1)], all),
        ("rough glass", vec![ground, (rough, 0.2, 0.1)], all),
        (
            "a candle on glass",
            vec![ground, (glass, 0.3, 0.02), (candle, 0.2, 0.08)],
            all,
        ),
        ("a candle on a lamp", vec![lamp, (candle, 0.2, 0.05)], all),
        ("rough glass on a lamp", vec![lamp, (rough, 0.2, 0.05)], all),
        ("a pane on a lamp", vec![lamp, (frosted, 0.2, 0.0)], all),
        (
            "a block on a pane on a lamp",
            vec![lamp, (frosted, 0.4, 0.0), (matte, 0.1, 0.1)],
            all,
        ),
    ];
    let shot = from_the_side(DAffine3::IDENTITY);
    let mut renderer = renderer(RaySearch::Software);
    let mut wrong = Vec::new();
    for (what, things, seen_by_rays) in &towers {
        // Rounding moves something large further up or down than what stands on it. But if they are
        // apart, the ground is small enough to stay clear of it.
        let [apart, touching] = [(1e-4, 10.0), (0.0, 1000.0)].map(|(gap, widest)| {
            let mut scene = renderer.new_scene().unwrap();
            let mut top = 0.0;
            let things = things.iter().map(|&(settings, width, height)| {
                let low = top;
                top += height + gap;
                (settings, width.min(widest), height, low)
            });
            let ids = pile(&mut scene, &things.collect(), DAffine3::IDENTITY);
            let role = seen_by(*seen_by_rays);
            scene.set_role(*ids.last().unwrap(), role).unwrap();
            for (height, light) in [(0.25, 20.0), (-0.25, 500.0)] {
                let lamp = LightForm::Ball {
                    center: dvec3(0.4, height, 0.1),
                    radius: 0.05,
                };
                scene.add_light(unseen(lamp, Vec3::splat(light))).unwrap();
            }
            let (colors, _) = shot.draw(&mut renderer, &mut scene, 24, 64);
            colors
        });
        // Large pieces of the picture have little noise.
        const PIECE: u32 = 32;
        let mean = |colors: &[Vec3], x: u32, y: u32| {
            let pixels = (0..PIECE).flat_map(|i| (0..PIECE).map(move |j| (y + i) * SIDE + x + j));
            let sum = pixels.map(|pixel| colors[pixel as usize]).sum::<Vec3>();
            sum / (PIECE * PIECE) as f32
        };
        for y in (0..SIDE).step_by(PIECE as usize) {
            for x in (0..SIDE).step_by(PIECE as usize) {
                let [right, ours] = [&apart, &touching].map(|colors| mean(colors, x, y));
                let off = ((ours - right) / (right + 0.02)).abs().max_element();
                if off > 0.05 {
                    wrong.push(format!("{what} at {x}, {y}: {ours}, not {right}"));
                }
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// Whether bricks are parts of one shape or things of their own makes no difference: light goes out
/// of one and into the next. The same chances lead to the same paths, so this needs few samples.
#[test]
fn bricks_in_one_shape_look_like_things_of_their_own() {
    let glass = clear_glass();
    let green = OpenPbr {
        transmission_color: vec3(0.3, 0.9, 0.5),
        transmission_depth: 0.1,
        ..glass
    };
    let milk = OpenPbr {
        transmission_scatter: Vec3::splat(0.5),
        ..green
    };
    let wax = skin(vec3(0.9, 0.6, 0.4), 0.05);
    // They do not begin at the same place in each direction, so that not all walls end in a line.
    let bricks: Vec<Vec3> = (0..18)
        .map(|i| {
            let row = (i / 3 % 3) as f32;
            let across = (i % 3) as f32 + 0.5 * (row % 2.0);
            vec3(0.2 * across - 0.25, 0.1 * row - 0.1, 0.1 * (i / 9) as f32)
        })
        .collect();
    let brick = || -> Mesh {
        let (points, triangles) = cube();
        let size = vec3(0.2, 0.1, 0.1);
        (
            points.into_iter().map(|point| size * point).collect(),
            triangles,
        )
    };
    let nothing: Mesh = (Vec::new(), Vec::new());
    let wall = bricks
        .iter()
        .fold(nothing, |wall, &place| both(wall, brick(), place));
    let shot = Shot {
        eye: dvec3(0.6, 0.4, 1.0),
        target: DVec3::ZERO,
        half_width: 0.3,
        size: uvec2(96, 96),
    };
    let mut renderer = renderer(RaySearch::Software);
    let mut wrong = Vec::new();
    for (what, settings) in [
        ("clear", glass),
        ("green", green),
        ("milk", milk),
        ("wax", wax),
    ] {
        let [right, ours] = [false, true].map(|is_one| {
            let mut scene = renderer.new_scene().unwrap();
            scene.set_sky(Sky::even(vec3(0.5, 0.6, 0.7))).unwrap();
            let gray = Material::matte(Vec3::splat(0.6));
            add(
                &mut scene,
                &floor(),
                gray,
                DAffine3::from_translation(-0.15 * DVec3::Y),
            );
            let red = Material::matte(vec3(0.9, 0.2, 0.1));
            add(
                &mut scene,
                &cube(),
                red,
                DAffine3::from_translation(dvec3(0.0, 0.0, -1.0)),
            );
            if is_one {
                add(&mut scene, &wall, made_of(settings), DAffine3::IDENTITY);
            } else {
                for place in &bricks {
                    let to_world = DAffine3::from_translation(place.as_dvec3());
                    add(&mut scene, &brick(), made_of(settings), to_world);
                }
            }
            let (colors, _) = shot.draw(&mut renderer, &mut scene, 32, 16);
            colors
        });
        let off = right.iter().zip(&ours).filter(|(right, ours)| {
            let off = (**right - **ours).abs() / right.max(Vec3::splat(0.05));
            off.max_element() > 0.05
        });
        let off = off.count() as f32 / right.len() as f32;
        if off > 0.01 {
            wrong.push(format!("{what}: {off} of the pixels are not the same"));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}
