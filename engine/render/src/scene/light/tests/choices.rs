//! Which lights surfaces choose, asked on the card.

use glam::uvec2;

use super::*;
use crate::scene::light::known::KnownDome;

/// Matches `Question` in the shader below.
#[derive(Debug, Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
#[repr(C)]
struct Question {
    position: Vec3,
    row: u32,
    facing: Vec3,
    is_open: u32,
    u: f32,
    padding: [u32; 3],
}

/// Matches `Answer` in the shader below.
#[derive(Debug, Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
#[repr(C)]
struct Answer {
    /// The light that was chosen by the number of the question.
    chosen: u32,
    chance: f32,
    /// How likely that is when somebody asks afterwards.
    chance_again: f32,
    /// How likely the light in the question is.
    chance_of_row: f32,
}

const QUESTION: &str = "
struct Question { position: vec3f, row: u32, facing: vec3f, is_open: u32, u: f32, a: u32, b: u32, c: u32 }
struct Answer { chosen: u32, chance: f32, chance_again: f32, chance_of_row: f32 }

fn answer(q: Question) -> Answer {
    let receiver = receiver_from(q.position, packed_receiver(q.facing, q.is_open == 1u));
    let pick = light_by_chance(receiver, q.u);
    return Answer(pick.what, pick.chance, chance_of(pick.what, receiver), chance_of(q.row, receiver));
}

fn chance_of(row: u32, receiver: Receiver) -> f32 {
    var way: WayDown;
    return chance_of_light(receiver, surroundings.lights[row].leaf, &way);
}
";

/// Numbers that look like chance.
pub(super) struct Dice(pub u32);

impl Dice {
    pub fn between(&mut self, low: f32, high: f32) -> f32 {
        self.0 = self.0.wrapping_mul(747_796_405).wrapping_add(2_891_336_453);
        let mixed = (self.0 ^ self.0 >> 15).wrapping_mul(0x2c1b_3c6d);
        low + (high - low) * ((mixed ^ mixed >> 12) >> 8) as f32 / (1 << 24) as f32
    }

    pub fn within(&mut self, low: Vec3, high: Vec3) -> Vec3 {
        Vec3::from_array([0, 1, 2].map(|i| self.between(low[i], high[i])))
    }

    pub fn direction(&mut self) -> Vec3 {
        loop {
            let direction = self.within(Vec3::NEG_ONE, Vec3::ONE);
            if (0.1..1.0).contains(&direction.length()) {
                return direction.normalize();
            }
        }
    }
}

pub(super) const ROOM: (Vec3, Vec3) = (vec3(-10.0, 0.0, -10.0), vec3(10.0, 4.0, 10.0));

/// Lamps of every form, large and small, bright and dim, with and without a beam. Some are
/// switched off.
pub(super) fn some_lamp(dice: &mut Dice, i: u32) -> Light {
    let center = dice.within(ROOM.0, ROOM.1).as_dvec3();
    let mut size = || 10f32.powf(dice.between(-2.0, 0.2));
    let (width, height) = (size(), size());
    let right = dice.direction();
    let up = right.any_orthonormal_vector();
    let form = match i % 4 {
        0 => rectangle(center, width * right, height * up),
        1 => disk(center, width * right, height * up),
        2 => ball(center, 0.5 * width),
        _ => tube(center, width * right, 0.1 * height),
    };
    let beam = Beam {
        axis: dice.direction(),
        cone: dice.between(0.1, PI as f32),
        softness: dice.between(0.0, 1.0),
        focus: 0.0,
        focus_tint: Vec3::ZERO,
    };
    let brightness = 10f32.powf(dice.between(-1.0, 2.0));
    Light {
        form,
        radiance: if i % 17 == 5 {
            Vec3::ZERO
        } else {
            brightness * dice.within(Vec3::splat(0.2), Vec3::ONE)
        },
        beam: i.is_multiple_of(3).then_some(beam),
        seen_by_camera: true,
    }
}

/// A place on a surface, and whether light can come through from behind.
#[derive(Debug, Clone, Copy)]
struct Place {
    position: DVec3,
    facing: Vec3,
    is_open: bool,
}

/// What a light gives to a place, as the mean of its colors.
fn given(light: &Light, place: &Place) -> f64 {
    let facing = place.facing.as_dvec3();
    let sides = if place.is_open {
        &[1.0, -1.0][..]
    } else {
        &[1.0]
    };
    let spots = spots(&light.form, 10);
    let mut sum = DVec3::ZERO;
    for spot in &spots {
        let travels = place.position - spot.place;
        let color = light.beam.map_or(DVec3::ONE, |beam| shaped(&beam, travels));
        let arrives: f64 = (sides.iter())
            .map(|side| spot.gives(place.position, *side * facing))
            .sum();
        sum += arrives * color;
    }
    (sum * light.radiance.as_dvec3()).element_sum() / 3.0
}

fn rows(scene: &Scene) -> Vec<Light> {
    let lights = scene.lights.iter();
    lights.map(|(_, stored)| stored.light).collect()
}

/// The chances of all lights at a place, after checking that they are what they say.
fn chances_at(scene: &mut Scene, place: &Place) -> Vec<f64> {
    let count = rows(scene).len();
    let asked = (4 * count).max(4096);
    let questions: Vec<Question> = (0..asked)
        .map(|i| Question {
            position: place.position.as_vec3(),
            row: (i % count) as u32,
            facing: place.facing,
            is_open: place.is_open.into(),
            u: (i as f32 + 0.5) / asked as f32,
            padding: [0; 3],
        })
        .collect();
    let answers: Vec<Answer> = ask_about(scene, QUESTION, &questions);
    let chances: Vec<f64> = (answers[..count].iter())
        .map(|answer| answer.chance_of_row.into())
        .collect();
    let mut times = vec![0; count];
    // Sometimes a branch seems to give light and nothing on it does.
    for answer in answers.iter().filter(|answer| answer.chance > 0.0) {
        let off = (answer.chance_again - answer.chance).abs();
        assert!(off <= 1e-5 * answer.chance, "{place:?}: {answer:?}");
        times[answer.chosen as usize] += 1;
    }
    let sum: f64 = chances.iter().sum();
    assert!(sum < 1.0 + 1e-4, "{place:?}: {sum} altogether");
    for (row, (&chance, times)) in chances.iter().zip(times).enumerate() {
        let expected = chance * asked as f64;
        // Every light has one stretch of the numbers between 0 and 1.
        assert!(
            (f64::from(times) - expected).abs() < 2.0,
            "{place:?}: light {row} was chosen {times} times instead of {expected}"
        );
    }
    chances
}

/// How much a guess at the light varies that asks one of all lights, and that also sees those
/// which one ray happens to cross. Every light that gives something must have a chance.
fn noise_at(place: &Place, lights: &[Light], chances: &[f64]) -> Option<f64> {
    let given: Vec<f64> = lights.iter().map(|light| given(light, place)).collect();
    let all: f64 = given.iter().sum();
    if all <= 0.0 {
        return None;
    }
    let mut squares = 0.0;
    for (row, (given, chance)) in given.iter().zip(chances).enumerate() {
        if *given > 1e-5 * all {
            assert!(
                *chance > 0.0,
                "{place:?} never asks {:?}, which gives {} of all light",
                lights[row],
                given / all
            );
            let radiance = lights[row].radiance.as_dvec3().element_sum() / 3.0;
            let crossed = given / (PI * radiance);
            squares += given * given / (chance + crossed);
        }
    }
    Some(squares / (all * all) - 1.0)
}

fn places(lights: &[Light], count: u32) -> Vec<Place> {
    let mut dice = Dice(99);
    (0..count)
        .map(|i| {
            let mut position = dice.within(ROOM.0, ROOM.1).as_dvec3();
            let mut facing = dice.direction();
            if i % 4 == 0 {
                (position.y, facing) = (0.0, Vec3::Y);
            }
            // In the middle of a lamp.
            if i % 4 == 1 {
                let spots = spots(&lights[i as usize].form, 3);
                position = spots[4].place;
            }
            Place {
                position,
                facing,
                is_open: i % 3 == 0,
            }
        })
        .collect()
}

/// The tree cannot see the walls of a room. So it never bets on the sun alone, nor on the lamps.
#[test]
fn lamps_suns_and_skies_all_get_a_fair_share() {
    let mut scene = empty_scene();
    let dome = KnownDome::sunny(uvec2(16, 8), Vec3::splat(100.0));
    let sky = dome.light(&mut scene);
    let glare = Light {
        form: sun(Vec3::NEG_Y, 0.5),
        radiance: Vec3::splat(1e9),
        ..sky
    };
    let lamp = |x: f64| Light {
        form: ball(dvec3(x, 2.0, 0.0), 0.05),
        radiance: Vec3::ONE,
        ..sky
    };
    for light in [glare, lamp(0.0), sky, lamp(1.0)] {
        scene.add_light(light).unwrap();
    }
    let mut place = Place {
        position: DVec3::ZERO,
        facing: Vec3::Y,
        is_open: false,
    };
    let above = chances_at(&mut scene, &place);
    assert!(above[0] > 0.6, "the sun is much brighter: {above:?}");
    assert!(above[2] > 0.16, "the sky counts as well: {above:?}");
    assert!(above[1] + above[3] > 0.16, "and so do lamps: {above:?}");
    // From a ceiling, only the lower half of the sky is seen. It is not worth asking for less.
    place.facing = Vec3::NEG_Y;
    let below = chances_at(&mut scene, &place);
    assert_eq!(below, [0.0, 0.0, 1.0, 0.0]);
}

#[test]
fn bright_and_close_lights_are_chosen_more_often() {
    let mut dice = Dice(1);
    let mut scene = empty_scene();
    let mut names: Vec<_> = (0..300)
        .map(|i| scene.add_light(some_lamp(&mut dice, i)).unwrap())
        .collect();
    for round in 0..3 {
        let lights = rows(&scene);
        let places = places(&lights, 60);
        let (mut noise, mut even, mut found) = (vec![], vec![], 0.0);
        for place in &places {
            let chances = chances_at(&mut scene, place);
            let all_alike = vec![1.0 / chances.len() as f64; chances.len()];
            noise.extend(noise_at(place, &lights, &chances));
            even.extend(noise_at(place, &lights, &all_alike));
            found += chances.iter().sum::<f64>() / places.len() as f64;
        }
        // In a few places, most of all in the middle of a lamp, boxes say little about what is in
        // them. That is what the sum is about.
        let [middle, middle_of_even] = [&mut noise, &mut even].map(|all| {
            all.sort_by(f64::total_cmp);
            all[all.len() / 2]
        });
        assert!(
            middle < 0.1 * middle_of_even,
            "round {round}: {middle} instead of {middle_of_even}"
        );
        let [sum, sum_of_even] = [noise, even].map(|all| all.iter().sum::<f64>());
        assert!(
            sum < 0.2 * sum_of_even,
            "round {round}: {sum} instead of {sum_of_even}"
        );
        assert!(found > 0.8, "only {found} of all choices find a light");
        // Some leave, some move, and some are switched off or on.
        for (i, name) in (0..100).zip(&mut names) {
            let lamp = some_lamp(&mut dice, i);
            if i.is_multiple_of(3) {
                scene.remove_light(*name).unwrap();
                *name = scene.add_light(lamp).unwrap();
            } else {
                scene.set_light(*name, lamp).unwrap();
            }
        }
        scene.remove_light(names.pop().unwrap()).unwrap();
    }
}
