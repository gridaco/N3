use std::f64::consts::{PI, TAU};

use bytemuck::{AnyBitPattern, NoUninit};
use glam::{Vec2, dvec3, vec2, vec3};

use super::known::{arriving, outline, received, shaped, solid_angle, spots};
use super::*;
use crate::gpu::testing::{LONELY_WORK_SHADER, ask, test_gpu};
use crate::scene::{
    Common, Demands, ENABLE_TEXTURES, Key, Kind, LOOK_SHADER, SURFACE_SHADER, Scene, TABLES_SHADER,
    tables::LightRow,
};
use crate::trace::{RAY_SHADER, Search};
use crate::{RaySearch, Texture};

mod choices;
mod crossings;
mod domes;
mod glow;

fn empty_scene() -> Scene {
    let gpu = test_gpu();
    let search = Search::new(&gpu, RaySearch::Software);
    Scene::new(&gpu, &search, &Common::new(&gpu).unwrap())
}

/// Asks a shader that can use everything there is about lights.
fn ask_about<Q: NoUninit, A: AnyBitPattern>(
    scene: &mut Scene,
    question: &str,
    questions: &[Q],
) -> Vec<A> {
    let ready = Demands {
        glow: Kind::ALL.into_iter().collect(),
        ..Default::default()
    };
    let bound = scene.bind(DVec3::ZERO, ready).unwrap();
    let shader = [
        ENABLE_TEXTURES,
        RAY_SHADER,
        LONELY_WORK_SHADER,
        include_str!("../../shaders/sampling.wgsl"),
        TABLES_SHADER,
        SURFACE_SHADER,
        LOOK_SHADER,
        SHADER,
        question,
    ];
    let groups = [None, Some((&scene.common.layout, &bound.tables)), None];
    ask(&scene.gpu, &shader, groups, |_| {}, questions)
}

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
    let receiver = Receiver(q.position, vec3f(0.0, 1.0, 0.0), false, false);
    let towards = point_on_light(q.light, receiver, q.u);
    let crossed = cross_light(q.light, Ray(q.position, 0.0, towards.direction, 3e38));
    let again = light_density(q.light, receiver, towards.direction, crossed);
    return Answer(towards.direction, towards.distance, towards.density, again, crossed, 0u);
}
";

/// The directions that `side` times `side` evenly spread numbers lead to, from each of the points.
fn directions_to(form: LightForm, points: &[DVec3], side: u32) -> Vec<Vec<Answer>> {
    let light = Light {
        form,
        radiance: Vec3::ONE,
        beam: None,
        seen_by_camera: true,
    };
    light.check().unwrap();
    // Any name will do here.
    let name = Key {
        index: 0,
        serial: 1,
    };
    let each = side * side;
    let from = |&point: &DVec3| {
        (0..each).map(move |i| Question {
            light: LightRow::new(name, &light, None, point),
            position: Vec3::ZERO,
            padding: 0,
            u: vec2((i % side) as f32 + 0.5, (i / side) as f32 + 0.5) / side as f32,
            padding_too: Vec2::ZERO,
        })
    };
    let questions: Vec<Question> = points.iter().flat_map(from).collect();
    let answers = ask_about(&mut empty_scene(), QUESTION, &questions);
    answers.chunks(each as usize).map(<[_]>::to_vec).collect()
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
            "a line",
            rectangle(dvec3(0.0, 1.0, 0.0), 1e-5 * Vec3::Z, 2.0 * Vec3::X),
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
            "a point",
            ball(dvec3(0.5, 0.2, 3.0), 1e-5),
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
            "a tube like a line",
            tube(dvec3(0.0, 1.0, 0.0), 2.0 * Vec3::X, 1e-5),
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
        let answers = directions_to(form, &[point], 128).remove(0);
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
        for answer in directions_to(form, &[point], 4).concat() {
            assert_eq!(answer.density, 0.0, "{form:?}");
        }
    }
}

#[test]
fn what_has_no_size_is_refused() {
    let some = Key {
        index: 0,
        serial: 1,
    };
    let dome = |to_world| LightForm::Dome {
        picture: TextureId(some),
        to_world,
    };
    let center = dvec3(0.0, 1.0, 0.0);
    let not_a_number = dvec3(0.0, f64::NAN, 0.0);
    let cases = [
        (rectangle(center, Vec3::X, Vec3::ZERO), "no length"),
        (disk(center, Vec3::X, vec3(0.1, 1.0, 0.0)), "right angle"),
        (rectangle(not_a_number, Vec3::X, Vec3::Y), "not finite"),
        (ball(center, 0.0), "radius of a ball"),
        (ball(center, f32::NAN), "radius of a ball"),
        (ball(not_a_number, 1.0), "not finite"),
        (ball(1e13 * DVec3::X, 1.0), "too large"),
        (tube(center, Vec3::ZERO, 0.1), "length of a tube"),
        (tube(center, Vec3::X, -0.1), "radius of a tube"),
        (tube(center, Vec3::X, f32::INFINITY), "radius of a tube"),
        // Its square is too large for the card.
        (ball(center, 1e25), "radius of a ball"),
        (sun(Vec3::ZERO, 1.0), "length of a sun's direction"),
        (sun(Vec3::Y, 0.0), "angle of a sun"),
        (sun(Vec3::Y, 361.0), "angle of a sun"),
        (dome(Mat3::ZERO), "transform of a dome"),
        (dome(Mat3::NAN), "transform of a dome"),
        (
            dome(Mat3::from_cols(Vec3::X, vec3(0.1, 1.0, 0.0), Vec3::Z)),
            "transform of a dome",
        ),
    ];
    for (form, why) in cases {
        let light = Light {
            form,
            radiance: Vec3::ONE,
            beam: None,
            seen_by_camera: true,
        };
        let refusal = light.check().expect_err(why).to_string();
        assert!(refusal.contains(why), "{form:?}: {refusal}");
    }
}

#[test]
fn a_beam_needs_sound_numbers() {
    let sound = Beam {
        axis: Vec3::NEG_Y,
        cone: PI as f32,
        softness: 1.0,
        focus: 0.0,
        focus_tint: Vec3::ZERO,
    };
    let refusal = |beam| {
        let light = Light {
            form: ball(DVec3::ZERO, 1.0),
            radiance: Vec3::ONE,
            beam: Some(beam),
            seen_by_camera: true,
        };
        light.check().err().map(|error| error.to_string())
    };
    assert_eq!(refusal(sound), None);
    let cases = [
        (
            Beam {
                axis: Vec3::ZERO,
                ..sound
            },
            "axis",
        ),
        (Beam { cone: 3.2, ..sound }, "cone"),
        (
            Beam {
                softness: -0.1,
                ..sound
            },
            "softness",
        ),
        (
            Beam {
                focus: f32::NAN,
                ..sound
            },
            "focus",
        ),
        (
            Beam {
                focus_tint: Vec3::NAN,
                ..sound
            },
            "colors",
        ),
    ];
    for (beam, why) in cases {
        let refusal = refusal(beam).expect(why);
        assert!(refusal.contains(why), "{refusal}");
    }
}

/// Matches `Question` in the shader below.
#[derive(Debug, Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
#[repr(C)]
struct Sight {
    light: LightRow,
    direction: Vec3,
    padding: u32,
}

const SIGHT: &str = "
struct Question { light: Light, direction: vec3f, padding: u32 }
alias Answer = vec4f;

fn answer(q: Question) -> Answer {
    return vec4f(radiance_against(q.light, q.direction), 0.0);
}
";

/// From every side, a beam is as bright as USD's formulas say.
#[test]
fn a_beam_follows_the_rules() {
    let axis = vec3(2.0, -3.0, 0.5);
    let even = Beam {
        axis,
        cone: PI as f32,
        softness: 0.0,
        focus: 0.0,
        focus_tint: Vec3::ZERO,
    };
    let beams = [
        ("no limits", even),
        (
            "half of all directions",
            Beam {
                cone: 0.5 * PI as f32,
                ..even
            },
        ),
        ("a sharp cone", Beam { cone: 0.4, ..even }),
        (
            "a cone with a soft edge",
            Beam {
                cone: 0.7,
                softness: 0.3,
                ..even
            },
        ),
        (
            "a cone that fades all over",
            Beam {
                cone: 2.5,
                softness: 1.0,
                ..even
            },
        ),
        ("a focus", Beam { focus: 4.0, ..even }),
        (
            "a tight focus in color",
            Beam {
                focus: 60.0,
                focus_tint: vec3(0.1, 0.7, 1.5),
                ..even
            },
        ),
        (
            "all together",
            Beam {
                axis,
                cone: 1.2,
                softness: 0.5,
                focus: 1.5,
                focus_tint: vec3(0.3, 0.0, 1.0),
            },
        ),
    ];
    let (right, up) = axis.normalize().any_orthonormal_pair();
    // Around the axis, denser close to it, and with lengths other than one.
    let travels: Vec<Vec3> = (0..=256)
        .flat_map(|i| (0..5).map(move |k| (i, k)))
        .map(|(i, k)| {
            let off = PI as f32 * (i as f32 / 256.0).powi(2);
            let around = Vec2::from_angle(k as f32 * 1.3);
            let aside = around.x * right + around.y * up;
            (0.5 + k as f32) * (off.cos() * axis.normalize() + off.sin() * aside)
        })
        .collect();
    let radiance = vec3(2.0, 1.0, 0.5);
    for (name, beam) in beams {
        let light = Light {
            form: ball(DVec3::ZERO, 1.0),
            radiance,
            beam: Some(beam),
            seen_by_camera: true,
        };
        let key = Key {
            index: 0,
            serial: 1,
        };
        let row = LightRow::new(key, &light, None, DVec3::ZERO);
        let questions: Vec<Sight> = travels
            .iter()
            .map(|&direction| Sight {
                light: row,
                direction: -direction,
                padding: 0,
            })
            .collect();
        let answers: Vec<[f32; 4]> = ask_about(&mut empty_scene(), SIGHT, &questions);
        let mut bright = 0;
        for (travels, [r, g, b, _]) in travels.iter().zip(answers) {
            let travels = travels.as_dvec3();
            let right = radiance.as_dvec3() * shaped(&beam, travels);
            // Right at a sharp edge, rounding decides.
            let off_axis = travels.angle_between(axis.as_dvec3());
            if beam.softness == 0.0 && (off_axis - f64::from(beam.cone)).abs() < 1e-5 {
                continue;
            }
            let off = vec3(r, g, b).as_dvec3().distance(right);
            // A high power multiplies the rounding of single precision.
            assert!(off < 5e-5, "{name}: {off} off at {off_axis} from the axis");
            bright += usize::from(right.length() > 0.1);
        }
        assert!(
            bright > 50,
            "{name}: only {bright} directions say something"
        );
    }
}

/// A lamp that is seen from the side covers next to nothing. When rounding makes more of that, its
/// density is far too small, and the little light that comes from there far too bright.
#[test]
fn rectangles_are_as_large_as_they_look_from_everywhere() {
    let up_to = |x: f64, y: f64, height: f64| {
        let distance = (x * x + y * y + height * height).sqrt();
        (x * y).atan2(height * distance)
    };
    let mut dice = choices::Dice(9);
    let mut worst = 0.0_f64;
    for size in [1e-3, 0.1, 3.0] {
        for far in [0.6, 2.0, 30.0, 5000.0] {
            // In front of it, and closer and closer to its plane.
            let points: Vec<DVec3> = (0..600)
                .map(|i| {
                    let angle = TAU * f64::from(dice.between(0.0, 1.0));
                    let height = 10_f64.powf(-f64::from(i % 60) / 10.0);
                    size * far * dvec3(angle.cos(), -height, angle.sin())
                })
                .collect();
            let lamp = rectangle(
                DVec3::ZERO,
                size as f32 * Vec3::Z,
                0.7 * size as f32 * Vec3::X,
            );
            for (point, answers) in points.iter().zip(directions_to(lamp, &points, 3)) {
                let (x, y, height) = (point.x.abs(), point.z.abs(), -point.y);
                let (half_x, half_y) = (0.35 * size, 0.5 * size);
                let covered = up_to(x + half_x, y + half_y, height)
                    - up_to(x + half_x, y - half_y, height)
                    - up_to(x - half_x, y + half_y, height)
                    + up_to(x - half_x, y - half_y, height);
                for answer in answers {
                    let area = 0.7 * size * size;
                    let cosine = f64::from(answer.direction.y);
                    let spread = f64::from(answer.distance).powi(2) / (cosine * area);
                    // Either is right. But close to large lamps only the first one has little noise.
                    let mut right = vec![1.0 / covered];
                    if covered < 2e-3 {
                        right.push(spread);
                    }
                    let density = f64::from(answer.density);
                    let off = right.iter().map(|right| (density / right - 1.0).abs());
                    let off = off.fold(f64::INFINITY, f64::min);
                    worst = worst.max(off);
                    assert!(
                        off < 5e-3,
                        "{size} m from {point}: {density} instead of one of {right:?}"
                    );
                }
            }
        }
    }
    println!("at most {worst:.1e} off");
}
