//! Skies with pictures, asked directly on the card.

use glam::{DMat3, dvec2, uvec2};

use super::*;
use crate::scene::light::known::KnownDome;

/// Matches `Question` in the shader below.
#[derive(Debug, Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
#[repr(C)]
struct Question {
    direction: Vec3,
    padding: u32,
    u: Vec2,
    padding_too: Vec2,
}

/// Matches `Answer` in the shader below.
#[derive(Debug, Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
#[repr(C)]
struct Answer {
    /// What there is to see in the direction of the question.
    color: Vec3,
    /// Of the whole sky.
    mean: f32,
    /// A direction chosen by the numbers of the question, and what there is to see.
    direction: Vec3,
    density: f32,
    chosen: Vec3,
    density_again: f32,
}

const QUESTION: &str = "
struct Question { direction: vec3f, padding: u32, u: vec2f, padding_too: vec2f }
struct Answer { color: vec3f, mean: f32, direction: vec3f, density: f32, chosen: vec3f, density_again: f32 }

fn answer(q: Question) -> Answer {
    let light = surroundings.lights[0];
    let towards = point_on_light(light, vec3f(1.0, 2.0, 3.0), q.u);
    var answer: Answer;
    answer.color = radiance_against(light, q.direction);
    answer.mean = mean_of_dome(light);
    answer.direction = towards.direction;
    answer.density = towards.density;
    if towards.density > 0.0 {
        answer.chosen = radiance_against(light, towards.direction);
        answer.density_again = light_density(light, vec3f(0.0), towards.direction, towards.distance);
    }
    return answer;
}
";

/// A scene with nothing but this sky.
fn scene_under(dome: &KnownDome) -> Scene {
    let mut scene = empty_scene();
    // The place in the list of textures should matter.
    KnownDome::colorful(uvec2(2, 1)).light(&mut scene);
    let light = dome.light(&mut scene);
    scene.add_light(light).unwrap();
    scene
}

/// The largest number that the dice can show.
const ALMOST_ONE: f32 = 1.0 - 0.5 * f32::EPSILON;

/// Directions all around, with lengths other than one.
fn all_around(count: u32) -> impl Iterator<Item = Vec3> {
    (0..count).map(move |i| {
        let height = 1.0 - (2.0 * f64::from(i) + 1.0) / f64::from(count);
        let around = f64::from(i) * 2.4;
        let flat = (1.0 - height * height).sqrt();
        let direction = dvec3(flat * around.cos(), height, flat * around.sin());
        ((0.5 + f64::from(i % 5)) * direction).as_vec3()
    })
}

fn ask_dome(scene: &mut Scene, questions: impl Iterator<Item = (Vec3, Vec2)>) -> Vec<Answer> {
    let questions: Vec<Question> = questions
        .map(|(direction, u)| Question {
            direction,
            padding: 0,
            u,
            padding_too: Vec2::ZERO,
        })
        .collect();
    ask_about(scene, QUESTION, &questions)
}

/// USD: straight up is the upper edge of the picture, its middle is at +Z, and the middle of
/// its left half at +X.
#[test]
fn a_sky_is_laid_out_like_a_map() {
    let dome = KnownDome::new(uvec2(4, 3), |x, y| vec3(x as f32, y as f32, 1.0));
    let mut scene = scene_under(&dome);
    let cases = [
        // Exactly in the middle of a pixel, or between two.
        (Vec3::X, vec3(0.5, 1.0, 1.0)),
        (Vec3::Z, vec3(1.5, 1.0, 1.0)),
        (Vec3::NEG_X, vec3(2.5, 1.0, 1.0)),
        // From the last column back to the first one.
        (Vec3::NEG_Z, vec3(1.5, 1.0, 1.0)),
    ];
    let answers = ask_dome(&mut scene, cases.iter().map(|case| (case.0, Vec2::ZERO)));
    for ((direction, right), answer) in cases.into_iter().zip(answers) {
        assert!(
            answer.color.abs_diff_eq(right, 1e-5),
            "{direction}: {} instead of {right}",
            answer.color
        );
    }
    // Right at the poles all columns meet, and each is as good as any other.
    let poles = [(Vec3::Y, 0.0), (Vec3::NEG_Y, 2.0)];
    let answers = ask_dome(&mut scene, poles.iter().map(|pole| (pole.0, Vec2::ZERO)));
    for ((direction, row), answer) in poles.into_iter().zip(answers) {
        assert_eq!(answer.color.y, row, "{direction}");
        assert!((0.0..=3.0).contains(&answer.color.x), "{direction}");
    }
}

#[test]
fn a_sky_looks_like_its_picture_from_all_sides() {
    let mirror = DMat3::from_diagonal(dvec3(-1.0, 1.0, 1.0));
    for (angle, to_world) in [
        (0.0, DMat3::IDENTITY),
        (2.0, DMat3::IDENTITY),
        (2.0, mirror),
    ] {
        for size in [uvec2(1, 1), uvec2(16, 8), uvec2(5, 9)] {
            let dome = KnownDome {
                to_world,
                ..KnownDome::colorful(size)
            };
            let dome = dome.turned(angle);
            let directions: Vec<Vec3> = all_around(5000).collect();
            let questions = directions.iter().map(|&direction| (direction, Vec2::ZERO));
            let answers = ask_dome(&mut scene_under(&dome), questions);
            for (direction, answer) in directions.into_iter().zip(answers) {
                let right = dome.color(direction.as_dvec3());
                let off = (answer.color.as_dvec3() - right).abs().max_element();
                assert!(off < 1e-4, "{size}, {direction}: off by {off}");
            }
        }
    }
}

/// Directions must be spread the way their densities say, and bright ones must be chosen more
/// often.
#[test]
fn bright_parts_of_a_sky_are_chosen_more_often() {
    let sunny = |size| KnownDome::sunny(size, vec3(2e4, 1e4, 5e3));
    let colorful = KnownDome::colorful;
    let half_black = |x: u32, _| Vec3::splat(f32::from(u8::from(x < 32)));
    let cases = [
        ("one color", KnownDome::new(uvec2(1, 1), |_, _| Vec3::ONE)),
        ("a small picture", colorful(uvec2(16, 8))),
        ("an odd one", colorful(uvec2(5, 9))),
        ("a wide one", colorful(uvec2(90, 7))),
        ("a sun", sunny(uvec2(64, 32))),
        ("no power of two", sunny(uvec2(300, 150))),
        ("more pixels than cells", sunny(uvec2(3000, 1500))),
        (
            "half of it black",
            KnownDome::new(uvec2(64, 32), half_black),
        ),
    ];
    for (name, dome) in cases {
        let dome = dome.turned(2.0);
        // Spread evenly, but in no grid, because its steps would not fit the cells of the sun.
        // After Roberts, "The Unreasonable Effectiveness of Quasirandom Sequences" (2018).
        let step = dvec2(0.754_877_666_246_692_8, 0.569_840_290_998_053_2);
        let u = |i: u32| (0.5 + f64::from(i) * step).fract().as_vec2();
        let questions = (0..1 << 17).map(|i| (Vec3::X, u(i).min(Vec2::splat(ALMOST_ONE))));
        let answers = ask_dome(&mut scene_under(&dome), questions);
        let count = answers.len() as f64;
        let (mut covered, mut sum, mut squares) = (0.0, DVec3::ZERO, 0.0);
        for answer in &answers {
            assert!(answer.density > 0.0, "{name}: {answer:?}");
            let length = answer.direction.length();
            assert!((length - 1.0).abs() < 1e-5, "{name}: {answer:?}");
            covered += 1.0 / f64::from(answer.density) / count;
            let light = answer.chosen.as_dvec3() / f64::from(answer.density);
            sum += light / count;
            squares += light.element_sum().powi(2) / count;
        }
        let right = dome.sum(|_| 1.0);
        let off = (sum / right - 1.0).abs().max_element();
        assert!(off < 2e-3, "{name}: {sum} instead of {right}");
        // Only for a rough idea of how much it gives compared to other lights.
        let mean = f64::from(answers[0].mean) * 12.0 * PI / right.element_sum();
        assert!((0.9..1.15).contains(&mean), "{name}: {mean} of its mean");
        // Black parts are never chosen, except where they are blended with others.
        let right = if name == "half of it black" {
            0.51
        } else {
            1.0
        };
        let off = (covered / (4.0 * PI) - right).abs();
        assert!(off < 0.01, "{name}: {covered} covered");
        // How much single answers differ, squared. If all directions were equally likely, the
        // sun alone would make it 1000.
        let spread = squares / sum.element_sum().powi(2) - 1.0;
        assert!(spread < 0.3, "{name}: {spread}");
        let again = |answer: &&Answer| {
            let off = (answer.density_again / answer.density - 1.0).abs();
            off > 1e-3
        };
        // Right between two cells, rounding decides which of them it is.
        let differ = answers.iter().filter(again).count();
        assert!(differ < 20, "{name}: {differ} have two densities");
    }
}

#[test]
fn a_black_sky_gives_no_light() {
    for color in [Vec3::ZERO, Vec3::NEG_ONE, Vec3::NAN, Vec3::INFINITY] {
        let dome = KnownDome::new(uvec2(4, 2), |_, _| color);
        let questions = (0..16).map(|i| (Vec3::X, vec2(i as f32 / 16.0, 0.5)));
        for answer in ask_dome(&mut scene_under(&dome), questions) {
            assert_eq!(answer.density, 0.0, "{color}");
        }
    }
}

/// A dome follows the picture that it shows, and what it needs goes with it.
#[test]
fn a_sky_follows_its_texture() {
    let even = |color| KnownDome::new(uvec2(4, 2), move |_, _| color);
    let mut scene = empty_scene();
    let light = even(Vec3::X).light(&mut scene);
    let LightForm::Dome { picture, .. } = light.form else {
        panic!("it is a dome");
    };
    let id = scene.add_light(light).unwrap();
    let sees = |scene: &mut Scene| {
        let answers = ask_dome(scene, [(Vec3::Y, Vec2::splat(0.5))].into_iter());
        (answers[0].color, answers[0].density > 0.0)
    };
    assert_eq!(sees(&mut scene), (Vec3::X, true));
    assert_eq!(
        scene.textures.len(),
        2,
        "the picture, and what to choose of it"
    );

    // Turning it or making it brighter does not need another table.
    let chances = |scene: &Scene| scene.lights.get(id.0).unwrap().chances;
    let (before, version) = (chances(&scene), scene.version());
    let turned = Light {
        form: LightForm::Dome {
            picture,
            to_world: Mat3::from_rotation_x(1.0),
        },
        radiance: Vec3::splat(2.0),
        ..light
    };
    scene.set_light(id, turned).unwrap();
    assert_eq!(sees(&mut scene), (2.0 * Vec3::X, true));
    assert!(chances(&scene) == before && scene.version() != version);

    let version = scene.version();
    let green = Texture {
        size: uvec2(1, 1),
        format: wgpu::TextureFormat::Rgba8Unorm,
        bytes: &[0, 255, 0, 255],
    };
    scene.set_texture(picture, &green).unwrap();
    assert_ne!(scene.version(), version);
    assert_eq!(sees(&mut scene), (2.0 * Vec3::Y, true));
    assert!(chances(&scene) != before);
    assert_eq!(scene.textures.len(), 2, "the old table is gone");

    let blue = even(Vec3::Z).light(&mut scene);
    scene.set_light(id, blue).unwrap();
    assert_eq!(sees(&mut scene), (Vec3::Z, true));
    scene.remove_texture(picture).unwrap();
    let LightForm::Dome { picture, .. } = blue.form else {
        panic!("it is a dome");
    };
    let refusal = scene.remove_texture(picture).unwrap_err();
    assert_eq!(refusal, SceneError::InUse("texture"));
    scene.remove_light(id).unwrap();
    scene.remove_texture(picture).unwrap();
    assert_eq!(scene.textures.len(), 0);
    let refusal = scene.add_light(blue).unwrap_err();
    assert_eq!(refusal, SceneError::Unknown("texture"));
}
