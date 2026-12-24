use std::f64::consts::{PI, TAU};

use glam::{Vec2, dvec3, vec2, vec3};

use super::known::{arriving, outline, received, solid_angle, spots};
use super::*;
use crate::gpu::testing::{ask, test_gpu};
use crate::scene::{Key, tables::LightRow};
use crate::trace::RAY_SHADER;

/// Matches `Question` in the shader below.
#[derive(Debug, Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
#[repr(C)]
struct Question {
    light: LightRow,
    position: Vec3,
    padding: u32,
    u: Vec2,
    padding_too: Vec2,
}

/// Matches `Answer` in the shader below.
#[derive(Debug, Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
#[repr(C)]
struct Answer {
    direction: Vec3,
    distance: f32,
    density: f32,
    density_again: f32,
    crossed: f32,
    padding: u32,
}

const QUESTION: &str = "
struct Question { light: Light, position: vec3f, padding: u32, u: vec2f, padding_too: vec2f }
struct Answer { direction: vec3f, distance: f32, density: f32, density_again: f32, crossed: f32, padding: u32 }

fn answer(q: Question) -> Answer {
    let towards = point_on_light(q.light, q.position, q.u);
    let crossed = cross_light(q.light, Ray(q.position, 0.0, towards.direction, 3e38));
    let again = light_density(q.light, q.position, towards.direction, crossed);
    return Answer(towards.direction, towards.distance, towards.density, again, crossed, 0u);
}
";

/// The directions that `side` times `side` evenly spread numbers lead to.
fn directions_to(form: LightForm, point: DVec3, side: u32) -> Vec<Answer> {
    let light = Light {
        form,
        radiance: Vec3::ONE,
        seen_by_camera: true,
    };
    light.check().unwrap();
    // Any name will do here.
    let name = Key {
        index: 0,
        serial: 1,
    };
    let questions: Vec<Question> = (0..side * side)
        .map(|i| Question {
            light: LightRow::new(name, &light, point),
            position: Vec3::ZERO,
            padding: 0,
            u: vec2((i % side) as f32 + 0.5, (i / side) as f32 + 0.5) / side as f32,
            padding_too: Vec2::ZERO,
        })
        .collect();
    let sampling = include_str!("../../shaders/sampling.wgsl");
    let shader = [RAY_SHADER, sampling, SHADER, QUESTION];
    ask(&test_gpu(), &shader, &[], |_| {}, &questions)
}

fn rectangle(center: DVec3, right: Vec3, up: Vec3) -> LightForm {
    LightForm::Rectangle { center, right, up }
}

fn disk(center: DVec3, right: Vec3, up: Vec3) -> LightForm {
    LightForm::Disk { center, right, up }
}

fn ball(center: DVec3, radius: f32) -> LightForm {
    LightForm::Ball { center, radius }
}

fn tube(center: DVec3, along: Vec3, radius: f32) -> LightForm {
    LightForm::Tube {
        center,
        along,
        radius,
    }
}

fn sun(direction: Vec3, degrees: f32) -> LightForm {
    let angle = degrees.to_radians();
    LightForm::Sun { direction, angle }
}

/// Points on a light must be spread the way their densities say. Then sums over them give
/// the known answers.
#[test]
fn points_on_a_light_are_spread_evenly() {
    let table = rectangle(dvec3(0.0, 0.5, 0.0), 1.5 * Vec3::Z, 2.0 * Vec3::X);
    let leaning = rectangle(dvec3(-1.0, 2.0, 0.0), Vec3::Z, vec3(1.0, 1.0, 0.0));
    let cases = [
        ("right below", table, dvec3(0.0, 0.0, 0.0)),
        ("off to one side", table, dvec3(3.0, 0.1, -2.0)),
        ("below an edge", table, dvec3(1.0, 0.0, 0.0)),
        ("almost touching", table, dvec3(0.3, 0.499, 0.2)),
        ("a leaning light", leaning, dvec3(0.5, 0.0, 0.7)),
        (
            "far and small",
            rectangle(dvec3(1.0, 40.0, 0.0), 0.1 * Vec3::Z, 0.1 * Vec3::X),
            dvec3(0.0, 0.0, 3.0),
        ),
        (
            "far and large",
            rectangle(dvec3(1.0, 40.0, 0.0), 3.0 * Vec3::Z, 2.0 * Vec3::X),
            dvec3(0.0, 0.0, 3.0),
        ),
        (
            "a thin strip",
            rectangle(dvec3(0.0, 1.0, 0.0), 0.001 * Vec3::Z, 2.0 * Vec3::X),
            dvec3(0.2, 0.0, 0.1),
        ),
        (
            "below a disk",
            disk(dvec3(0.0, 1.0, 0.0), Vec3::Z, Vec3::X),
            dvec3(0.0, 0.0, 0.0),
        ),
        (
            "beside an ellipse",
            disk(dvec3(-1.0, 2.0, 0.0), 2.0 * Vec3::Z, vec3(1.0, 1.0, 0.0)),
            dvec3(0.5, 0.0, 0.7),
        ),
        (
            "a tiny disk",
            disk(dvec3(1.0, 40.0, 0.0), 1e-3 * Vec3::Z, 1e-3 * Vec3::X),
            dvec3(0.0, 0.0, 3.0),
        ),
        (
            "a ball",
            ball(dvec3(0.3, 2.0, -1.0), 0.7),
            dvec3(0.0, 0.0, 0.0),
        ),
        (
            "a ball that almost touches",
            ball(dvec3(0.3, 2.0, -1.0), 0.7),
            dvec3(0.3, 1.299, -1.0),
        ),
        (
            "a tiny ball",
            ball(dvec3(0.5, 0.2, 3.0), 1e-4),
            dvec3(0.0, 0.0, 3.0),
        ),
        (
            "a ball far away",
            ball(dvec3(100.0, 20.0, 0.0), 0.01),
            dvec3(0.0, 0.0, 3.0),
        ),
        (
            "a huge ball",
            ball(dvec3(1e6, 0.0, 0.0), 1e6 - 10.0),
            dvec3(0.0, 0.0, 3.0),
        ),
        (
            "a tube",
            tube(dvec3(0.3, 2.0, -1.0), vec3(1.0, 0.5, 0.2), 0.3),
            dvec3(0.0, 0.0, 0.0),
        ),
        (
            "a tube that almost touches",
            tube(dvec3(0.0, 0.501, 0.0), 2.0 * Vec3::Z, 0.5),
            dvec3(0.0, 0.0, 0.2),
        ),
        (
            "beyond the end of a tube",
            tube(dvec3(0.0, 0.5, 0.0), 2.0 * Vec3::Z, 0.3),
            dvec3(0.1, 0.0, 1.7),
        ),
        (
            "a thin tube",
            tube(dvec3(0.0, 1.0, 0.0), 2.0 * Vec3::X, 1e-4),
            dvec3(0.2, 0.0, 0.1),
        ),
        (
            "a tube far away",
            tube(dvec3(100.0, 20.0, 0.0), 0.03 * Vec3::Y, 0.01),
            dvec3(0.0, 0.0, 3.0),
        ),
        ("the sun", sun(vec3(0.3, -2.0, 1.0), 0.53), DVec3::ZERO),
        ("a very narrow sun", sun(Vec3::NEG_Y, 6e-5), DVec3::ZERO),
        ("a wide sun", sun(vec3(-2.0, 0.1, 1.0), 170.0), DVec3::ZERO),
        (
            "more than half the sky",
            sun(vec3(-2.0, 0.1, 1.0), 300.0),
            DVec3::ZERO,
        ),
        ("the whole sky", sun(Vec3::X, 360.0), DVec3::ZERO),
    ];
    for (name, form, point) in cases {
        let answers = directions_to(form, point, 128);
        let mut covered = 0.0;
        let mut arrived = DVec3::ZERO;
        for answer in &answers {
            let near = |a: f32, b: f32, share: f32| (a - b).abs() <= share * a.abs();
            assert!(
                near(answer.distance, answer.crossed, 1e-3),
                "{name}: points beside the light: {answer:?}"
            );
            assert!(
                near(answer.density, answer.density_again, 1e-3),
                "{name}: two densities for one direction: {answer:?}"
            );
            let share = 1.0 / (f64::from(answer.density) * answers.len() as f64);
            covered += share;
            arrived += share * answer.direction.as_dvec3();
        }
        let (right_covered, right_arrived) = match form {
            LightForm::Sun { direction, angle } => {
                let half = 0.5 * f64::from(angle);
                let to_sun = -direction.as_dvec3().normalize();
                let covered = 4.0 * PI * (0.5 * half).sin().powi(2);
                (covered, PI * half.sin().powi(2) * to_sun)
            }
            _ => {
                let outline = outline(&form, point, 128);
                (solid_angle(&outline), arriving(&outline))
            }
        };
        let off = (covered / right_covered - 1.0).abs();
        assert!(
            off < 1e-3,
            "{name}: covers {covered} instead of {right_covered}"
        );
        let off = arrived.distance(right_arrived) / right_covered;
        assert!(
            off < 1e-3,
            "{name}: {arrived} arrives instead of {right_arrived}"
        );
    }
}

/// Two ways to work out the known answers agree, and so do the formulas for single forms.
#[test]
fn the_known_answers_are_right() {
    let near = |a: f64, b: f64| assert!((a / b - 1.0).abs() < 2e-4, "{a} instead of {b}");
    let point = dvec3(0.5, -1.0, 0.25);

    let above_point = disk(point + 1.5 * DVec3::Y, 2.0 * Vec3::Z, 2.0 * Vec3::X);
    near(received(&above_point, point, DVec3::Y), PI / 3.25);
    let covered = solid_angle(&outline(&above_point, point, 128));
    near(covered, TAU * (1.0 - 1.5 / 3.25f64.sqrt()));
    let to_center = dvec3(1.0, 2.0, 2.0);
    let above_point = ball(point + to_center, 1.8);
    near(received(&above_point, point, to_center / 3.0), PI * 0.36);
    let covered = solid_angle(&outline(&above_point, point, 128));
    near(covered, TAU * (1.0 - (1.0 - 0.36f64).sqrt()));
    let (above_point, wide) = (sun(Vec3::NEG_Y, 40.0), sun(Vec3::NEG_Y, 320.0));
    let sine = 20f64.to_radians().sin();
    near(received(&above_point, point, DVec3::Y), PI * sine * sine);
    near(received(&wide, point, DVec3::Y), PI);
    near(
        received(&wide, point, DVec3::NEG_Y),
        PI * (1.0 - sine * sine),
    );

    let center = point + to_center;
    let forms = [
        rectangle(center, 1.5 * Vec3::Z, vec3(1.0, 1.0, 0.0)),
        disk(center, 1.5 * Vec3::Z, vec3(1.0, 1.0, 0.0)),
        ball(center, 1.8),
        tube(center, vec3(1.0, 0.5, 0.2), 0.8),
        sun(-to_center.as_vec3(), 70.0),
    ];
    for form in forms {
        let spots = spots(&form, 500);
        // Seen from the last one, the horizon cuts through the middle of the light.
        let normals = [DVec3::Y, to_center / 3.0, dvec3(2.0, -1.0, 0.0).normalize()];
        for normal in normals {
            let sum: f64 = spots.iter().map(|spot| spot.gives(point, normal)).sum();
            near(received(&form, point, normal), sum);
        }
    }
}

#[test]
fn from_behind_or_inside_there_is_no_light() {
    let center = dvec3(0.0, 1.0, 0.0);
    let behind = center + 0.5 * DVec3::Y;
    let cases = [
        (rectangle(center, Vec3::Z, Vec3::X), behind),
        (disk(center, Vec3::Z, Vec3::X), behind),
        (ball(center, 0.51), behind),
        (tube(center, Vec3::X, 0.51), behind),
        // In front of the open end.
        (tube(center, 0.5 * Vec3::Y, 0.1), behind),
    ];
    for (form, point) in cases {
        assert!(outline(&form, point, 128).is_empty());
        for answer in directions_to(form, point, 4) {
            assert_eq!(answer.density, 0.0, "{form:?}");
        }
    }
}

#[test]
fn what_has_no_size_is_refused() {
    let center = dvec3(0.0, 1.0, 0.0);
    let not_a_number = dvec3(0.0, f64::NAN, 0.0);
    let cases = [
        (rectangle(center, Vec3::X, Vec3::ZERO), "no length"),
        (disk(center, Vec3::X, vec3(0.1, 1.0, 0.0)), "right angle"),
        (rectangle(not_a_number, Vec3::X, Vec3::Y), "not a number"),
        (ball(center, 0.0), "radius of a ball"),
        (ball(center, f32::NAN), "radius of a ball"),
        (ball(not_a_number, 1.0), "not a number"),
        (tube(center, Vec3::ZERO, 0.1), "length of a tube"),
        (tube(center, Vec3::X, -0.1), "radius of a tube"),
        (tube(center, Vec3::X, f32::INFINITY), "radius of a tube"),
        // Its square is too large for the card.
        (ball(center, 1e25), "radius of a ball"),
        (sun(Vec3::ZERO, 1.0), "length of a sun's direction"),
        (sun(Vec3::Y, 0.0), "angle of a sun"),
        (sun(Vec3::Y, 361.0), "angle of a sun"),
    ];
    for (form, why) in cases {
        let light = Light {
            form,
            radiance: Vec3::ONE,
            seen_by_camera: true,
        };
        let refusal = light.check().expect_err(why).to_string();
        assert!(refusal.contains(why), "{form:?}: {refusal}");
    }
}
