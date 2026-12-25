//! What becomes of a picture when something changes after it was drawn.

use std::collections::HashSet;

use super::lights::seen;
use super::materials::add;
use super::*;
use crate::{LightForm, ShapeId};

/// In a yard four kilometers wide, `x` meters off its middle.
fn camera(x: f64) -> Camera {
    let place = DAffine3::from_translation(dvec3(x, 0.0, 0.0));
    Camera::centered(place, Projection::Perspective, 1.0, 1.0)
}

/// The yard has walls, a lamp and no roof. Nothing is drawn yet.
fn open(renderer: &Renderer) -> (Scene, ShapeId, Picture) {
    let mut yard = cube();
    let lid = yard.1.len() - 2;
    yard.1.truncate(lid);
    let to_world = DAffine3::from_scale(DVec3::splat(4000.0));
    let mut scene = renderer.new_scene().unwrap();
    let gray = Material::matte(Vec3::splat(0.5));
    let walls = add(&mut scene, &yard, gray, to_world);
    let walls = scene.object(walls).unwrap().shape;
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
    (scene, walls, picture.unwrap())
}

/// The colors and how far away everything is. What it is called differs between scenes.
fn draw(
    renderer: &mut Renderer,
    scene: &mut Scene,
    picture: &mut Picture,
) -> (Vec<Vec3>, Vec<f32>) {
    renderer.finish(scene, picture, 4).unwrap();
    let hits = picture.read_first_hits().unwrap();
    let depths = hits.iter().map(|hit| hit.depth).collect();
    (picture.read_color().unwrap(), depths)
}

/// After every change, a picture is exactly like one that is drawn for the first time. The
/// camera goes so far that the card has to count from another place.
#[test]
fn what_was_drawn_before_a_change_leaves_no_trace() {
    type Change = fn(&mut Scene, ShapeId, &mut Picture);
    let changes: [(&str, Change); 5] = [
        ("camera", |_, _, picture| picture.set_camera(camera(1000.0))),
        ("bounces", |_, _, picture| picture.set_bounces(0)),
        ("seed", |_, _, picture| picture.set_seed(1)),
        ("sky", |scene, _, _| {
            scene.set_sky(Sky::even(Vec3::ONE)).unwrap();
        }),
        ("shape", |scene, walls, _| {
            let (points, triangles) = ball(16);
            let round = Shape {
                points: &points,
                triangles: &triangles,
                normals: None,
                named: &[],
            };
            scene.set_shape(walls, &round).unwrap();
        }),
    ];
    let mut renderer = renderer(RaySearch::Software);
    let (mut scene, walls, mut picture) = open(&renderer);
    let mut editions = HashSet::from([picture.edition()]);
    let mut before = draw(&mut renderer, &mut scene, &mut picture);
    for (last, (what, change)) in changes.iter().enumerate() {
        change(&mut scene, walls, &mut picture);
        let changed = draw(&mut renderer, &mut scene, &mut picture);
        assert!(changed != before, "the new {what} does not show");
        assert!(editions.insert(picture.edition()), "{what}");

        let (mut scene, walls, mut picture) = open(&renderer);
        for (_, change) in &changes[..=last] {
            change(&mut scene, walls, &mut picture);
        }
        let fresh = draw(&mut renderer, &mut scene, &mut picture);
        assert!(changed == fresh, "the new {what} shows more than itself");
        let edition = picture.edition();
        assert!(editions.insert(edition), "{what}");
        // It only gets better.
        renderer.finish(&mut scene, &mut picture, 5).unwrap();
        assert_eq!(picture.edition(), edition);
        before = changed;
    }
}
