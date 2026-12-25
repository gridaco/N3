//! Which lights rays cross, asked on the card.

use glam::uvec2;

use super::choices::{Dice, ROOM, some_lamp};
use super::*;
use crate::scene::light::known::KnownDome;

/// Matches `Question` in the shader below.
#[derive(Debug, Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
#[repr(C)]
struct Question {
    origin: Vec3,
    reach: f32,
    direction: Vec3,
    /// How many lights there are.
    count: u32,
}

/// What a ray crosses, first by going through the tree and then by asking every light. Matches
/// `Answer` in the shader below.
#[derive(Debug, Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
#[repr(C)]
struct Answer {
    count: [u32; 2],
    /// Depends on which lights they are.
    names: [u32; 2],
    closest: [u32; 2],
    /// How much it matters for a chance whether somebody has asked for other lights before.
    off: f32,
    padding: u32,
}

const QUESTION: &str = "
struct Question { origin: vec3f, reach: f32, direction: vec3f, count: u32 }
struct Answer { count: vec2u, names: vec2u, closest: vec2u, off: f32, padding: u32 }

fn answer(q: Question) -> Answer {
    let ray = Ray(q.origin, 0.0, q.direction, FARTHEST);
    let left = receiver_from(q.origin, packed_receiver(normalize(q.direction), true));
    var all: Answer;
    var way: WayDown;
    var next = next_crossing(ray, q.reach, surroundings.first_light_node);
    while next.row != NO_LIGHT {
        all.count.x++;
        all.names.x += (next.row + 1u) * 2654435761u;
        let leaf = surroundings.lights[next.row].leaf;
        var from_the_start: WayDown;
        let chance = chance_of_light(left, leaf, &way);
        all.off = max(all.off, abs(chance - chance_of_light(left, leaf, &from_the_start)));
        next = next_crossing(ray, q.reach, next.after);
    }
    all.closest = vec2u(light_in_sight(ray, q.reach).row, NO_LIGHT);
    var closest = FARTHEST;
    for (var row = 0u; row < q.count; row++) {
        let light = surroundings.lights[row];
        let distance = cross_light(light, ray);
        if distance < 0.0 || ALMOST_THERE * distance >= q.reach {
            continue;
        }
        all.count.y++;
        all.names.y += (row + 1u) * 2654435761u;
        let is_closer = distance < closest || all.closest.y == NO_LIGHT;
        if light.seen_by_camera == 1u && light.form != DOME && is_closer {
            closest = distance;
            all.closest.y = row;
        }
    }
    return all;
}
";

/// No ray may miss a light, and none may find one that is not there.
#[test]
fn rays_find_all_lights_that_they_cross() {
    let mut dice = Dice(5);
    let mut scene = empty_scene();
    let sky = KnownDome::sunny(uvec2(8, 4), Vec3::ONE).light(&mut scene);
    let suns = [vec3(0.0, -1.0, 0.0), vec3(0.3, -1.0, 0.0), Vec3::X];
    let suns = suns.map(|direction| Light {
        form: sun(direction, 60.0),
        ..some_lamp(&mut dice, 0)
    });
    for light in [sky, suns[0], suns[1], suns[2]] {
        scene.add_light(light).unwrap();
    }
    for i in 0..500 {
        let mut lamp = some_lamp(&mut dice, i);
        lamp.seen_by_camera = i % 7 != 0;
        if let LightForm::Ball { radius, .. } = &mut lamp.form {
            *radius += (i % 5) as f32;
        }
        scene.add_light(lamp).unwrap();
    }
    let centers: Vec<Vec3> = (scene.lights.iter())
        .filter_map(|(_, stored)| match stored.light.form {
            LightForm::Rectangle { center, .. }
            | LightForm::Disk { center, .. }
            | LightForm::Ball { center, .. }
            | LightForm::Tube { center, .. } => Some(center.as_vec3()),
            LightForm::Sun { .. } | LightForm::Dome { .. } => None,
        })
        .collect();
    let questions: Vec<Question> = (0..20_000)
        .map(|i| {
            let lamp = |i: usize| centers[i % centers.len()];
            let origin = match i % 3 {
                0 => lamp(i),
                _ => dice.within(ROOM.0, ROOM.1),
            };
            // Any length will do.
            let direction = match i % 5 {
                0 => Vec3::AXES[i / 5 % 3],
                1 => -Vec3::AXES[i / 5 % 3],
                2 => 3.0 * dice.direction(),
                _ => lamp(i / 5) + 0.01 * dice.direction() - origin,
            };
            let is_endless = i % 4 == 0;
            Question {
                origin,
                reach: if is_endless {
                    f32::MAX
                } else {
                    10f32.powf(dice.between(-2.0, 1.0))
                },
                direction,
                count: scene.lights.len() as u32,
            }
        })
        .collect();
    let answers: Vec<Answer> = ask_about(&mut scene, QUESTION, &questions);
    let mut most = 0;
    for (question, answer) in questions.iter().zip(&answers) {
        let Answer {
            count,
            names,
            closest,
            off,
            ..
        } = answer;
        let all_found = count[0] == count[1] && names[0] == names[1] && closest[0] == closest[1];
        assert!(all_found && *off < 1e-7, "{question:?}: {answer:?}");
        most = most.max(count[0]);
    }
    assert!(most > 10, "no ray crosses more than {most} lights");
}
