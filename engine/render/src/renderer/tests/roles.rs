//! Who sees an object, and what it is in front of.

use glam::DQuat;

use super::floor::floor;
use super::holes::{glowing, sheet};
use super::lights::{Way, renderer_that_finds, unseen};
use super::materials::{add, made_of};
use super::*;
use crate::{LightForm, ObjectId, OpenPbr, Rays, Role, SceneError, Texture};

mod glow;

/// Sees the middle of a [`sheet`] at zero, and nothing beyond its edges.
const SHOT: Shot = Shot {
    eye: dvec3(0.0, 0.0, 2.0),
    target: DVec3::ZERO,
    half_width: 0.4,
    size: uvec2(16, 16),
};

pub(super) fn seen_by(seen_by: Rays) -> Role {
    Role {
        seen_by,
        ..Default::default()
    }
}

pub(super) fn order(order: i32) -> Role {
    Role {
        order,
        ..Default::default()
    }
}

/// Makes a sheet so large that it covers all there is on one side.
fn endless() -> DAffine3 {
    DAffine3::from_scale(dvec3(1e4, 1e4, 1.0))
}

fn wall(scene: &mut Scene, color: Vec3, z: f64) -> ObjectId {
    let to_world = DAffine3::from_translation(z * DVec3::Z) * endless();
    add(scene, &sheet(), glowing(color, 1.0), to_world)
}

/// The camera looks at something, and from there one kind of ray goes on to a glowing wall. Those
/// that see it meet it like any other wall, and for the others it is not there.
#[test]
fn everyone_sees_only_what_is_there_for_them() {
    let shiny = OpenPbr {
        base_metalness: 1.0,
        base_color: Vec3::ONE,
        specular_roughness: 0.0,
        ..Default::default()
    };
    let rough = OpenPbr {
        specular_roughness: 1.0,
        ..shiny
    };
    let pane = OpenPbr {
        transmission_weight: 1.0,
        specular_roughness: 0.0,
        geometry_thin_walled: true,
        ..Default::default()
    };
    let leaf = OpenPbr {
        subsurface_weight: 1.0,
        subsurface_color: Vec3::ONE,
        // Only light from the other side.
        subsurface_scatter_anisotropy: 1.0,
        specular_weight: 0.0,
        geometry_thin_walled: true,
        ..Default::default()
    };
    let felt = OpenPbr {
        base_weight: 0.0,
        specular_weight: 0.0,
        fuzz_weight: 1.0,
        ..Default::default()
    };
    let glass = OpenPbr {
        geometry_thin_walled: false,
        ..pane
    };
    let veil = glowing(Vec3::Y, 0.5);
    let matte = Material::matte(Vec3::ONE);
    let (front, back) = (3.0, -3.0);
    let from_matte = Rays::MATTE | Rays::SHADOW;
    let stages = [
        ("a hole", sheet(), veil.clone(), back, Rays::CAMERA),
        ("something matte", sheet(), matte, front, from_matte),
        ("felt", sheet(), made_of(felt), front, from_matte),
        ("a leaf", sheet(), made_of(leaf), back, from_matte),
        ("a mirror", sheet(), made_of(shiny), front, Rays::MIRROR),
        ("rough metal", sheet(), made_of(rough), front, Rays::MIRROR),
        ("a pane", sheet(), made_of(pane), back, Rays::GLASS),
        (
            "a block of glass",
            cube(),
            made_of(glass),
            back,
            Rays::GLASS,
        ),
    ];
    for search in searches() {
        let mut renderer = renderer_that_finds(Way::Met, search);
        for (name, mesh, material, z, rays) in &stages {
            let sky = Sky::even(vec3(0.0, 0.0, 0.25));
            // How the wall is seen, or no wall at all.
            let mut draw = |role: Option<Role>| {
                let mut scene = renderer.new_scene().unwrap();
                scene.set_sky(sky).unwrap();
                let wide = DAffine3::from_scale(dvec3(4.0, 4.0, 1.0));
                add(&mut scene, mesh, material.clone(), wide);
                // Rays go through it, and stay what they are.
                let on_the_way = DAffine3::from_translation(0.9 * z * DVec3::Z);
                add(&mut scene, &sheet(), veil.clone(), on_the_way * endless());
                if let Some(role) = role {
                    let wall = wall(&mut scene, Vec3::X, *z);
                    scene.set_role(wall, role).unwrap();
                    assert_eq!(scene.role(wall), Some(&role));
                }
                SHOT.draw(&mut renderer, &mut scene, 2, 16).0
            };
            let red = |colors: &[Vec3]| colors.iter().map(|color| color.x).sum::<f32>();
            let ordinary = draw(Some(Role::default()));
            let nothing = draw(None);
            assert!(red(&ordinary) > 1.0, "{search:?}: {name} does not show it");
            assert_eq!(red(&nothing), 0.0);
            let theirs = draw(Some(seen_by(*rays)));
            assert!(theirs == ordinary, "{search:?}: {name} should show it");
            let others = draw(Some(seen_by(!*rays)));
            assert!(others == nothing, "{search:?}: {name} should not show it");
        }
    }
}

/// What the camera does not see is not in the masks either.
#[test]
fn an_unseen_object_leaves_no_mark() {
    for search in searches() {
        let mut renderer = renderer(search);
        let mut scene = renderer.new_scene().unwrap();
        let behind = wall(&mut scene, Vec3::X, -1.0);
        let front = wall(&mut scene, Vec3::Y, 0.0);
        let role = seen_by(!Rays::CAMERA);
        scene.set_role(front, role).unwrap();
        let (colors, hits) = SHOT.draw(&mut renderer, &mut scene, 0, 1);
        assert_eq!(largest_error(&colors, Vec3::X), 0.0);
        for hit in hits {
            assert_eq!(hit.seen, Some(Seen::Object(behind)));
            assert!((hit.depth - 3.0).abs() < 1e-5, "{hit:?}");
        }
        // It keeps its role when it gets another place.
        let nearer = DAffine3::from_translation(0.5 * DVec3::Z);
        let to_world = nearer * scene.object(front).unwrap().to_world;
        let object = *scene.object(front).unwrap();
        scene
            .set_object(front, Object { to_world, ..object })
            .unwrap();
        assert_eq!(scene.role(front), Some(&role));
        let (colors, _) = SHOT.draw(&mut renderer, &mut scene, 0, 1);
        assert_eq!(largest_error(&colors, Vec3::X), 0.0);
    }
}

/// Plastic is matte below and mirrors above. Each part sees what is there for it, and together
/// they see all of it.
#[test]
fn a_glossy_surface_sees_with_both_its_parts() {
    let plastic = made_of(OpenPbr {
        base_color: Vec3::ONE,
        specular_roughness: 0.3,
        ..Default::default()
    });
    for search in searches() {
        let mut renderer = renderer(search);
        let mut light = |rays: Rays| {
            let mut scene = renderer.new_scene().unwrap();
            add(&mut scene, &sheet(), plastic.clone(), DAffine3::IDENTITY);
            let wall = wall(&mut scene, Vec3::ONE, 3.0);
            scene.set_role(wall, seen_by(rays)).unwrap();
            let (colors, _) = SHOT.draw(&mut renderer, &mut scene, 0, 256);
            colors.iter().map(|color| color.x).sum::<f32>() / colors.len() as f32
        };
        let [matte, mirrored, both] = [
            Rays::MATTE | Rays::SHADOW,
            Rays::MIRROR,
            Rays::MATTE | Rays::SHADOW | Rays::MIRROR,
        ]
        .map(&mut light);
        assert!(mirrored > 0.03 && matte > 0.8, "{matte}, {mirrored}");
        assert!(
            (matte + mirrored - both).abs() < 1e-4,
            "{matte} + {mirrored}, not {both}"
        );
        assert_eq!(light(Rays::CAMERA | Rays::GLASS), 0.0);
    }
}

/// A matte sheet in a red ball that glows, with light from outside. Its glow comes to the sheet if
/// matte things see it, and the light from outside comes in if the ball throws no shadow. That does
/// not depend on how light is found.
#[test]
fn shadows_and_what_matte_things_see_go_together() {
    let white = [255; 4 * 2];
    let picture = Texture {
        size: uvec2(2, 1),
        format: wgpu::TextureFormat::Rgba8Unorm,
        bytes: &white,
    };
    for search in searches() {
        for way in [Way::Both, Way::Chosen, Way::Met] {
            let mut renderer = renderer_that_finds(way, search);
            for source in ["an even sky", "a sun", "a sky with a picture"] {
                let mut draw = |balls: &[(f64, &Material, Rays)]| {
                    let mut scene = renderer.new_scene().unwrap();
                    let white = Material::matte(Vec3::ONE);
                    add(&mut scene, &sheet(), white, DAffine3::IDENTITY);
                    let form = match source {
                        "a sun" => Some(LightForm::Sun {
                            direction: vec3(0.3, -0.5, -1.0),
                            angle: 1.0,
                        }),
                        "a sky with a picture" => Some(LightForm::Dome {
                            picture: scene.add_texture(&picture).unwrap(),
                            to_world: glam::Mat3::IDENTITY,
                        }),
                        _ => None,
                    };
                    let blue = vec3(0.0, 0.0, 0.5);
                    match form {
                        Some(form) => {
                            scene.add_light(unseen(form, blue)).unwrap();
                        }
                        None => scene.set_sky(Sky::even(blue)).unwrap(),
                    }
                    for (size, material, rays) in balls {
                        let around = DAffine3::from_scale(DVec3::splat(*size));
                        let ball = add(&mut scene, &ball(16), (*material).clone(), around);
                        scene.set_role(ball, seen_by(*rays)).unwrap();
                    }
                    SHOT.draw(&mut renderer, &mut scene, 1, 16).0
                };
                let nothing = draw(&[]);
                assert!(nothing.iter().any(|color| color.z > 0.01), "{source}");
                let red = glowing(0.25 * Vec3::X, 1.0);
                for (glows, shades) in [(true, true), (true, false), (false, true), (false, false)]
                {
                    // Glass does not see it. So nobody chooses points on it, and there is no noise.
                    let mut rays = Rays::CAMERA | Rays::MIRROR;
                    rays.set(Rays::MATTE, glows);
                    rays.set(Rays::SHADOW, shades);
                    let ours = draw(&[(5.0, &red, rays)]);
                    for (ours, nothing) in ours.into_iter().zip(&nothing) {
                        let outside = if shades { Vec3::ZERO } else { *nothing };
                        let right = outside + if glows { 0.25 * Vec3::X } else { Vec3::ZERO };
                        assert!(
                            ours.abs_diff_eq(right, 1e-5),
                            "{search:?}, {way:?}, {source}, {rays:?}: {ours}, not {right}"
                        );
                    }
                }

                // Of two veils, only the outer one throws a shadow. So half of the light comes in,
                // also where the inner one was in the way of a ray.
                let [red, green] = [Vec3::X, Vec3::Y].map(|color| glowing(0.25 * color, 0.5));
                let inner = Rays::CAMERA | Rays::MIRROR | Rays::MATTE;
                let ours = draw(&[(5.0, &red, inner), (6.0, &green, inner | Rays::SHADOW)]);
                let [ours, nothing] = [ours, nothing].map(|colors| {
                    let count = colors.len() as f32;
                    colors.into_iter().sum::<Vec3>() / count
                });
                let right = vec3(0.125, 0.0625, 0.5 * nothing.z);
                assert!(
                    ours.abs_diff_eq(right, 0.02),
                    "{search:?}, {way:?}, {source} through veils: {ours}, not {right}"
                );
            }
        }
    }
}

/// Somewhere in the world, and leaning.
fn elsewhere() -> DAffine3 {
    let turned = DQuat::from_euler(glam::EulerRot::XYZ, 0.7, -0.4, 1.9);
    DAffine3::from_rotation_translation(turned, dvec3(11.0, -7.0, 23.0))
}

/// Looks at the middle of a sheet that was put there, from its front or from behind.
fn shot_at(place: DAffine3, side: f64) -> Shot {
    Shot {
        eye: place.transform_point3(2.0 * side * DVec3::Z),
        target: place.translation,
        half_width: 0.2,
        ..SHOT
    }
}

/// Another place in the same plane, from where a sheet that is `size` times as large still covers
/// what the camera sees.
fn in_plane(i: usize, size: f64) -> DAffine3 {
    let turn = 1.3 * i as f64 + 0.2;
    let shift = 0.3 * dvec3(turn.sin(), turn.cos(), 0.0);
    DAffine3::from_scale_rotation_translation(
        dvec3(size, size, 1.0),
        DQuat::from_rotation_z(turn),
        shift,
    )
}

/// Veils in the same place are laid over each other like layers of a drawing, the greatest order
/// on top. From behind it is the same. And a new order shows at once.
#[test]
fn veils_in_the_same_place() {
    let veils = [
        (Vec3::X, 0.25),
        (Vec3::Y, 0.45),
        (Vec3::Z, 0.8),
        (Vec3::ONE, 0.4),
    ];
    let backdrop = vec3(0.3, 0.6, 0.9);
    let composed = |from_the_top: [usize; 4]| {
        let (mut sum, mut left) = (Vec3::ZERO, 1.0);
        for (color, there) in from_the_top.map(|i| veils[i]) {
            sum += left * there * color;
            left *= 1.0 - there;
        }
        sum + left * backdrop
    };
    let mut renderer = renderer(RaySearch::Software);
    let mut scene = renderer.new_scene().unwrap();
    scene.set_sky(Sky::even(backdrop)).unwrap();
    let ids: Vec<ObjectId> = veils
        .iter()
        .enumerate()
        .map(|(i, &(color, there))| {
            let to_world = elsewhere() * in_plane(i, 1.0 + 3.0 * i as f64);
            add(&mut scene, &sheet(), glowing(color, there), to_world)
        })
        .collect();
    for (from_the_top, orders) in [
        ([2, 0, 3, 1], [i32::MAX, 1, 0, -7]),
        ([1, 3, 0, 2], [5, 4, i32::MIN + 1, i32::MIN]),
        ([0, 1, 2, 3], [-1, -2, -3, -4]),
    ] {
        for (i, order_of) in from_the_top.into_iter().zip(orders) {
            scene.set_role(ids[i], order(order_of)).unwrap();
        }
        let right = composed(from_the_top);
        for side in [1.0, -1.0] {
            let shot = shot_at(elsewhere(), side);
            let (colors, hits) = shot.draw(&mut renderer, &mut scene, 0, 1024);
            let error = largest_error(&colors, right);
            assert!(error < 0.005, "{from_the_top:?}, {side}: off by {error}");
            // The first of them that hides more than half, together with those above it.
            let mut left = 1.0;
            let covers = |i: &usize| {
                left *= 1.0 - veils[*i].1;
                left < 0.5
            };
            let first = from_the_top.into_iter().find(covers);
            let seen = first.map(|i| Seen::Object(ids[i]));
            assert!(hits.iter().all(|hit| hit.seen == seen), "{from_the_top:?}");
        }
    }
}

/// Without an order, nobody knows which veil is in front, but each one takes its share. They do not
/// lean, so the boxes around them are as flat as they are. And the camera looks at them from the
/// side, so rounding moves them along the rays.
#[test]
fn veils_without_an_order() {
    let place = DAffine3::from_translation(dvec3(11.0, -7.0, 23.0));
    let mut renderer = renderer(RaySearch::Software);
    let mut scene = renderer.new_scene().unwrap();
    scene.set_sky(Sky::even(Vec3::Y)).unwrap();
    let ids: Vec<ObjectId> = (0..6)
        .map(|i| {
            let to_world = place * in_plane(i, 5.0 + i as f64);
            add(&mut scene, &sheet(), glowing(Vec3::X, 1.0), to_world)
        })
        .collect();
    let shot = Shot {
        eye: place.transform_point3(dvec3(2.5, 0.0, 0.3)),
        half_width: 0.05,
        ..shot_at(place, 1.0)
    };
    for there in [1.0, 0.3] {
        let material = scene.add_material(glowing(Vec3::X, there)).unwrap();
        for &id in &ids {
            let object = *scene.object(id).unwrap();
            scene.set_object(id, Object { material, ..object }).unwrap();
        }
        let (colors, _) = shot.draw(&mut renderer, &mut scene, 0, 1024);
        let left = (1.0 - there).powi(ids.len() as i32);
        let error = largest_error(&colors, vec3(1.0 - left, left, 0.0));
        assert!(error < 0.005, "{there}: off by {error}");
    }
}

/// A poster on a wall, without a gap. Both get the light that they would get alone, wherever they
/// are and however that is rounded. Near zero, light starts a few micrometers above the poster,
/// because all of its numbers are small. But the wall is a kilometer wide, and rounding moves its
/// corners farther than that.
#[test]
fn things_in_the_same_place_do_not_shade_each_other() {
    let black = |opacity| glowing(Vec3::ZERO, opacity);
    let white = || Material::matte(Vec3::ONE);
    let sun = unseen(
        LightForm::Sun {
            direction: elsewhere()
                .transform_vector3(dvec3(0.4, 0.2, -1.0))
                .as_vec3(),
            angle: 0.3,
        },
        Vec3::ONE,
    );
    let mut renderer = renderer(RaySearch::Software);
    type Place = (DAffine3, f64, f64);
    let mut draw = |poster: Option<Material>, wall: Option<Material>, place: Place| {
        let (middle, size, side) = place;
        let mut scene = renderer.new_scene().unwrap();
        scene.set_sky(Sky::even(Vec3::splat(0.5))).unwrap();
        scene.add_light(sun).unwrap();
        if let Some(material) = wall {
            // Its corners themselves lean. A plane that is upright in its own space would be exact.
            let turned = DQuat::from_mat3(&middle.matrix3)
                * DQuat::from_rotation_x(std::f64::consts::FRAC_PI_2);
            let (corners, triangles) = floor();
            let corners = corners.into_iter().map(|corner| {
                let from_middle = turned * (size * corner.as_dvec3());
                from_middle.as_vec3()
            });
            let shape = (corners.collect(), triangles);
            let place = DAffine3::from_translation(middle.translation);
            let wall = add(&mut scene, &shape, material, place);
            scene.set_role(wall, order(-1)).unwrap();
        }
        if let Some(material) = poster {
            add(&mut scene, &sheet(), material, middle * in_plane(3, 1.0));
        }
        let shot = shot_at(middle, side);
        shot.draw(&mut renderer, &mut scene, 3, 64).0
    };
    let near_zero = DAffine3::from_mat3(elsewhere().matrix3);
    let places = [(elsewhere(), 1.0), (near_zero, 10.0)];
    let places = places.map(|(middle, size)| [(middle, size, 1.0), (middle, size, -1.0)]);
    for place in places.into_iter().flatten() {
        let name = format!("around {}, from {}", place.0.translation, place.2);
        let alone = draw(Some(white()), None, place);
        assert!(alone.iter().all(|color| color.min_element() > 0.49));
        let mean = |colors: &[Vec3]| colors.iter().sum::<Vec3>().x / colors.len() as f32;
        // Any light that a black wall takes away would show. Of rays that are almost parallel to it,
        // one in ten thousand may get lost.
        let on_black = draw(Some(white()), Some(black(1.0)), place);
        let share = mean(&on_black) / mean(&alone);
        assert!((share - 1.0).abs() < 1e-4, "{name}: only {share} is left");

        let alone = draw(None, Some(white()), place);
        let below = draw(Some(black(0.5)), Some(white()), place);
        let share = mean(&below) / mean(&alone);
        assert!(
            (share - 0.5).abs() < 0.005,
            "{name}: {share} is left, not half"
        );
    }
}

/// Glass that stands on something, without a gap, shows what is below it if that comes first.
#[test]
fn glass_shows_what_it_stands_on() {
    let clear = made_of(OpenPbr {
        transmission_weight: 1.0,
        // Its surface neither mirrors nor bends light.
        specular_weight: 0.0,
        specular_roughness: 0.0,
        ..Default::default()
    });
    let mut renderer = renderer(RaySearch::Software);
    let mut scene = renderer.new_scene().unwrap();
    scene.set_sky(Sky::even(Vec3::X)).unwrap();
    // Its lower side is where the sheet is.
    let above = DAffine3::from_translation(0.5 * DVec3::Z);
    add(&mut scene, &cube(), clear, elsewhere() * above);
    let below = add(&mut scene, &sheet(), glowing(Vec3::Y, 1.0), elsewhere());
    scene.set_role(below, order(1)).unwrap();
    let shot = Shot {
        half_width: 0.1,
        ..shot_at(elsewhere(), 1.0)
    };
    let (colors, _) = shot.draw(&mut renderer, &mut scene, 4, 16);
    let error = largest_error(&colors, Vec3::Y);
    assert!(error < 1e-5, "off by {error}");
}

/// Looking for roles and orders takes time, so it is only done where there are some.
#[test]
fn only_scenes_with_roles_look_for_them() {
    let renderer = renderer(RaySearch::Software);
    let mut scene = renderer.new_scene().unwrap();
    // An order only matters if something else has another one.
    wall(&mut scene, Vec3::Y, 0.0);
    let mut asks_for = |role| {
        let demands = |scene: &mut Scene| {
            let demands = scene.demands();
            (demands.roles, demands.orders)
        };
        let id = wall(&mut scene, Vec3::X, 0.0);
        let without = demands(&mut scene);
        scene.set_role(id, role).unwrap();
        let with = demands(&mut scene);
        scene.set_role(id, Role::default()).unwrap();
        assert_eq!(demands(&mut scene), without);
        scene.set_role(id, role).unwrap();
        scene.remove_object(id).unwrap();
        assert_eq!(demands(&mut scene), without);
        (without, with)
    };
    let none = (false, false);
    assert_eq!(asks_for(Role::default()), (none, none));
    assert_eq!(asks_for(order(1)), (none, (false, true)));
    assert_eq!(asks_for(seen_by(!Rays::CAMERA)), (none, (true, false)));
}

/// Pictures start over when somebody changes a role, and only then.
#[test]
fn a_new_role_is_a_change() {
    let mut renderer = renderer(RaySearch::Software);
    let mut scene = renderer.new_scene().unwrap();
    let below = wall(&mut scene, Vec3::X, 0.0);
    let above = wall(&mut scene, Vec3::Y, 0.0);
    scene.set_role(above, order(1)).unwrap();
    let mut picture = renderer.new_picture(SHOT.size, SHOT.camera()).unwrap();
    let mut color = |scene: &mut Scene| {
        renderer.finish(scene, &mut picture, 2).unwrap();
        picture.read_color().unwrap()[0]
    };
    assert_eq!(color(&mut scene), Vec3::Y);
    let version = scene.version();
    scene.set_role(above, order(1)).unwrap();
    assert_eq!(scene.version(), version);
    scene.set_role(below, order(2)).unwrap();
    assert_ne!(scene.version(), version);
    assert_eq!(color(&mut scene), Vec3::X);
    scene.set_role(below, seen_by(!Rays::CAMERA)).unwrap();
    assert_eq!(color(&mut scene), Vec3::Y);

    scene.remove_object(below).unwrap();
    assert_eq!(scene.role(below), None);
    let gone = scene.set_role(below, Role::default());
    assert_eq!(gone, Err(SceneError::Unknown("object")));
}

/// So close to each other that some orders contradict distances which are certain, seen from both
/// sides. Every sheet hides its share of what is behind it, and what is not there hides nothing.
#[test]
fn sheets_close_behind_each_other_all_count() {
    let mut renderer = renderer(RaySearch::Software);
    // Somewhere in a room, not at zero.
    let place = dvec3(1.5, 1.6, -2.0);
    for (count, opacity) in [(3, 0.3), (6, 0.3), (6, 0.0)] {
        for (micrometers, away) in [(3.0, 2.0), (10.0, 2.0), (30.0, 8.0)] {
            let mut scene = renderer.new_scene().unwrap();
            let sky = Sky {
                light: Vec3::ZERO,
                backdrop: None,
            };
            scene.set_sky(sky).unwrap();
            for i in 0..count {
                let up = dvec3(0.0, 0.0, 1e-6 * micrometers * f64::from(i));
                let to_world = DAffine3::from_scale_rotation_translation(
                    dvec3(3.0, 3.0, 1.0),
                    DQuat::IDENTITY,
                    place + up,
                );
                let sheet = add(&mut scene, &sheet(), glowing(Vec3::ONE, opacity), to_world);
                scene.set_role(sheet, order(i)).unwrap();
            }
            for side in [1.0, -1.0] {
                let shot = Shot {
                    eye: place + side * away * DVec3::Z,
                    target: place,
                    half_width: 0.01,
                    size: uvec2(32, 32),
                };
                let mut picture = renderer.new_picture(shot.size, shot.camera()).unwrap();
                renderer.finish(&mut scene, &mut picture, 16).unwrap();
                assert_eq!(picture.broken_samples(), 0);
                let alpha = picture.read_alpha().unwrap();
                let mean = alpha.iter().sum::<f32>() / alpha.len() as f32;
                let right = 1.0 - (1.0 - opacity).powi(count);
                assert!(
                    (mean - right).abs() < 0.02,
                    "{count} sheets, {micrometers} micrometers apart, {side}: {mean}, not {right}"
                );
            }
        }
    }
}
