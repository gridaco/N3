//! Meshes whose points are moved by bones. The numbers are worked out by hand.

use std::f32::consts::FRAC_1_SQRT_2;

use glam::vec3;

use super::*;
use crate::scene::{Scene, Shape, Values};

fn live() -> Live {
    Live::new(Stage::open(SKELETONS).unwrap())
}

/// The only shape at a path, and where it is.
fn at<'a>(scene: &'a Scene, path: &str) -> (&'a Shape, DAffine3) {
    let mut there = (0..scene.objects.len()).filter(|&i| scene.object_path(i) == path);
    let object = &scene.objects[there
        .next()
        .unwrap_or_else(|| panic!("{path} is not shown"))];
    assert_eq!(there.next(), None, "{path} is there twice");
    (&scene.shapes[object.shape as usize], object.to_world)
}

#[track_caller]
fn assert_close(found: &[Vec3], expected: &[Vec3]) {
    let mut both = found.iter().zip(expected);
    let is_close = found.len() == expected.len() && both.all(|(a, b)| a.abs_diff_eq(*b, 1e-6));
    assert!(is_close, "{found:?} instead of {expected:?}");
}

#[test]
fn points_go_where_the_bones_take_them() {
    let mut live = live();
    let scene = live.scene();
    assert_eq!(scene.missing, []);
    let (sleeve, _) = at(&scene, "/Arm/Sleeve");
    assert_close(&sleeve.points[..3], &[Vec3::ZERO, Vec3::X, 2.0 * Vec3::X]);

    // The last point is half on the upper bone, which stays, and half on the lower one.
    for (frame, up) in [
        (5.0, vec3(FRAC_1_SQRT_2, FRAC_1_SQRT_2, 0.0)),
        (10.0, Vec3::Y),
    ] {
        live.stage.show_frame(frame);
        live.update();
        let scene = live.scene();
        let (sleeve, _) = at(&scene, "/Arm/Sleeve");
        let half = (Vec3::X + up) / 2.0;
        let front = [Vec3::ZERO, Vec3::X, Vec3::X + up];
        let back = [Vec3::Z, Vec3::X + Vec3::Z, Vec3::X + half + Vec3::Z];
        assert_close(&sleeve.points, &[front, back].concat());

        // The normals turn along. OpenUSD does not make the mixed one as long as the others,
        // but we do.
        let Some(Values::Points(normals)) = &sleeve.normals else {
            panic!("{:?}", sleeve.normals);
        };
        let turned = vec3(-up.y, up.x, 0.0);
        let mixed = (Vec3::Y + turned).normalize();
        assert_close(
            normals,
            &[Vec3::Y, Vec3::Y, turned, Vec3::Y, Vec3::Y, mixed],
        );

        let (watch, to_world) = at(&scene, "/Arm/Watch");
        let points: Vec<Vec3> = (watch.points.iter())
            .map(|point| to_world.transform_point3(point.as_dvec3()).as_vec3())
            .collect();
        let start = Vec3::X + up;
        assert_close(&points, &[start, start + up, start + Vec3::Z]);
    }
}

#[test]
fn copies_can_have_poses_of_their_own() {
    let mut live = live();
    live.stage.show_frame(10.0);
    live.update();
    let scene = live.scene();
    for (path, z, tail) in [
        ("First", 0.0, 1.0),
        ("Second", 10.0, 5.0),
        ("Third", 20.0, 5.0),
    ] {
        let (skin, to_world) = at(&scene, &format!("/Pond/{path}/Skin"));
        assert_close(&skin.points, &[Vec3::ZERO, vec3(1.0, 0.0, tail), Vec3::Y]);
        assert_eq!(to_world.translation, dvec3(0.0, 0.0, z));
    }
}

#[test]
fn a_mesh_can_turn_into_another_shape() {
    let mut live = live();
    live.stage.show_frame(2.5);
    live.update();
    let scene = live.scene();
    let (mouth, _) = at(&scene, "/Face/Mouth");
    assert_close(&mouth.points, &[Vec3::ZERO, Vec3::X, 1.5 * Vec3::Y]);
}
