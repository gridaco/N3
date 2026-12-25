//! Skies with pictures, asked directly on the card.

use glam::{DMat3, uvec2};

use super::*;
use crate::scene::light::known::KnownDome;

/// Matches `Question` in the shader below.
#[derive(Debug, Clone, Copy, Default, bytemuck::Pod, bytemuck::Zeroable)]
#[repr(C)]
struct Question {
    direction: Vec3,
    /// Whether light from behind counts for the surface.
    is_open: u32,
    /// Where a surface faces.
    facing: Vec3,
    /// Whether it is no surface but a place in a cloud.
    is_in_cloud: u32,
    /// For a direction of the sky, and for one that the surface chooses.
    u: Vec2,
    own: Vec2,
}

/// Matches `Answer` in the shader below.
#[derive(Debug, Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
#[repr(C)]
struct Answer {
    /// What there is to see in the direction of the question.
    color: Vec3,
    /// Of the whole sky.
    mean: f32,
    /// A direction of the sky, chosen for the surface.
    direction: Vec3,
    density: f32,
    /// The light from there on the surface, as far as the renderer trusts it.
    from_sky: Vec3,
    density_again: f32,
    /// The same for the direction that the surface chooses.
    from_surface: Vec3,
    padding: u32,
}

/// The surface is white and matte. If it is open, it is a sheet that sends half of the light
/// through. A cloud is white and sends light everywhere alike.
const QUESTION: &str = "
struct Question { direction: vec3f, is_open: u32, facing: vec3f, is_in_cloud: u32, u: vec2f, own: vec2f }
struct Answer {
    color: vec3f, mean: f32, direction: vec3f, density: f32,
    from_sky: vec3f, density_again: f32, from_surface: vec3f, padding: u32,
}

// How much of the light from a direction goes on, times PI. It is also how likely the surface
// chooses this direction itself.
fn cosine_for(q: Question, direction: vec3f) -> f32 {
    if q.is_in_cloud == 1u {
        return 0.25;
    }
    let cosine = dot(q.facing, direction);
    return select(max(cosine, 0.0), 0.5 * abs(cosine), q.is_open == 1u);
}

fn answer(q: Question) -> Answer {
    let light = surroundings.lights[0];
    let receiver = Receiver(vec3f(1.0, 2.0, 3.0), q.facing, q.is_open == 1u, q.is_in_cloud == 1u);
    var answer: Answer;
    answer.color = radiance_against(light, q.direction);
    answer.mean = mean_of_dome(light);

    let towards = point_on_light(light, receiver, q.u);
    answer.direction = towards.direction;
    answer.density = towards.density;
    if towards.density > 0.0 {
        let cosine = cosine_for(q, towards.direction);
        let trusted = trust_in(light, towards.density, cosine / PI);
        answer.from_sky = trusted * cosine * radiance_against(light, towards.direction) / towards.density;
        answer.density_again = light_density(light, receiver, towards.direction, towards.distance);
    }

    var side = q.facing;
    var u = q.own;
    if q.is_open == 1u {
        side = select(-side, side, u.x < 0.5);
        u.x = fract(2.0 * u.x);
    }
    var direction = on_matte_hemisphere(u, side);
    if q.is_in_cloud == 1u {
        let height = 1.0 - 2.0 * u.x;
        let flat = sqrt(1.0 - height * height);
        direction = vec3f(flat * cos(2.0 * PI * u.y), height, flat * sin(2.0 * PI * u.y));
    }
    let cosine = cosine_for(q, direction);
    if cosine > 0.0 {
        let trusted = trust_in(light, cosine / PI, light_density(light, receiver, direction, FARTHEST));
        answer.from_surface = trusted * PI * radiance_against(light, direction);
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

fn ask_dome(scene: &mut Scene, questions: impl Iterator<Item = Question>) -> Vec<Answer> {
    let questions: Vec<Question> = questions.collect();
    ask_about(scene, QUESTION, &questions)
}

/// What there is to see in a direction.
fn sight(direction: Vec3) -> Question {
    Question {
        direction,
        facing: Vec3::Y,
        ..Default::default()
    }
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
    let answers = ask_dome(&mut scene, cases.iter().map(|case| sight(case.0)));
    for ((direction, right), answer) in cases.into_iter().zip(answers) {
        assert!(
            answer.color.abs_diff_eq(right, 1e-5),
            "{direction}: {} instead of {right}",
            answer.color
        );
    }
    // Right at the poles all columns meet, and each is as good as any other.
    let poles = [(Vec3::Y, 0.0), (Vec3::NEG_Y, 2.0)];
    let answers = ask_dome(&mut scene, poles.iter().map(|pole| sight(pole.0)));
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
            let questions = directions.iter().copied().map(sight);
            let answers = ask_dome(&mut scene_under(&dome), questions);
            for (direction, answer) in directions.into_iter().zip(answers) {
                let right = dome.color(direction.as_dvec3());
                let off = (answer.color.as_dvec3() - right).abs().max_element();
                assert!(off < 1e-4, "{size}, {direction}: off by {off}");
            }
        }
    }
}

/// Numbers that are spread evenly, but in no grid, because its steps would not fit the cells of
/// the sun. After Roberts, "The Unreasonable Effectiveness of Quasirandom Sequences" (2018), in
/// four dimensions.
fn spread(i: u32) -> (Vec2, Vec2) {
    // This to the power of five is itself plus one.
    const STEP: f64 = 1.167_303_978_261_418_7;
    let along =
        |power: i32| ((0.5 + f64::from(i) * STEP.powi(-power)).fract() as f32).min(ALMOST_ONE);
    (vec2(along(1), along(2)), vec2(along(3), along(4)))
}

/// Surfaces and places in clouds find all light of a sky with one direction of the sky and one of
/// their own. Bright directions are chosen so much more often that no answer is far from the
/// others.
#[test]
fn surfaces_find_the_light_of_a_sky() {
    let sunny = |size| KnownDome::sunny(size, vec3(2e4, 1e4, 5e3));
    let colorful = KnownDome::colorful;
    let half_black = |x: u32, _| Vec3::splat(f32::from(u8::from(x < 32)));
    // How much single answers may differ, squared. If all directions were equally likely, the sun
    // alone would make it 1000. Most when a surface gets its light only from along the horizon,
    // where a part of the sky is above it on one side and below it on the other.
    let (even, with_sun) = (0.02, 0.5);
    let cases = [
        (
            "one color",
            even,
            KnownDome::new(uvec2(1, 1), |_, _| Vec3::ONE),
        ),
        ("a small picture", even, colorful(uvec2(16, 8))),
        ("an odd one", even, colorful(uvec2(5, 9))),
        ("a wide one", even, colorful(uvec2(90, 7))),
        ("a sun", with_sun, sunny(uvec2(64, 32))),
        ("no power of two", with_sun, sunny(uvec2(300, 150))),
        ("more pixels than cells", with_sun, sunny(uvec2(3000, 1500))),
        (
            "half of it black",
            0.5,
            KnownDome::new(uvec2(64, 32), half_black),
        ),
    ];
    let faces = |facing: Vec3, is_open: bool| Question {
        facing,
        is_open: is_open.into(),
        ..Default::default()
    };
    let surfaces = [
        faces(Vec3::Y, false),
        faces(vec3(0.3, -0.2, 0.9).normalize(), false),
        faces(vec3(-0.6, 0.5, -0.3).normalize(), false),
        faces(Vec3::NEG_X, true),
        Question {
            is_in_cloud: 1,
            ..Default::default()
        },
    ];
    const COUNT: u32 = 1 << 15;
    for (name, limit, dome) in cases {
        let dome = dome.turned(2.0);
        let questions = surfaces.iter().flat_map(|&surface| {
            (0..COUNT).map(move |i| {
                let (u, own) = spread(i);
                Question { u, own, ..surface }
            })
        });
        let answers = ask_dome(&mut scene_under(&dome), questions);
        // Only for a rough idea of how much it gives compared to other lights.
        let all = dome.sum(|_| 1.0).element_sum();
        let mean = f64::from(answers[0].mean) * 12.0 * PI / all;
        assert!((0.9..1.15).contains(&mean), "{name}: {mean} of its mean");

        for (surface, answers) in surfaces.iter().zip(answers.chunks(COUNT as usize)) {
            let facing = surface.facing;
            let (is_open, is_in_cloud) = (surface.is_open == 1, surface.is_in_cloud == 1);
            let name = if is_in_cloud {
                format!("{name} on a cloud")
            } else {
                format!("{name} on a surface facing {facing}")
            };
            let (mut sum, mut squares, mut behind) = (DVec3::ZERO, 0.0, 0);
            for answer in answers {
                let light = (answer.from_sky + answer.from_surface).as_dvec3();
                sum += light / f64::from(COUNT);
                squares += light.element_sum().powi(2) / f64::from(COUNT);
                if answer.density > 0.0 {
                    let length = answer.direction.length();
                    assert!((length - 1.0).abs() < 1e-5, "{name}: {answer:?}");
                    behind += u32::from(!is_open && answer.direction.dot(facing) < 0.0);
                }
            }
            let right = dome.sum(|direction| {
                let cosine = direction.dot(facing.as_dvec3());
                match (is_open, is_in_cloud) {
                    (_, true) => 0.25,
                    (true, _) => 0.5 * cosine.abs(),
                    _ => cosine.max(0.0),
                }
            });
            let off = (sum / right - 1.0).abs().max_element();
            assert!(off < 5e-3, "{name}: {sum} instead of {right}");
            let spread = squares / sum.element_sum().powi(2) - 1.0;
            assert!(spread < limit, "{name}: {spread}");
            // Only from parts of the sky that are on the horizon. That can be where the sun is.
            let most = if limit == even {
                COUNT / 100
            } else {
                COUNT / 2
            };
            assert!(behind < most, "{name}: {behind} behind it");
            let again = |answer: &&Answer| {
                let off = (answer.density_again / answer.density - 1.0).abs();
                answer.density > 0.0 && off > 1e-3
            };
            // Right between two cells, rounding decides which of them it is.
            let differ = answers.iter().filter(again).count();
            assert!(differ < 10, "{name}: {differ} have two densities");
        }
    }
}

#[test]
fn a_black_sky_gives_no_light() {
    for color in [Vec3::ZERO, Vec3::NEG_ONE, Vec3::NAN, Vec3::INFINITY] {
        let dome = KnownDome::new(uvec2(4, 2), |_, _| color);
        let questions = (0..16).map(|i| Question {
            u: vec2(i as f32 / 16.0, 0.5),
            ..sight(Vec3::X)
        });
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
        let answers = ask_dome(scene, [sight(Vec3::Y)].into_iter());
        (answers[0].color, answers[0].density > 0.0)
    };
    assert_eq!(sees(&mut scene), (Vec3::X, true));
    let textures = scene.textures.len();
    assert_eq!(textures, 3, "the picture, and what to choose of it");

    // Turning it or making it brighter does not need other tables.
    let chances = |scene: &Scene| scene.lights.get(id.0).unwrap().sky_tables.unwrap().chances;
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
    assert_eq!(scene.textures.len(), 3, "the old tables are gone");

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
