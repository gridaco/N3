//! Surfaces with holes, and surfaces that are only partly there.

use glam::{Vec4, vec4};
use wgpu::TextureFormat;

use super::floor::{floor, floor_shot};
use super::glow::{floor_below, placed, square};
use super::lights::{Way, renderer_that_finds, unseen};
use super::materials::{add, made_of};
use super::*;
use crate::{Beyond, LightForm, ObjectId, OpenPbr, Rays, Role, Setting, Space, Step, Texture};

/// So many surfaces a ray can go through that are there in part: `MOST_VEILS` in `holes.wgsl`.
const MOST_VEILS: usize = 64;

/// The opacity of a veil that nobody sees, but it is there.
const HARDLY: f32 = 1e-7;

/// Glows, and gives no other light back.
pub(super) fn glowing(color: Vec3, opacity: f32) -> Material {
    let mut material = Material::unlit(color);
    material.settings.geometry_opacity = opacity;
    material
}

/// Two by two meters, upright.
pub(super) fn sheet() -> Mesh {
    let points = vec![
        vec3(-1.0, -1.0, 0.0),
        vec3(1.0, -1.0, 0.0),
        vec3(1.0, 1.0, 0.0),
        vec3(-1.0, 1.0, 0.0),
    ];
    (points, vec![[0, 1, 2], [0, 2, 3]])
}

/// Hangs up sheets behind each other, one millimeter apart, the first one in front.
fn hang(scene: &mut Scene, materials: impl IntoIterator<Item = Material>) -> Vec<ObjectId> {
    let place = |i: usize| DAffine3::from_translation(dvec3(0.0, 0.0, -0.001 * i as f64));
    let materials = materials.into_iter().enumerate();
    materials
        .map(|(i, material)| add(scene, &sheet(), material, place(i)))
        .collect()
}

/// Sees the middle of a sheet and nothing beyond its edges.
const SHOT: Shot = Shot {
    eye: dvec3(0.0, 0.0, 2.0),
    target: DVec3::ZERO,
    half_width: 0.4,
    size: uvec2(16, 16),
};

#[test]
fn veils_show_what_is_behind_them() {
    let veils = [(Vec3::X, 0.25), (Vec3::Y, 0.5), (Vec3::Z, 0.8)];
    let backdrop = vec3(0.3, 0.6, 0.9);
    let (mut right, mut left) = (Vec3::ZERO, 1.0);
    for (color, opacity) in veils {
        right += left * opacity * color;
        left *= 1.0 - opacity;
    }
    right += left * backdrop;
    for search in searches() {
        let mut renderer = renderer(search);
        let mut scene = renderer.new_scene().unwrap();
        scene.set_sky(Sky::even(backdrop)).unwrap();
        let ids = hang(
            &mut scene,
            veils.map(|(color, there)| glowing(color, there)),
        );
        let (colors, hits) = SHOT.draw(&mut renderer, &mut scene, 0, 1024);
        let error = largest_error(&colors, right);
        assert!(error < 0.005, "{search:?}: off by {error}");
        // The first one lets three quarters through, and both together three eighths.
        let second = Some(Seen::Object(ids[1]));
        assert!(hits.iter().all(|hit| hit.seen == second), "{search:?}");
    }
}

/// A black veil takes its share of the light, however the light is found. Networks can come up
/// with any opacity, but nothing is less there than not at all.
#[test]
fn a_veil_dims_a_lamp() {
    let shot = Shot {
        size: uvec2(48, 32),
        ..floor_shot()
    };
    let lamp = LightForm::Ball {
        center: 12.0 * DVec3::Y,
        radius: 4.0,
    };
    // Above the camera.
    let to_world = DAffine3::from_translation(7.0 * DVec3::Y);
    for search in searches() {
        for way in [Way::Both, Way::Chosen, Way::Met] {
            let mut renderer = renderer_that_finds(way, search);
            let mut scene = scene_with(&renderer, &floor(), None, Vec3::ONE, DAffine3::IDENTITY);
            scene.add_light(unseen(lamp, Vec3::ONE)).unwrap();
            let mut light = |scene: &mut Scene| {
                let (colors, _) = shot.draw(&mut renderer, scene, 0, 256);
                colors.iter().sum::<Vec3>().x
            };
            let all = light(&mut scene);
            let black = || glowing(Vec3::ZERO, 1.0);
            let veil = add(&mut scene, &floor(), black(), to_world);
            let veil = scene.object(veil).unwrap().material;
            for (opacity, left) in [(0.3, 0.7), (-1.0, 1.0), (2.0, 0.0)] {
                let mut material = black();
                let opacity = material.network.add(Step::value(opacity));
                material.network.set(Setting::GeometryOpacity, opacity);
                scene.set_material(veil, material).unwrap();
                let share = light(&mut scene) / all;
                assert!(
                    (share - left).abs() < 0.003,
                    "{search:?}: {share}, not {left}"
                );
            }
        }
    }
}

/// Light on its way from a lamp loses a share at each of them, whichever is found first, and however
/// little is left. But a wall behind the lamp takes nothing.
#[test]
fn every_veil_takes_its_share_of_a_lamp() {
    const VEILS: u32 = 12;
    let shot = Shot {
        size: uvec2(48, 32),
        ..floor_shot()
    };
    let lamp = LightForm::Ball {
        center: 12.0 * DVec3::Y,
        radius: 4.0,
    };
    // All in one shape, and each is a single triangle. So a leaf of the tree has two of them.
    let corners = [
        vec3(-60.0, 0.0, -40.0),
        vec3(0.0, 0.0, 80.0),
        vec3(60.0, 0.0, -40.0),
    ];
    let veils = |place: fn(f64) -> DAffine3| -> Mesh {
        let points = (0..VEILS).flat_map(|i| {
            let place = place(i.into()).as_affine3();
            corners.map(|corner| place.transform_point3(corner))
        });
        let triangles = (0..VEILS).map(|i| [0, 1, 2].map(|corner| 3 * i + corner));
        (points.collect(), triangles.collect())
    };
    // Whatever comes first in a leaf is the nearest from one side, and not from the other.
    let stack = veils(|i| DAffine3::from_translation(0.01 * i * DVec3::Y));
    // Like the pages of an open book. On one side light meets them in another order than on the
    // other, and their boxes are nearly the same.
    let book = veils(|i| DAffine3::from_rotation_z(0.05 * (i - 5.5)));
    for search in searches() {
        for (veils, turn) in [(&stack, 0.0), (&stack, std::f64::consts::PI), (&book, 0.0)] {
            let mut renderer = renderer_that_finds(Way::Chosen, search);
            let mut scene = scene_with(&renderer, &floor(), None, Vec3::ONE, DAffine3::IDENTITY);
            scene.add_light(unseen(lamp, Vec3::ONE)).unwrap();
            let behind = DAffine3::from_translation(20.0 * DVec3::Y);
            add(&mut scene, &floor(), glowing(Vec3::ZERO, 1.0), behind);
            let (all, _) = shot.draw(&mut renderer, &mut scene, 0, 4);
            let to_world =
                DAffine3::from_translation(7.0 * DVec3::Y) * DAffine3::from_rotation_x(turn);
            add(&mut scene, veils, glowing(Vec3::ZERO, 0.35), to_world);
            let (dimmed, _) = shot.draw(&mut renderer, &mut scene, 0, 4);
            for (dimmed, all) in dimmed.into_iter().zip(all) {
                let right = all * 0.65_f32.powi(VEILS as i32);
                assert!(
                    all.x > 0.0 && dimmed.abs_diff_eq(right, 1e-5 * all.x),
                    "{search:?}, turned by {turn}: {dimmed}, not {right}"
                );
            }
        }
    }
}

/// A veil takes nothing from light that goes away from it, whatever else is in the scene. Where
/// things may touch, or some rays see more than others, rays look at what is a little behind them.
#[test]
fn veils_do_not_shade_themselves() {
    let (height, radius) = (12.0, 4.0);
    let lamp = LightForm::Ball {
        center: height * DVec3::Y,
        radius: radius as f32,
    };
    // How bright something white is there, right below the lamp.
    let lit = |above: f64| (radius / (height - above)).powi(2) as f32;
    let shot = Shot {
        half_width: 0.05,
        size: uvec2(16, 16),
        ..floor_shot()
    };
    let half = OpenPbr {
        geometry_opacity: 0.5,
        ..Material::matte(Vec3::ONE).settings
    };
    // Cut out with a pattern, and that says that all of it is there.
    let mut leaf = Material::matte(Vec3::ONE);
    let there = leaf.network.add(Step::value(1.0));
    leaf.network.set(Setting::GeometryOpacity, there);
    let glass = OpenPbr {
        transmission_weight: 1.0,
        ..Default::default()
    };
    let unseen_by_cameras = Role {
        seen_by: Rays::all() - Rays::CAMERA,
        ..Default::default()
    };
    for search in searches() {
        let mut renderer = renderer(search);
        for (has_glass, has_roles) in [(false, false), (true, false), (false, true), (true, true)] {
            for above in [0.1, 0.001] {
                for (what, material, right) in [
                    ("a veil", made_of(half), 0.5 * lit(above) + 0.25 * lit(0.0)),
                    ("a leaf", leaf.clone(), lit(above)),
                ] {
                    let mut scene =
                        scene_with(&renderer, &floor(), None, Vec3::ONE, DAffine3::IDENTITY);
                    scene.add_light(unseen(lamp, Vec3::ONE)).unwrap();
                    let to_world = DAffine3::from_translation(above * DVec3::Y)
                        * DAffine3::from_scale(DVec3::splat(0.1));
                    add(&mut scene, &floor(), material, to_world);
                    let far = |x: f64| DAffine3::from_translation(dvec3(x, 3.0, 45.0));
                    if has_glass {
                        add(&mut scene, &cube(), made_of(glass), far(0.0));
                    }
                    if has_roles {
                        let id = add(&mut scene, &cube(), Material::matte(Vec3::ONE), far(30.0));
                        scene.set_role(id, unseen_by_cameras).unwrap();
                    }
                    let (colors, _) = shot.draw(&mut renderer, &mut scene, 0, 64);
                    let ours = colors.iter().sum::<Vec3>() / colors.len() as f32;
                    assert!(
                        ours.abs_diff_eq(Vec3::splat(right), 0.01 * right),
                        "{search:?}, {what} {above} above the floor, glass {has_glass}, roles \
                         {has_roles}: {ours}, not {right}"
                    );
                }
            }
        }
    }
}

/// What a ray hears about one surface says nothing about the next.
#[test]
fn rays_ask_about_every_surface() {
    // Two triangles in one leaf of the tree. One is red, the other green, and one is a hole.
    let large = |z: f32| [vec3(-4.0, -2.0, z), vec3(4.0, -2.0, z), vec3(0.0, 4.0, z)];
    let points = [large(0.2), large(-0.2)].concat();
    let one_is_a_hole = |red_is_there: bool| {
        let mut material = glowing(Vec3::ONE, 1.0);
        let network = &mut material.network;
        let place = network.add(Step::Position(Space::Shape));
        let height = network.add(Step::Pick(place, [2; 4]));
        let mut either = |red: Vec4, green: Vec4| {
            let choice = Step::Choose {
                this: height,
                that: network.add(Step::value(0.0)),
                then: network.add(Step::Value(red)),
                otherwise: network.add(Step::Value(green)),
            };
            network.add(choice)
        };
        let color = either(Vec3::X.extend(1.0), Vec3::Y.extend(1.0));
        let there = |yes: bool| Vec4::splat(f32::from(yes));
        let opacity = either(there(red_is_there), there(!red_is_there));
        network.set(Setting::EmissionColor, color);
        network.set(Setting::GeometryOpacity, opacity);
        material
    };
    let by_network = |color, opacity| {
        let mut material = glowing(color, 1.0);
        let opacity = material.network.add(Step::value(opacity));
        material.network.set(Setting::GeometryOpacity, opacity);
        material
    };
    for search in searches() {
        let mut renderer = renderer(search);
        let mut color_of = |things: Vec<(Mesh, Material, DAffine3)>| {
            let mut scene = renderer.new_scene().unwrap();
            for (mesh, material, to_world) in things {
                add(&mut scene, &mesh, material, to_world);
            }
            let (colors, _) = SHOT.draw(&mut renderer, &mut scene, 0, 4);
            assert!(colors.iter().all(|color| *color == colors[0]), "{colors:?}");
            colors[0]
        };
        // Either may be the first one in the leaf, and either the first one on the way.
        for triangles in [[[0, 1, 2], [3, 4, 5]], [[3, 4, 5], [0, 1, 2]]] {
            for turn in [0.0, std::f64::consts::PI] {
                for red_is_there in [true, false] {
                    let mesh = (points.clone(), triangles.to_vec());
                    let to_world = DAffine3::from_rotation_y(turn);
                    let color = color_of(vec![(mesh, one_is_a_hole(red_is_there), to_world)]);
                    let right = if red_is_there { Vec3::X } else { Vec3::Y };
                    let what = format!("{triangles:?}, turned by {turn}");
                    assert_eq!(color, right, "{search:?}, {what}");
                }
            }
        }

        // The box of the green sheet begins in front of the red one, so that comes later, but it
        // is nearer. And it is a hole.
        let leans = DAffine3::from_translation(-DVec3::Z)
            * DAffine3::from_rotation_x(0.5)
            * DAffine3::from_scale(DVec3::splat(4.0));
        let color = color_of(vec![
            (sheet(), by_network(Vec3::Y, 1.0), leans),
            (sheet(), by_network(Vec3::X, 0.0), DAffine3::IDENTITY),
        ]);
        assert_eq!(color, Vec3::Y, "{search:?}");
    }
}

/// One picture says where a sheet is and how it glows there.
#[test]
fn a_picture_cuts_holes() {
    // Four by four squares. Every other one is a hole.
    let is_there = |x: i32, y: i32| (x + y).rem_euclid(2) == 0;
    let pixel = |i: i32| [255, 0, 0, if is_there(i % 4, i / 4) { 255 } else { 0 }];
    let bytes: Vec<u8> = (0..16).flat_map(pixel).collect();
    let texture = Texture {
        size: uvec2(4, 4),
        format: TextureFormat::Rgba8Unorm,
        bytes: &bytes,
    };
    // How much of the sheet is there, a few squares to the right of its corner and below it.
    let there = |at: Vec2| {
        let (low, share) = ((at - 0.5).floor(), (at - 0.5).fract_gl());
        let corner = |x: i32, y: i32| {
            let is_there = is_there(low.x as i32 + x, low.y as i32 + y);
            f32::from(u8::from(is_there))
        };
        let row = |y| corner(0, y) + share.x * (corner(1, y) - corner(0, y));
        row(0) + share.y * (row(1) - row(0))
    };

    let size = uvec2(64, 64);
    let to_world = DAffine3::from_translation(DVec3::Z);
    // The middle of the sheet, three by three squares.
    let camera = Camera::centered(to_world, Projection::Parallel, 0.75, 1.0);
    for search in searches() {
        let mut renderer = renderer(search);
        let mut scene = renderer.new_scene().unwrap();
        let texture = scene.add_texture(&texture).unwrap();
        let mut material = glowing(Vec3::ONE, 1.0);
        let network = &mut material.network;
        let position = network.add(Step::Position(Space::Shape));
        let half = [
            vec4(0.5, 0.0, 0.0, 0.5),
            vec4(0.0, 0.5, 0.0, 0.5),
            Vec4::ZERO,
        ];
        let picture = Step::Texture {
            texture,
            place: network.add(Step::Transform(position, half)),
            beyond: [Beyond::Repeat; 2],
            otherwise: Vec4::ZERO,
        };
        let picture = network.add(picture);
        let opacity = network.add(Step::Pick(picture, [3; 4]));
        network.set(Setting::EmissionColor, picture);
        network.set(Setting::GeometryOpacity, opacity);
        let ids = hang(&mut scene, [material, glowing(Vec3::Y, 1.0)]);

        let mut picture = renderer.new_picture(size, camera).unwrap();
        renderer.finish(&mut scene, &mut picture, 256).unwrap();
        let hits = picture.read_first_hits().unwrap();
        for (i, color) in picture.read_color().unwrap().into_iter().enumerate() {
            let place = uvec2(i as u32 % 64, i as u32 / 64).as_vec2() + 0.5;
            let there = there(0.5 + 3.0 / 64.0 * place);
            let seen = Some(Seen::Object(ids[usize::from(there < 0.5)]));
            // On the way from one square to the next, half is a matter of rounding.
            if (there - 0.5).abs() > 1e-3 {
                assert_eq!(hits[i].seen, seen, "{search:?}, pixel {i}: {there}");
            }
            let right = vec3(there, 1.0 - there, 0.0);
            let error = (color - right).abs().max_element();
            // Where squares meet, the change is not even across a pixel.
            assert!(error < 0.05, "{search:?}, pixel {i}: {color}, not {right}");
        }
    }
}

/// Sheets that are not there hide nothing and take no light away, however many there are. If they
/// are there a little, that is so up to a number that keeps the card from looking on for too long.
#[test]
fn rays_go_through_all_holes_but_not_through_all_veils() {
    let shot = Shot {
        size: uvec2(16, 16),
        ..floor_shot()
    };
    let lamp = LightForm::Ball {
        center: 12.0 * DVec3::Y,
        radius: 4.0,
    };
    for search in searches() {
        for (opacity, sheets, are_gone) in [
            (0.0, 1000, true),
            (HARDLY, MOST_VEILS, true),
            (HARDLY, MOST_VEILS + 1, false),
        ] {
            let nothing = || std::iter::repeat_n(glowing(Vec3::X, opacity), sheets);
            let mut renderer = renderer(search);
            let mut scene = renderer.new_scene().unwrap();
            scene.set_sky(Sky::even(Vec3::Y)).unwrap();
            hang(&mut scene, nothing());
            let (colors, hits) = SHOT.draw(&mut renderer, &mut scene, 0, 1);
            let right = if are_gone { Vec3::Y } else { Vec3::X };
            let error = largest_error(&colors, right);
            assert_eq!(error, 0.0, "{search:?}, {sheets} sheets");
            assert!(hits.iter().all(|hit| hit.seen.is_none() == are_gone));

            let mut scene = scene_with(&renderer, &floor(), None, Vec3::ONE, DAffine3::IDENTITY);
            scene.add_light(unseen(lamp, Vec3::ONE)).unwrap();
            let (all, _) = shot.draw(&mut renderer, &mut scene, 0, 16);
            for (i, material) in nothing().enumerate() {
                let height = 7.0 + 0.001 * i as f64;
                let to_world = DAffine3::from_translation(height * DVec3::Y);
                add(&mut scene, &floor(), material, to_world);
            }
            let (colors, _) = shot.draw(&mut renderer, &mut scene, 0, 16);
            let taken = 2.0 * opacity * sheets as f32;
            for (ours, all) in colors.into_iter().zip(all) {
                let is_right = if are_gone {
                    ours.abs_diff_eq(all, 1e-6 + taken)
                } else {
                    // The last sheet glows, but only what is found by chance reaches it.
                    ours.y == 0.0
                };
                assert!(is_right, "{search:?}, {sheets} sheets: {ours} of {all}");
            }
        }
    }
}

/// The last thing that a ray can meet is solid for it, also when that glows. Points on it that are
/// chosen give as much light as those that a ray meets.
#[test]
fn what_glows_behind_too_many_veils_is_all_there() {
    let shot = Shot {
        size: uvec2(16, 16),
        ..floor_shot()
    };
    let height = |height: f64| DAffine3::from_translation(height * DVec3::Y);
    let lit = height(9.0) * DAffine3::from_scale(DVec3::splat(4.0));
    for (sheets, share) in [(MOST_VEILS - 1, 0.5), (MOST_VEILS, 1.0)] {
        let right = floor_below(&shot, &placed(&square(), lit, Vec3::splat(share)), false);
        for way in [Way::Chosen, Way::Met] {
            let mut renderer = renderer_that_finds(way, RaySearch::Software);
            let mut scene = scene_with(&renderer, &floor(), None, Vec3::ONE, DAffine3::IDENTITY);
            for i in 0..sheets {
                let to_world = height(7.0 + 0.01 * i as f64);
                add(&mut scene, &floor(), glowing(Vec3::X, HARDLY), to_world);
            }
            add(&mut scene, &square(), glowing(Vec3::ONE, 0.5), lit);
            let (colors, _) = shot.draw(&mut renderer, &mut scene, 0, 256);
            let off = right.compare(&colors);
            assert!(off.total.abs() < 0.04, "{sheets} sheets, {way:?}: {off:?}");
        }
    }
}

/// Looking for holes takes time, so it is only done where there could be some.
#[test]
fn only_scenes_with_holes_look_for_them() {
    let renderer = renderer(RaySearch::Software);
    let mut scene = renderer.new_scene().unwrap();
    let veil = scene.add_material(glowing(Vec3::X, 0.5)).unwrap();
    let [id] = hang(&mut scene, [glowing(Vec3::X, 1.0)])[..] else {
        panic!("there is one sheet");
    };
    assert!(!scene.demands().holes, "nothing has the veil");
    let object = *scene.object(id).unwrap();
    let veiled = Object {
        material: veil,
        ..object
    };
    scene.set_object(id, veiled).unwrap();
    assert!(scene.demands().holes);
    scene.set_material(veil, glowing(Vec3::X, 1.0)).unwrap();
    assert!(!scene.demands().holes, "it is solid now");
    // Nobody knows what comes out of a network.
    let mut material = glowing(Vec3::X, 1.0);
    let opacity = material.network.add(Step::value(1.0));
    material.network.set(Setting::GeometryOpacity, opacity);
    scene.set_material(veil, material).unwrap();
    assert!(scene.demands().holes);
}
