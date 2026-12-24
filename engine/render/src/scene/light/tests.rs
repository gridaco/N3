use glam::{Vec2, dvec3, vec2, vec3};

use super::known::{arriving, outline, solid_angle};
use super::*;
use crate::gpu::testing::{ask, test_gpu};
use crate::scene::{Key, tables::LightRow};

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
    let crossed = cross_light(q.light, q.position, towards.direction);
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
    let shader = [include_str!("../../shaders/lights.wgsl"), QUESTION];
    ask(&test_gpu(), &shader, &[], |_| {}, &questions)
}

fn rectangle(center: DVec3, right: Vec3, up: Vec3) -> LightForm {
    LightForm::Rectangle { center, right, up }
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
    ];
    for (name, form, point) in cases {
        let answers = directions_to(form, point, 64);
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
        let outline = outline(&form, point);
        let right = solid_angle(&outline);
        let off = (covered / right - 1.0).abs();
        assert!(off < 1e-3, "{name}: covers {covered} instead of {right}");
        let right = arriving(&outline);
        let off = arrived.distance(right) / right.length();
        assert!(off < 1e-3, "{name}: {arrived} arrives instead of {right}");
    }
}

#[test]
fn a_light_gives_nothing_behind_it() {
    let form = rectangle(dvec3(0.0, 1.0, 0.0), Vec3::Z, Vec3::X);
    let answers = directions_to(form, dvec3(0.0, 2.0, 0.0), 1);
    assert_eq!(answers[0].density, 0.0);
}
