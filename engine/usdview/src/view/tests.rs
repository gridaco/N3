use std::f64::consts::PI;

use glam::{DMat4, DVec3, Vec3, dvec3, vec2};
use n3_render::Projection;

use super::*;

/// A view as OpenGL has it, written down row by row for vectors on the left.
fn view(to_camera: DMat4, to_picture: DMat4) -> View {
    View {
        to_camera: to_camera.to_cols_array(),
        to_picture: to_picture.to_cols_array(),
        camera: "/Camera".to_owned(),
        width: 200,
        height: 100,
        background: [0.0; 4],
        shows_render: true,
        shows_proxy: false,
        shows_guide: false,
        samples: 1,
        removes_noise: false,
    }
}

/// What a camera of its own space sees between two corners, as OpenGL would have it.
fn frustum(low: [f64; 2], high: [f64; 2], near: f64, far: f64) -> DMat4 {
    let [width, height, depth] = [high[0] - low[0], high[1] - low[1], far - near];
    DMat4::from_cols_array(&[
        2.0 / width,
        0.0,
        0.0,
        0.0, //
        0.0,
        2.0 / height,
        0.0,
        0.0, //
        (high[0] + low[0]) / width,
        (high[1] + low[1]) / height,
        -(far + near) / depth,
        -1.0, //
        0.0,
        0.0,
        -2.0 * far * near / depth,
        0.0,
    ])
}

fn box_ahead(low: [f64; 2], high: [f64; 2], near: f64, far: f64) -> DMat4 {
    let [width, height, depth] = [high[0] - low[0], high[1] - low[1], far - near];
    DMat4::from_cols_array(&[
        2.0 / width,
        0.0,
        0.0,
        0.0, //
        0.0,
        2.0 / height,
        0.0,
        0.0, //
        0.0,
        0.0,
        -2.0 / depth,
        0.0, //
        -(high[0] + low[0]) / width,
        -(high[1] + low[1]) / height,
        -(far + near) / depth,
        1.0,
    ])
}

/// Where a point is in the picture, from the corner at the lower left to the one at the upper right,
/// and its depth, all from 0 to 1. The way a host works it out.
fn in_the_host(view: &View, point: DVec3) -> [f64; 3] {
    let place = matrix(&view.to_picture) * matrix(&view.to_camera) * point.extend(1.0);
    (place.truncate() / place.w / 2.0 + 0.5).to_array()
}

/// The same, the way that our cameras work.
fn in_ours(view: &View, point: DVec3) -> [f64; 3] {
    let camera = view.through(None).unwrap();
    let seen = camera.to_world.inverse().transform_point3(point);
    let ahead = -seen.z;
    let across = match camera.projection {
        Projection::Perspective => seen.truncate() / ahead,
        Projection::Parallel => seen.truncate(),
    };
    let (low, high) = (camera.window_low.as_dvec2(), camera.window_high.as_dvec2());
    let place = (across - low) / (high - low);
    let [x, y, z, w] = depth(&camera).map(f64::from);
    [place.x, place.y, (x * ahead + y) / (z * ahead + w)]
}

#[test]
fn our_camera_sees_what_the_host_sees() {
    let turned = DAffine3::from_rotation_y(0.4)
        * DAffine3::from_rotation_x(-0.3)
        * DAffine3::from_translation(dvec3(1.0, 2.0, 3.0));
    let cameras = [
        DAffine3::IDENTITY,
        turned,
        // A camera of a scene can be scaled, and mirrored.
        turned * DAffine3::from_scale(dvec3(2.0, 2.0, 2.0)),
        turned * DAffine3::from_scale(dvec3(-1.0, 1.0, 1.0)),
        turned * DAffine3::from_scale(dvec3(0.5, 3.0, 2.0)),
    ];
    let windows = [
        frustum([-0.2, -0.1], [0.2, 0.1], 0.5, 50.0),
        // Only a part of the picture, to the side.
        frustum([0.1, -0.3], [0.3, -0.2], 0.5, 50.0),
        box_ahead([-2.0, -1.0], [2.0, 1.0], 0.5, 50.0),
        box_ahead([1.0, -3.0], [2.0, -2.5], 0.5, 50.0),
    ];
    for to_world in cameras {
        for to_picture in windows {
            let view = view(DMat4::from(to_world.inverse()), to_picture);
            let points = [
                dvec3(0.1, 0.2, -1.0),
                dvec3(-3.0, 1.0, -7.0),
                dvec3(0.0, 0.0, -30.0),
            ];
            for point in points.map(|point| to_world.transform_point3(point)) {
                let (theirs, ours) = (in_the_host(&view, point), in_ours(&view, point));
                for (a, b) in theirs.into_iter().zip(ours) {
                    assert!(
                        (a - b).abs() < 1e-5,
                        "{theirs:?} {ours:?} {to_world:?} {to_picture:?}"
                    );
                }
            }
        }
    }
}

#[test]
fn what_is_near_and_far_stays_out() {
    for size in [1.0, 4.0] {
        let to_camera = DMat4::from_scale(DVec3::splat(1.0 / size));
        for to_picture in [
            frustum([-0.2, -0.1], [0.2, 0.1], 0.5, 50.0),
            box_ahead([-2.0, -1.0], [2.0, 1.0], 0.5, 50.0),
        ] {
            let camera = view(to_camera, to_picture).through(None).unwrap();
            assert!((camera.near - 0.5 * size as f32).abs() < 1e-4, "{camera:?}");
            assert!((camera.far - 50.0 * size as f32).abs() < 1e-2, "{camera:?}");
        }
    }
}

/// The host's matrix has no number for the end of such a camera, or none for anything along the view.
#[test]
fn cameras_may_see_everything_ahead() {
    let endless = f32::MAX;
    for (near, far, without, with) in [
        (0.0, 1000.0, [0.0, endless], [0.0, 1000.0]),
        (2.0, f64::INFINITY, [0.0, endless], [2.0, endless]),
        (0.0001, 1e30, [0.0001, endless], [0.0001, 1e30]),
        // Only the sky is left of what this sees.
        (2.0, 2.0, [0.0, endless], [2.0, 2.0]),
    ] {
        let to_picture = frustum([-0.2, -0.1], [0.2, 0.1], near, far);
        let view = view(DMat4::IDENTITY, to_picture);
        let known = n3_hydra::Camera {
            near: near as f32,
            far: far as f32,
            ..scene_camera()
        };
        for (known, right) in [(None, without), (Some(&known), with)] {
            let camera = view.through(known).unwrap();
            assert_eq!([camera.near, camera.far], right, "{near} to {far}");
            let [x, y, z, w] = depth(&camera);
            let depth = (5.0 * x + y) / (5.0 * z + w);
            let right = 1.0 - camera.near / 5.0;
            let is_right = near == far || (depth - right).abs() < 0.01;
            assert!(is_right, "{near} to {far}: {depth}, not {right}");
        }
    }
    let nothing = view(DMat4::IDENTITY, DMat4::from_cols_array(&[f64::NAN; 16]));
    assert!(nothing.through(None).is_none());
    // As the scene has it, only wider, because the picture is.
    let camera = nothing.through(Some(&scene_camera())).unwrap();
    assert_eq!(camera.window_low, vec2(-2.0, -1.0));
    assert_eq!([camera.near, camera.far], [1.0, 2.0]);
}

#[test]
fn our_cameras_only_turn_and_move() {
    let mirrored =
        DAffine3::from_rotation_z(PI / 5.0) * DAffine3::from_scale(dvec3(-3.0, 2.0, 1.0));
    let to_picture = frustum([-0.2, -0.1], [0.2, 0.1], 0.5, 50.0);
    let camera = view(DMat4::from(mirrored.inverse()), to_picture)
        .through(None)
        .unwrap();
    let turn = camera.to_world.matrix3;
    assert!((turn.determinant() - 1.0).abs() < 1e-9);
    assert!((turn.transpose() * turn).abs_diff_eq(DMat3::IDENTITY, 1e-9));
    // Its left is where our right is.
    assert!(
        camera.window_low.abs_diff_eq(vec2(0.6, -0.2), 1e-6),
        "{camera:?}"
    );
}

#[test]
fn a_view_of_nothing_is_no_camera() {
    let to_picture = frustum([-0.2, -0.1], [0.2, 0.1], 0.5, 50.0);
    assert!(view(DMat4::ZERO, to_picture).through(None).is_none());
    assert!(view(DMat4::IDENTITY, DMat4::ZERO).through(None).is_none());
    let mut broken = view(DMat4::IDENTITY, to_picture);
    broken.to_camera[12] = f64::NAN;
    assert!(broken.through(None).is_none());
    // So narrow that everything it could see is on one line.
    let mut narrow = view(DMat4::IDENTITY, to_picture);
    narrow.to_picture[0] = f64::INFINITY;
    assert!(narrow.through(None).is_none());
}

fn scene_camera() -> n3_hydra::Camera {
    n3_hydra::Camera {
        path: "/Camera".to_owned(),
        to_world: DAffine3::IDENTITY,
        projection: n3_hydra::Projection::Perspective,
        window_low: Vec3::NEG_ONE.truncate(),
        window_high: Vec3::ONE.truncate(),
        near: 1.0,
        far: 2.0,
        exposure: 1.0,
        lens: None,
        shutter: [0.0; 2],
    }
}

#[test]
fn the_lens_is_that_of_the_scene() {
    let mut known = scene_camera();
    let view = view(
        DMat4::IDENTITY,
        frustum([-0.2, -0.1], [0.2, 0.1], 0.5, 50.0),
    );
    assert_eq!(view.through(Some(&known)).unwrap().lens, None);
    known.lens = Some(n3_hydra::Lens {
        radius: 0.1,
        focus: 3.0,
    });
    let lens = view.through(Some(&known)).unwrap().lens.unwrap();
    assert_eq!((lens.radius, lens.focus), (0.1, 3.0));
}
