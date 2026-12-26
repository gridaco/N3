//! What becomes of a picture when something changes after it was drawn.

use std::collections::HashSet;

use glam::DQuat;

use super::floor::{floor, floor_shot};
use super::lights::seen;
use super::materials::{add, made_of};
use super::roles::seen_by;
use super::*;
use crate::{LightForm, ObjectId, OpenPbr, Rays, Role};

/// A picture of a scene, and an object in it that can be changed.
struct Stage {
    scene: Scene,
    picture: Picture,
    object: ObjectId,
}

impl Stage {
    fn object(&self) -> Object {
        *self.scene.object(self.object).unwrap()
    }

    /// The colors and how far away everything is. What it is called differs between scenes.
    fn draw(&mut self, renderer: &mut Renderer) -> (Vec<Vec3>, Vec<f32>) {
        let Self { scene, picture, .. } = self;
        renderer.finish(scene, picture, 4).unwrap();
        let hits = picture.read_first_hits().unwrap();
        let depths = hits.iter().map(|hit| hit.depth).collect();
        (picture.read_color().unwrap(), depths)
    }

    fn make_round(&mut self) {
        let (points, triangles) = ball(16);
        let round = Shape {
            points: &points,
            triangles: &triangles,
            normals: None,
            named: &[],
        };
        self.scene.set_shape(self.object().shape, &round).unwrap();
    }

    fn paint(&mut self, material: Material) {
        let id = self.object().material;
        self.scene.set_material(id, material).unwrap();
    }
}

/// What is new after it, and how that comes about.
type Change = (&'static str, fn(&mut Stage));

/// After every change, a picture is exactly like one that is drawn for the first time.
fn check(open: fn(&Renderer) -> Stage, changes: &[Change]) {
    let mut renderer = renderer(RaySearch::Software);
    let mut stage = open(&renderer);
    let mut editions = HashSet::from([stage.picture.edition()]);
    let mut before = stage.draw(&mut renderer);
    for (last, (what, change)) in changes.iter().enumerate() {
        change(&mut stage);
        let changed = stage.draw(&mut renderer);
        assert!(changed != before, "the new {what} does not show");
        assert!(editions.insert(stage.picture.edition()), "{what}");

        let mut other = open(&renderer);
        for (_, change) in &changes[..=last] {
            change(&mut other);
        }
        let fresh = other.draw(&mut renderer);
        assert!(changed == fresh, "the new {what} shows more than itself");
        let Stage { scene, picture, .. } = &mut other;
        let edition = picture.edition();
        assert!(editions.insert(edition), "{what}");
        // It only gets better.
        renderer.finish(scene, picture, 5).unwrap();
        assert_eq!(picture.edition(), edition);
        before = changed;
    }
}

/// In a yard four kilometers wide, `x` meters off its middle.
fn camera(x: f64) -> Camera {
    let place = DAffine3::from_translation(dvec3(x, 0.0, 0.0));
    Camera::centered(place, Projection::Perspective, 1.0, 1.0)
}

/// The yard has walls, a lamp and no roof. Nothing is drawn yet.
fn yard(renderer: &Renderer) -> Stage {
    let mut yard = cube();
    let lid = yard.1.len() - 2;
    yard.1.truncate(lid);
    let to_world = DAffine3::from_scale(DVec3::splat(4000.0));
    let mut scene = renderer.new_scene().unwrap();
    let gray = Material::matte(Vec3::splat(0.5));
    let object = add(&mut scene, &yard, gray, to_world);
    let lamp = seen(
        LightForm::Rectangle {
            center: dvec3(0.0, 1000.0, -500.0),
            right: 1000.0 * Vec3::Z,
            up: 1000.0 * Vec3::X,
        },
        Vec3::ONE,
    );
    scene.add_light(lamp).unwrap();
    let picture = renderer.new_picture(uvec2(16, 16), camera(-1000.0));
    Stage {
        scene,
        picture: picture.unwrap(),
        object,
    }
}

/// The camera goes so far that the card has to count from another place.
#[test]
fn what_was_drawn_before_a_change_leaves_no_trace() {
    let changes: [Change; 5] = [
        ("camera", |stage| stage.picture.set_camera(camera(1000.0))),
        ("bounces", |stage| stage.picture.set_bounces(0)),
        ("seed", |stage| stage.picture.set_seed(1)),
        ("sky", |stage| {
            stage.scene.set_sky(Sky::even(Vec3::ONE)).unwrap();
        }),
        ("shape", Stage::make_round),
    ];
    check(yard, &changes);
}

fn beside(x: f64) -> DAffine3 {
    DAffine3::from_translation(dvec3(x, 0.8, 0.0))
}

/// A box above a floor. Nothing gives any light yet.
fn box_in_the_dark(renderer: &Renderer) -> Stage {
    let shot = Shot {
        size: uvec2(48, 32),
        ..floor_shot()
    };
    let mut scene = scene_with(renderer, &floor(), None, Vec3::ONE, DAffine3::IDENTITY);
    let gray = Material::matte(Vec3::splat(0.5));
    let object = add(&mut scene, &cube(), gray, beside(0.5));
    let picture = renderer.new_picture(shot.size, shot.camera());
    Stage {
        scene,
        picture: picture.unwrap(),
        object,
    }
}

fn glowing(color: Vec3, opacity: f32) -> Material {
    made_of(OpenPbr {
        emission_luminance: 1.0,
        emission_color: color,
        geometry_opacity: opacity,
        ..Default::default()
    })
}

/// The card has a tree over all things that give light, and one over the triangles of each shape
/// that glows. Both have to follow. The lamp is there first, so that every change of what glows
/// also changes how often it is chosen.
#[test]
fn what_glowed_before_a_change_leaves_no_trace() {
    let changes: [Change; 12] = [
        ("lamp", |stage| {
            let lamp = LightForm::Ball {
                center: dvec3(0.0, 2.0, 0.0),
                radius: 0.1,
            };
            stage.scene.add_light(seen(lamp, Vec3::ONE)).unwrap();
        }),
        ("light", |stage| stage.paint(glowing(Vec3::ONE, 1.0))),
        ("color", |stage| stage.paint(glowing(Vec3::X, 1.0))),
        ("place", |stage| {
            let there = Object {
                to_world: beside(-0.5),
                ..stage.object()
            };
            stage.scene.set_object(stage.object, there).unwrap();
        }),
        ("shape", Stage::make_round),
        ("copy", |stage| {
            let copy = Object {
                to_world: beside(2.0),
                ..stage.object()
            };
            stage.scene.add_object(copy).unwrap();
        }),
        ("veil", |stage| stage.paint(glowing(Vec3::X, 0.5))),
        ("darkness", |stage| stage.paint(glowing(Vec3::ZERO, 1.0))),
        ("light", |stage| stage.paint(glowing(Vec3::Y, 1.0))),
        ("drawing", |stage| {
            let role = seen_by(!Rays::MATTE);
            stage.scene.set_role(stage.object, role).unwrap();
        }),
        ("light card", |stage| {
            let role = seen_by(!Rays::CAMERA);
            stage.scene.set_role(stage.object, role).unwrap();
        }),
        // Only the copy stays.
        ("gap", |stage| {
            stage.scene.remove_object(stage.object).unwrap()
        }),
    ];
    check(box_in_the_dark, &changes);
}

/// The search knows of everything whether light goes through it, and so what it has to look for
/// where things touch.
#[test]
fn what_lets_light_through_after_a_change_does_so_where_it_touches() {
    fn glass(is_thin: bool) -> Material {
        made_of(OpenPbr {
            transmission_weight: 1.0,
            geometry_thin_walled: is_thin,
            ..Default::default()
        })
    }
    let changes: [Change; 6] = [
        ("sky", |stage| {
            stage.scene.set_sky(Sky::even(Vec3::ONE)).unwrap();
        }),
        ("place", |stage| {
            let on_the_floor = Object {
                to_world: DAffine3::from_translation(dvec3(0.5, 0.5, 0.0)),
                ..stage.object()
            };
            stage.scene.set_object(stage.object, on_the_floor).unwrap();
        }),
        ("glass", |stage| stage.paint(glass(false))),
        ("panes", |stage| stage.paint(glass(true))),
        ("wood", |stage| {
            stage.paint(Material::matte(vec3(0.5, 0.3, 0.1)))
        }),
        ("material", |stage| {
            let of_glass = Object {
                material: stage.scene.add_material(glass(false)).unwrap(),
                ..stage.object()
            };
            stage.scene.set_object(stage.object, of_glass).unwrap();
        }),
    ];
    check(box_in_the_dark, &changes);
}

/// A cube among more than a thousand others, so the search follows it instead of beginning anew.
fn crowd(renderer: &Renderer) -> Stage {
    let mut scene = renderer.new_scene().unwrap();
    let gray = Material::matte(Vec3::splat(0.5));
    let object = add(&mut scene, &cube(), gray, crowded(0));
    let others = *scene.object(object).unwrap();
    for place in 1..1300 {
        let to_world = crowded(place);
        scene.add_object(Object { to_world, ..others }).unwrap();
    }
    let red = Material::matte(vec3(0.8, 0.1, 0.1));
    let object = add(&mut scene, &cube(), red, others.to_world);
    scene.set_sky(Sky::even(Vec3::ONE)).unwrap();
    let picture = renderer.new_picture(uvec2(24, 24), camera(0.0));
    Stage {
        scene,
        picture: picture.unwrap(),
        object,
    }
}

/// Rows of small cubes that get longer toward the back, so that all of them can be seen.
fn crowded(place: u32) -> DAffine3 {
    let [x, y, z] = [place % 13, place / 13 % 10, place / 130].map(f64::from);
    let away = 6.0 + 1.5 * z;
    let middle = dvec3((x - 6.0) * 0.13 * away, (y - 4.5) * 0.16 * away, -away);
    DAffine3::from_scale_rotation_translation(
        DVec3::splat(0.4),
        DQuat::from_rotation_y(f64::from(place)),
        middle + dvec3(0.03 * z, 0.05 * z, 0.0),
    )
}

/// Large scenes are not placed anew when something changes.
#[test]
fn what_was_changed_in_a_crowd_leaves_no_trace() {
    fn to(stage: &mut Stage, x: f64, y: f64, z: f64) {
        let to_world = DAffine3::from_scale(DVec3::splat(2.0));
        let to_world = DAffine3::from_translation(dvec3(x, y, z)) * to_world;
        let object = Object {
            to_world,
            ..stage.object()
        };
        stage.scene.set_object(stage.object, object).unwrap();
    }
    fn is_seen(stage: &mut Stage, seen_by: Rays, order: i32) {
        let role = Role {
            seen_by,
            order,
            ..Default::default()
        };
        stage.scene.set_role(stage.object, role).unwrap();
    }
    let changes: [Change; 13] = [
        ("one in the place of another", |stage| {
            let to_world = crowded(64);
            let object = Object {
                to_world,
                ..stage.object()
            };
            stage.scene.set_object(stage.object, object).unwrap();
            is_seen(stage, Rays::all(), 7);
        }),
        // Everything else is in front of it, and has to know.
        ("order", |stage| is_seen(stage, Rays::all(), -7)),
        ("closer", |stage| to(stage, 0.0, 0.0, -4.0)),
        ("a little further", |stage| to(stage, 0.1, 0.0, -4.0)),
        ("among them", |stage| to(stage, 1.0, 1.0, -9.0)),
        ("shape", Stage::make_round),
        ("role", |stage| {
            is_seen(stage, Rays::all() - Rays::CAMERA, -7)
        }),
        ("role of everybody else", |stage| {
            is_seen(stage, Rays::all(), 0)
        }),
        ("one more", |stage| {
            let object = stage.object();
            to(stage, -1.0, -1.0, -4.5);
            stage.scene.add_object(object).unwrap();
        }),
        ("one less", |stage| {
            let object = stage.object();
            stage.scene.remove_object(stage.object).unwrap();
            // The new one gets the place of the old one, and one more comes behind all others.
            stage.object = stage.scene.add_object(object).unwrap();
            let to_world = DAffine3::from_translation(dvec3(0.5, -0.5, -4.0));
            let object = Object { to_world, ..object };
            stage.scene.add_object(object).unwrap();
        }),
        // The card counts from another place there, so everything is placed anew. And once more.
        ("place, far away", |stage| {
            stage.picture.set_camera(camera(1000.0))
        }),
        ("place, here again", |stage| {
            stage.picture.set_camera(camera(0.0));
        }),
        ("way to the side", |stage| to(stage, 0.4, 0.3, -5.0)),
    ];
    check(crowd, &changes);
}

/// The camera can be inside of something, and has to find out in what.
#[test]
fn what_comes_around_the_camera_leaves_no_trace() {
    fn drink() -> Material {
        made_of(OpenPbr {
            transmission_weight: 1.0,
            transmission_depth: 2.0,
            transmission_color: vec3(0.3, 0.6, 0.9),
            ..Default::default()
        })
    }
    fn around(size: f64, x: f64) -> DAffine3 {
        DAffine3::from_translation(dvec3(x, 0.0, 0.0)) * DAffine3::from_scale(DVec3::splat(size))
    }
    fn change(stage: &mut Stage, change: impl FnOnce(&mut Object)) {
        let mut object = stage.object();
        change(&mut object);
        stage.scene.set_object(stage.object, object).unwrap();
    }
    let changes: [Change; 7] = [
        ("place", |stage| {
            change(stage, |object| object.to_world = around(4.0, 0.0));
        }),
        ("drink", |stage| stage.paint(drink())),
        ("wood", |stage| {
            stage.paint(Material::matte(vec3(0.5, 0.3, 0.1)));
        }),
        ("material", |stage| {
            let material = stage.scene.add_material(drink()).unwrap();
            change(stage, |object| object.material = material);
        }),
        ("way out", |stage| {
            change(stage, |object| object.to_world = around(4.0, 50.0));
        }),
        ("way back", |stage| {
            change(stage, |object| object.to_world = around(4.0, 0.0));
        }),
        ("size", |stage| {
            let to_world = around(3.0, 0.0);
            let smaller = Object {
                to_world,
                ..stage.object()
            };
            stage.scene.remove_object(stage.object).unwrap();
            stage.object = stage.scene.add_object(smaller).unwrap();
        }),
    ];
    check(crowd, &changes);
}
