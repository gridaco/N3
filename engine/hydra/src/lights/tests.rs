use std::f64::consts::{FRAC_PI_2, FRAC_PI_4};

use glam::{DQuat, dvec3, vec3};

use super::*;

/// As Hydra hands over a light without a `ShapingAPI`.
fn light() -> bridge::Light {
    bridge::Light {
        color: [1.0, 0.5, 0.25],
        intensity: 8.0,
        width: 2.0,
        height: 3.0,
        radius: 0.5,
        length: 4.0,
        angle: 90.0,
        cone_angle: 180.0,
        diffuse: 1.0,
        specular: 1.0,
        casts_shadows: true,
        dome_matrix: [
            1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0,
        ],
        ..Default::default()
    }
}

/// What the renderer gets, in a file whose unit is a meter.
fn shown(kind: Kind, light: &bridge::Light, to_world: DAffine3) -> render::Light {
    placed(kind, light, to_world, 1.0).unwrap().0
}

const KINDS: [Kind; 5] = [
    Kind::Rectangle,
    Kind::Disk,
    Kind::Sphere,
    Kind::Cylinder,
    Kind::Distant,
];

#[track_caller]
fn assert_close(found: f32, expected: f64) {
    let off = f64::from(found) / expected - 1.0;
    assert!(off.abs() < 1e-6, "{found} instead of {expected}");
}

#[test]
fn everything_multiplies_the_radiance() {
    let mut light = light();
    assert_eq!(radiance(&light), vec3(8.0, 4.0, 2.0));
    light.exposure = -2.0;
    assert_eq!(radiance(&light), vec3(2.0, 1.0, 0.5));
    // The temperature only counts when it is switched on. It keeps the brightness.
    light.color = [1.0; 3];
    light.temperature = 3000.0;
    assert_eq!(radiance(&light), Vec3::splat(2.0));
    light.use_temperature = true;
    let warm = radiance(&light);
    assert!(warm.x > warm.y && warm.y > warm.z);
    assert!((warm.dot(vec3(0.2126, 0.7152, 0.0722)) - 2.0).abs() < 1e-3);
    for kind in KINDS {
        assert_eq!(shown(kind, &light, DAffine3::IDENTITY).radiance, warm);
    }
}

/// Centimeters, a turn and a stretch that every kind of light can follow.
#[test]
fn sizes_are_in_meters_and_normalize_counts_in_the_files_unit() {
    let light = bridge::Light {
        color: [1.0; 3],
        normalize: true,
        ..light()
    };
    let place = dvec3(1.0, 2.0, 3.0);
    let turn = DQuat::from_rotation_y(FRAC_PI_2);
    let shown = |kind, stretch| {
        let to_world = DAffine3::from_scale_rotation_translation(0.01 * stretch, turn, place);
        let (light, instead) = placed(kind, &light, to_world, 0.01).unwrap();
        assert_eq!(instead, None);
        (light.form, light.radiance)
    };
    let brightness = |radiance: Vec3, area| {
        assert_eq!(radiance, Vec3::splat(radiance.x));
        assert_close(radiance.x, 8.0 / area);
    };
    let is_at = |a: Vec3, b| assert!(a.abs_diff_eq(b, 1e-8), "{a} instead of {b}");

    let (form, radiance) = shown(Kind::Rectangle, dvec3(4.0, 2.0, 1.0));
    brightness(radiance, 8.0 * 6.0);
    let LightForm::Rectangle { center, right, up } = form else {
        panic!("{form:?}")
    };
    assert_eq!(center, place);
    is_at(right, 0.08 * Vec3::NEG_Z);
    is_at(up, 0.06 * Vec3::Y);

    let (form, radiance) = shown(Kind::Disk, dvec3(4.0, 2.0, 1.0));
    brightness(radiance, PI * 2.0 * 1.0);
    let LightForm::Disk { center, right, up } = form else {
        panic!("{form:?}")
    };
    assert_eq!(center, place);
    is_at(right, 0.04 * Vec3::NEG_Z);
    is_at(up, 0.02 * Vec3::Y);

    let (form, radiance) = shown(Kind::Sphere, DVec3::splat(4.0));
    brightness(radiance, 4.0 * PI * 2.0 * 2.0);
    let LightForm::Ball { center, radius } = form else {
        panic!("{form:?}")
    };
    assert_eq!(center, place);
    assert_close(radius, 0.02);

    let (form, radiance) = shown(Kind::Cylinder, dvec3(3.0, 2.0, 2.0));
    brightness(radiance, 2.0 * PI * 1.0 * 12.0);
    let LightForm::Tube {
        center,
        along,
        radius,
    } = form
    else {
        panic!("{form:?}")
    };
    assert_eq!(center, place);
    is_at(along, 0.12 * Vec3::NEG_Z);
    assert_close(radius, 0.01);

    // The unit and the place mean nothing to a distant light, and neither does a stretch.
    let (form, radiance) = shown(Kind::Distant, dvec3(4.0, 2.0, 7.0));
    brightness(radiance, PI * FRAC_PI_4.sin().powi(2));
    let LightForm::Sun { direction, angle } = form else {
        panic!("{form:?}")
    };
    is_at(direction, Vec3::NEG_X);
    assert_close(angle, FRAC_PI_2);
}

/// With `normalize`, a distant light as wide as half the sky or less brings its intensity to
/// a surface that faces it. Up to there USD's rule is the light that arrives.
#[test]
fn a_distant_light_has_the_size_that_usd_says() {
    let sun = |angle, normalize| {
        let light = bridge::Light {
            color: [1.0; 3],
            angle,
            normalize,
            ..light()
        };
        let light = shown(Kind::Distant, &light, DAffine3::IDENTITY);
        let LightForm::Sun { angle, .. } = light.form else {
            panic!("{light:?}")
        };
        (light.radiance.x, f64::from(angle), light.seen_by_camera)
    };
    for (degrees, size) in [
        (0.5, PI * 0.25f64.to_radians().sin().powi(2)),
        (90.0, PI / 2.0),
        (180.0, PI),
        (270.0, 1.5 * PI),
        (360.0, 2.0 * PI),
        (1000.0, 2.0 * PI),
    ] {
        let (radiance, angle, _) = sun(degrees, true);
        assert_close(radiance, 8.0 / size);
        assert_close(angle as f32, f64::from(degrees.min(360.0)).to_radians());
        assert_eq!(sun(degrees, false).0, 8.0);
    }
    // Parallel light, or as good as that. What arrives is the intensity itself.
    for (degrees, normalize) in [(0.0, false), (0.0, true), (-5.0, false)] {
        let (radiance, angle, seen_by_camera) = sun(degrees, normalize);
        assert_close(radiance, 8.0 / (PI * (angle / 2.0).sin().powi(2)));
        assert!(angle < 1.1e-5 && !seen_by_camera);
    }
}

#[test]
fn it_shines_along_minus_z_even_in_a_mirror() {
    let turn = DAffine3::from_quat(DQuat::from_rotation_x(0.5));
    let light = bridge::Light {
        cone_angle: 40.0,
        ..light()
    };
    for mirror in [
        dvec3(1.0, 1.0, 1.0),
        dvec3(-1.0, 1.0, 1.0),
        dvec3(1.0, -1.0, 1.0),
        dvec3(1.0, 1.0, -1.0),
    ] {
        let to_world = turn * DAffine3::from_scale(mirror);
        let shines_to = to_world.transform_vector3(DVec3::NEG_Z).as_vec3();
        for kind in KINDS {
            let light = shown(kind, &light, to_world);
            let forward = match light.form {
                LightForm::Rectangle { right, up, .. } | LightForm::Disk { right, up, .. } => {
                    up.cross(right).normalize()
                }
                LightForm::Sun { direction, .. } => direction,
                // Only their beam has a direction.
                LightForm::Ball { .. } | LightForm::Tube { .. } => shines_to,
                LightForm::Dome { .. } => unreachable!(),
            };
            assert!(forward.abs_diff_eq(shines_to, 1e-6), "{mirror}, {light:?}");
            let axis = light.beam.unwrap().axis;
            assert!(axis.abs_diff_eq(shines_to, 1e-6), "{mirror}, {light:?}");
        }
    }
}

#[test]
fn a_light_needs_a_size_and_a_brightness() {
    let refused = |kind, change: fn(&mut bridge::Light)| {
        let mut light = light();
        change(&mut light);
        placed(kind, &light, DAffine3::IDENTITY, 1.0).unwrap_err()
    };
    assert_eq!(refused(Kind::Rectangle, |light| light.width = 0.0), NO_SIZE);
    assert_eq!(
        refused(Kind::Rectangle, |light| light.height = 0.0),
        NO_SIZE
    );
    assert_eq!(refused(Kind::Disk, |light| light.radius = 0.0), NO_SIZE);
    assert_eq!(refused(Kind::Sphere, |light| light.radius = 0.0), NO_SIZE);
    assert_eq!(refused(Kind::Cylinder, |light| light.radius = 0.0), NO_SIZE);
    assert_eq!(refused(Kind::Cylinder, |light| light.length = 0.0), NO_SIZE);
    assert_eq!(
        refused(Kind::Rectangle, |light| light.height = f32::NAN),
        NOT_NUMBERS
    );
    assert_eq!(
        refused(Kind::Distant, |light| light.angle = f32::NAN),
        NOT_NUMBERS
    );
    for kind in KINDS {
        // Two to the power of a thousand.
        assert_eq!(refused(kind, |light| light.exposure = 1000.0), NOT_NUMBERS);
        for change in [
            |light: &mut bridge::Light| light.cone_angle = f32::NAN,
            |light: &mut bridge::Light| light.cone_softness = f32::NAN,
            |light: &mut bridge::Light| light.focus = f32::INFINITY,
        ] {
            assert_eq!(refused(kind, change), NOT_NUMBERS);
        }
    }
}

/// Points and lines have no size, but a power. It stays what it is.
#[test]
fn normalize_gives_light_to_what_has_no_size() {
    let mut light = bridge::Light {
        color: [1.0; 3],
        normalize: true,
        seen_by_camera: true,
        ..light()
    };
    let power = |light: render::Light| {
        let area = match light.form {
            LightForm::Rectangle { right, up, .. } => right.length() * up.length(),
            LightForm::Disk { right, up, .. } => right.length() * up.length() * PI as f32 / 4.0,
            LightForm::Ball { radius, .. } => 4.0 * PI as f32 * radius * radius,
            LightForm::Tube { along, radius, .. } => TAU as f32 * radius * along.length(),
            LightForm::Sun { .. } | LightForm::Dome { .. } => unreachable!(),
        };
        light.radiance.x * area
    };
    let stretch = DAffine3::from_scale(dvec3(2.0, 2.0, 2.0));
    for with_size in [true, false] {
        if !with_size {
            (light.width, light.radius) = (0.0, 0.0);
        }
        for kind in &KINDS[..4] {
            let light = shown(*kind, &light, stretch);
            assert_close(power(light), 8.0);
            assert_eq!(light.seen_by_camera, with_size, "{light:?}");
        }
    }
}

#[test]
fn what_is_stretched_out_of_shape_keeps_its_surface() {
    let light = bridge::Light {
        color: [1.0; 3],
        radius: 1.0,
        length: 1.0,
        width: 1.0,
        height: 1.0,
        normalize: true,
        ..light()
    };
    let check = |kind, to_world: DAffine3, area: f64, slack: f64, what: Option<&str>| {
        let (light, instead) = placed(kind, &light, to_world, 1.0).unwrap();
        assert!(
            instead.is_some() == what.is_some()
                && instead.unwrap_or("").contains(what.unwrap_or("")),
            "{light:?}: {instead:?}"
        );
        let found = 8.0 / f64::from(light.radiance.x);
        assert!(
            (found / area - 1.0).abs() < slack,
            "{light:?}: {found}, not {area}"
        );
        light.form
    };
    let turn = DAffine3::from_rotation_y(0.3) * DAffine3::from_rotation_x(1.0);
    let skew = |x: DVec3, y: DVec3, z: DVec3| turn * DAffine3::from_mat3(DMat3::from_cols(x, y, z));
    let leaning = dvec3(0.5, 1.0, 0.0);

    let to_world = skew(DVec3::X, leaning, DVec3::Z);
    let form = check(Kind::Rectangle, to_world, 1.0, 1e-6, Some("rectangle"));
    let LightForm::Rectangle { right, up, .. } = form else {
        panic!("{form:?}")
    };
    assert!(right.dot(up).abs() < 1e-6);
    // Which way Z leans does not matter to a rectangle.
    let to_world = skew(DVec3::X, DVec3::Y, dvec3(0.3, 0.2, 1.0));
    check(Kind::Rectangle, to_world, 1.0, 1e-6, None);

    // A skewed circle is an ellipse, and that is shown exactly.
    let (x, y) = (dvec3(1.5, 0.0, 0.0), dvec3(0.5, 1.0, 0.0));
    let to_world = skew(x, y, DVec3::Z);
    let form = check(Kind::Disk, to_world, PI * 1.5, 1e-6, None);
    let LightForm::Disk { right, up, .. } = form else {
        panic!("{form:?}")
    };
    let (right, up) = (right.as_dvec3() / 2.0, up.as_dvec3() / 2.0);
    for i in 0..16 {
        let (sine, cosine) = (f64::from(i) * TAU / 16.0).sin_cos();
        let edge = to_world.transform_vector3(dvec3(cosine, sine, 0.0));
        let (across, high) = (
            edge.dot(right) / right.length_squared(),
            edge.dot(up) / up.length_squared(),
        );
        assert!(
            (across * across + high * high - 1.0).abs() < 1e-6,
            "{form:?}"
        );
    }

    // An egg twice as long as it is wide. Its surface has a formula.
    let edge = 0.75f64.sqrt();
    let egg = TAU * (1.0 + 2.0 / edge * edge.asin());
    for axis in DVec3::AXES {
        let to_world = turn * DAffine3::from_scale(DVec3::ONE + axis);
        check(Kind::Sphere, to_world, egg, 0.012, Some("egg"));
    }
    let to_world = skew(DVec3::X, leaning, DVec3::Z);
    // Summed up in many small steps.
    check(
        Kind::Sphere,
        to_world,
        4.0 * PI * 1.032_758,
        0.012,
        Some("egg"),
    );

    // The way around an ellipse twice as long as it is wide.
    let around = 9.688_448_220_547_675;
    let to_world = turn * DAffine3::from_scale(dvec3(3.0, 1.0, 2.0));
    check(Kind::Cylinder, to_world, 3.0 * around, 1e-6, Some("tube"));
    // Slanted ends change nothing about the surface.
    let to_world = skew(DVec3::X, leaning, DVec3::Z);
    check(Kind::Cylinder, to_world, TAU, 1e-6, Some("tube"));
}

#[test]
fn numbers_of_a_beam_out_of_range_count_as_usd_says() {
    let beam = |cone_angle, cone_softness, focus| {
        let light = bridge::Light {
            cone_angle,
            cone_softness,
            focus,
            focus_tint: [0.1, 0.2, 0.3],
            ..light()
        };
        let beam = shown(Kind::Sphere, &light, DAffine3::IDENTITY).beam?;
        assert_eq!(beam.focus_tint, vec3(0.1, 0.2, 0.3));
        Some((beam.cone, beam.softness, beam.focus))
    };
    let half_turn = PI as f32;
    assert_eq!(beam(180.0, 0.0, 0.0), None);
    assert_eq!(beam(90.0, 0.0, 0.0), Some((half_turn / 2.0, 0.0, 0.0)));
    assert_eq!(beam(180.0, 0.5, 0.0), Some((half_turn, 0.5, 0.0)));
    assert_eq!(beam(180.0, 0.0, 3.0), Some((half_turn, 0.0, 3.0)));
    // Too wide, too soft, and a focus below zero.
    assert_eq!(beam(500.0, -1.0, -2.0), None);
    assert_eq!(beam(-20.0, 7.0, -2.0), Some((0.0, 1.0, 0.0)));
}

#[test]
fn a_sky_can_be_turned_and_mirrored() {
    let turn = DQuat::from_euler(glam::EulerRot::XYZ, 0.3, -1.2, 2.0);
    let turn = DMat3::from_quat(turn);
    let close = |found: Mat3, expected: DMat3| found.as_dmat3().abs_diff_eq(expected, 1e-6);
    let place = |matrix| DAffine3::from_mat3_translation(matrix, dvec3(7.0, 8.0, 9.0));
    for mirror in [
        DVec3::ONE,
        dvec3(-1.0, 1.0, 1.0),
        dvec3(1.0, -1.0, 1.0),
        dvec3(1.0, 1.0, -1.0),
        dvec3(-1.0, -1.0, -1.0),
    ] {
        let matrix = turn * DMat3::from_diagonal(mirror);
        // How large it is does not matter.
        let (found, is_all) = turn_of_sky(place(matrix * 0.01));
        assert!(close(found, matrix) && is_all, "{mirror}: {found}");
    }
    let stretched = turn * DMat3::from_diagonal(dvec3(1.0, 2.0, 1.0));
    let (found, is_all) = turn_of_sky(place(stretched));
    assert!(close(found, turn) && !is_all, "{found}");
    // What is left of a skewed one still has right angles.
    let skew = DMat3::from_cols(DVec3::X, dvec3(0.5, 1.0, 0.0), DVec3::Z);
    let (found, is_all) = turn_of_sky(place(skew));
    let square = found.transpose() * found;
    assert!(
        square.abs_diff_eq(Mat3::IDENTITY, 1e-6) && !is_all,
        "{found}"
    );
}

#[test]
fn a_dome_has_no_size() {
    let light = bridge::Light {
        color: [1.0; 3],
        normalize: true,
        ..light()
    };
    let stretch = DAffine3::from_scale(dvec3(4.0, 2.0, 1.0));
    let dome = dome("/Dome".into(), &light, stretch).unwrap();
    assert_eq!(dome.radiance, Vec3::splat(8.0));
}
