//! Which triangles of things that glow surfaces choose, and which points on them. Asked on the
//! card.

use glam::DAffine3;

use super::choices::{Dice, ROOM, some_lamp};
use super::*;
use crate::scene::StoredObject;
use crate::scene::light::known::received_from;
use crate::{Material, Object, ObjectId, OpenPbr, Shape, ShapeId};

/// Matches `Question` in the shader below.
#[derive(Debug, Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
#[repr(C)]
struct Question {
    position: Vec3,
    object: u32,
    facing: Vec3,
    triangle: u32,
    u: Vec2,
    is_open: u32,
    padding: u32,
}

/// Matches `Answer` in the shader below.
#[derive(Debug, Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
#[repr(C)]
struct Answer {
    /// What was chosen by the numbers of the question. No object: a lamp, or nothing.
    object: u32,
    triangle: u32,
    chance: f32,
    /// How likely that is when somebody asks afterwards.
    chance_again: f32,
    /// How likely the triangle in the question is.
    chance_of_triangle: f32,
}

const QUESTION: &str = "
struct Question { position: vec3f, object: u32, facing: vec3f, triangle: u32, u: vec2f, is_open: u32, padding: u32 }
struct Answer { object: u32, triangle: u32, chance: f32, chance_again: f32, chance_of_triangle: f32 }

fn answer(q: Question) -> Answer {
    let receiver = receiver_from(q.position, packed_receiver(q.facing, q.is_open == 1u));
    let light = light_by_chance(receiver, q.u.x);
    let of_triangle = chance_of_triangle(receiver, q.object, q.triangle);
    if (light.what & GLOWS) == 0u {
        return Answer(NO_OBJECT, 0u, light.chance, 0.0, of_triangle);
    }
    let object = light.what & ~GLOWS;
    let triangle = triangle_by_chance(object, receiver, q.u.y);
    let again = chance_of_triangle(receiver, object, triangle.what);
    return Answer(object, triangle.what, light.chance * triangle.chance, again, of_triangle);
}
";

/// Triangles here and there within a meter, large and small.
fn soup(dice: &mut Dice, count: u32) -> (Vec<Vec3>, Vec<[u32; 3]>) {
    let points = (0..count).flat_map(|_| {
        let middle = dice.within(Vec3::splat(-0.5), Vec3::splat(0.5));
        let size = 10f32.powf(dice.between(-3.0, -0.3));
        [0; 3].map(|_| middle + size * dice.direction())
    });
    let points = points.collect();
    let triangles = (0..count).map(|i| [3 * i, 3 * i + 1, 3 * i + 2]);
    (points, triangles.collect())
}

/// Some way to place a shape: turned, stretched unevenly, and sometimes mirrored.
fn somewhere(dice: &mut Dice) -> DAffine3 {
    let size = [0; 3].map(|_| f64::from(10f32.powf(dice.between(-1.0, 0.3))));
    let mirror = if dice.between(0.0, 1.0) < 0.3 {
        -1.0
    } else {
        1.0
    };
    let mut angle = || f64::from(dice.between(-3.0, 3.0));
    let turned = DAffine3::from_rotation_x(angle()) * DAffine3::from_rotation_y(angle());
    DAffine3::from_translation(dice.within(ROOM.0, ROOM.1).as_dvec3())
        * DAffine3::from_scale(dvec3(mirror * size[0], size[1], size[2]))
        * turned
}

fn glowing(luminance: f32) -> Material {
    Material {
        settings: OpenPbr {
            emission_luminance: luminance,
            ..Default::default()
        },
        ..Default::default()
    }
}

/// One triangle in the world.
#[derive(Debug, Clone, Copy)]
struct Triangle {
    object: u32,
    number: u32,
    corners: [DVec3; 3],
    radiance: f64,
}

/// A place on a surface, and whether light can come through from behind.
#[derive(Debug, Clone, Copy)]
struct Place {
    position: DVec3,
    facing: Vec3,
    is_open: bool,
}

/// What a triangle gives to a place.
fn given(triangle: &Triangle, place: &Place) -> f64 {
    let gives = |facing: Vec3| {
        let facing = facing.normalize().as_dvec3();
        received_from(triangle.corners, place.position, facing)
    };
    let behind = if place.is_open {
        gives(-place.facing)
    } else {
        0.0
    };
    triangle.radiance * (gives(place.facing) + behind)
}

/// The chance of each triangle at a place, after checking that it is what it says.
fn chances_at(
    scene: &mut Scene,
    triangles: &[Triangle],
    place: &Place,
    dice: &mut Dice,
) -> Vec<f64> {
    let count = triangles.len();
    let asked = 32 * 1024;
    let questions: Vec<Question> = (triangles.iter().cycle().take(asked))
        .map(|triangle| Question {
            position: place.position.as_vec3(),
            object: triangle.object,
            facing: place.facing,
            triangle: triangle.number,
            u: vec2(dice.between(0.0, 1.0), dice.between(0.0, 1.0)),
            is_open: place.is_open.into(),
            padding: 0,
        })
        .collect();
    let answers: Vec<Answer> = ask_about(scene, QUESTION, &questions);
    let mut times = std::collections::HashMap::new();
    for answer in answers.iter().filter(|answer| answer.chance > 0.0) {
        if answer.object == u32::MAX {
            continue;
        }
        let off = (answer.chance_again - answer.chance).abs();
        assert!(off <= 1e-5 * answer.chance, "{place:?}: {answer:?}");
        *times.entry((answer.object, answer.triangle)).or_insert(0) += 1;
    }
    let chances: Vec<f64> = (answers[..count].iter())
        .map(|answer| answer.chance_of_triangle.into())
        .collect();
    let sum: f64 = chances.iter().sum();
    assert!(sum < 1.0 + 1e-4, "{place:?}: {sum} altogether");
    for (triangle, chance) in triangles.iter().zip(&chances) {
        let times = times.remove(&(triangle.object, triangle.number));
        let expected = chance * asked as f64;
        // Six times as much as chance usually leaves open.
        assert!(
            (f64::from(times.unwrap_or(0)) - expected).abs() < 6.0 * expected.sqrt() + 4.0,
            "{place:?}: {triangle:?} was chosen {times:?} times instead of {expected}"
        );
    }
    assert!(times.is_empty(), "{times:?} should not be there");
    chances
}

/// How much a guess at the light varies that asks one of all triangles, and that also sees those
/// which one ray happens to meet. Every triangle that gives something must have a chance.
fn noise_at(place: &Place, triangles: &[Triangle], chances: &[f64]) -> Option<f64> {
    let given: Vec<f64> = (triangles.iter())
        .map(|triangle| given(triangle, place))
        .collect();
    let all: f64 = given.iter().sum();
    if all <= 0.0 {
        return None;
    }
    let mut squares = 0.0;
    for ((triangle, given), chance) in triangles.iter().zip(given).zip(chances) {
        if given > 1e-5 * all {
            assert!(
                *chance > 0.0,
                "{place:?} never asks {triangle:?}, which gives {} of all light",
                given / all
            );
            squares += given * given / (chance + given / (PI * triangle.radiance));
        }
    }
    Some(squares / (all * all) - 1.0)
}

type StoredMesh = (ShapeId, Vec<Vec3>, Vec<[u32; 3]>);

/// The triangles of all objects.
fn triangles_in(scene: &Scene, shapes: &[StoredMesh]) -> Vec<Triangle> {
    let of_object = |(key, StoredObject { object, .. }): (Key, &StoredObject)| {
        let is_it = |shape: &&StoredMesh| shape.0 == object.shape;
        let (_, points, triangles) = shapes.iter().find(is_it).unwrap();
        let material = scene.materials.things.get(object.material.0).unwrap();
        let radiance = material.thing.material.settings.emission_luminance;
        let to_world = object.to_world;
        let corner = move |point: u32| to_world.transform_point3(points[point as usize].as_dvec3());
        let triangle = move |(number, corners): (u32, &[u32; 3])| Triangle {
            object: key.index,
            number,
            corners: corners.map(corner),
            radiance: radiance.into(),
        };
        (0..).zip(triangles).map(triangle)
    };
    scene.objects.things.iter().flat_map(of_object).collect()
}

/// Every triangle that gives light has a chance, and it is the one that it says. That holds as
/// well after things have moved, are gone or have become dark.
#[test]
fn triangles_that_glow_are_chosen_as_often_as_they_say() {
    let mut dice = Dice(11);
    let mut scene = empty_scene();
    let shapes = [2, 40, 90].map(|count| {
        let (points, triangles) = soup(&mut dice, count);
        let shape = Shape {
            points: &points,
            triangles: &triangles,
            normals: None,
            named: &[],
        };
        (scene.add_shape(&shape).unwrap(), points, triangles)
    });
    let mut radiance = [0.5, 3.0, 20.0, 0.0];
    let materials = radiance.map(|light| scene.add_material(glowing(light)).unwrap());
    let thing = |dice: &mut Dice, i: usize| Object {
        shape: shapes[i % 3].0,
        material: materials[i % 4],
        to_world: somewhere(dice),
    };
    let mut names: Vec<ObjectId> = (0..12)
        .map(|i| scene.add_object(thing(&mut dice, i)).unwrap())
        .collect();
    for i in 0..6 {
        scene.add_light(some_lamp(&mut dice, i)).unwrap();
    }
    for round in 0..3 {
        let triangles = triangles_in(&scene, &shapes);
        let sizes = triangles.iter().map(|triangle| {
            let [a, b, c] = triangle.corners;
            triangle.radiance * (b - a).cross(c - a).length()
        });
        let all: f64 = sizes.clone().sum();
        let by_size: Vec<f64> = sizes.map(|size| size / all).collect();
        let (mut noise, mut noise_by_size) = (vec![], vec![]);
        for i in 0..40 {
            let mut place = Place {
                position: dice.within(ROOM.0, ROOM.1).as_dvec3(),
                facing: dice.direction(),
                is_open: i % 3 == 0,
            };
            if i % 4 == 0 {
                // On something that glows, or almost.
                let [a, b, c] = triangles[(i * 37) % triangles.len()].corners;
                let upright = (b - a).cross(c - a).normalize();
                place.position = (a + b + c) / 3.0 + 1e-5 * upright;
                place.facing = upright.as_vec3();
            }
            let chances = chances_at(&mut scene, &triangles, &place, &mut dice);
            noise.extend(noise_at(&place, &triangles, &chances));
            noise_by_size.extend(noise_at(&place, &triangles, &by_size));
        }
        assert!(noise.len() > 25, "most places get light");
        let mean = |all: &[f64]| all.iter().sum::<f64>() / all.len() as f64;
        // By chance, and by how large and bright they are. The last is about 30.
        let [noise, by_size] = [mean(&noise), mean(&noise_by_size)];
        assert!(
            noise < 0.2 * by_size,
            "{round}: {noise}, not much less than {by_size}"
        );
        // Some leave, some move, and some are switched off or on.
        for (i, name) in names.iter_mut().enumerate() {
            let object = thing(&mut dice, i + round + 1);
            if i.is_multiple_of(3) {
                scene.remove_object(*name).unwrap();
                *name = scene.add_object(object).unwrap();
            } else {
                scene.set_object(*name, object).unwrap();
            }
        }
        scene.remove_object(names.pop().unwrap()).unwrap();
        radiance.rotate_left(1);
        for (material, light) in materials.into_iter().zip(radiance) {
            scene.set_material(material, glowing(light)).unwrap();
        }
    }
}

/// A thing can be stretched, so that some triangles grow much more than others. Those next to each
/// other are chosen as if it had been made like that.
#[test]
fn stretched_triangles_are_as_easy_as_others() {
    let mut dice = Dice(5);
    // The top of a flat box and one of its ends, which is 40 times smaller.
    let size = vec3(4.0, 0.1, 1.0);
    let corners = [
        vec3(0.0, 1.0, 0.0),
        vec3(0.0, 1.0, 1.0),
        vec3(1.0, 1.0, 1.0),
        vec3(1.0, 1.0, 0.0),
        vec3(1.0, 0.0, 1.0),
        vec3(1.0, 0.0, 0.0),
    ];
    let triangles = vec![[0, 1, 2], [0, 2, 3], [3, 2, 4], [3, 4, 5]];
    let places: Vec<Place> = (0..20)
        .map(|_| {
            let from = dice.within(vec3(0.5, 0.05, -1.0), vec3(3.0, 2.0, 1.0));
            let position = size + from;
            Place {
                position: position.as_dvec3(),
                facing: (0.5 * size - position).normalize(),
                is_open: false,
            }
        })
        .collect();
    let [stretched, made] = [size, Vec3::ONE].map(|stretch| {
        let points = corners.map(|corner| corner * size / stretch).to_vec();
        let shape = Shape {
            points: &points,
            triangles: &triangles,
            normals: None,
            named: &[],
        };
        let mut scene = empty_scene();
        let thing = Object {
            shape: scene.add_shape(&shape).unwrap(),
            material: scene.add_material(glowing(1.0)).unwrap(),
            to_world: DAffine3::from_scale(stretch.as_dvec3()),
        };
        scene.add_object(thing).unwrap();
        let all = triangles_in(&scene, &[(thing.shape, points, triangles.clone())]);
        let mut chances = |place| chances_at(&mut scene, &all, place, &mut dice);
        places.iter().flat_map(&mut chances).collect::<Vec<f64>>()
    });
    for (stretched, made) in stretched.iter().zip(&made) {
        let off = (stretched - made).abs();
        assert!(off < 1e-3, "{stretched} instead of {made}");
    }
}

/// Matches `PointQuestion` in the shader below.
#[derive(Debug, Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
#[repr(C)]
struct PointQuestion {
    position: Vec3,
    triangle: u32,
    u: Vec2,
    padding: Vec2,
}

/// Matches `PointAnswer` in the shader below.
#[derive(Debug, Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
#[repr(C)]
struct PointAnswer {
    direction: Vec3,
    distance: f32,
    weights: Vec2,
    density: f32,
    /// What a ray says that goes there.
    density_again: f32,
}

const POINT_QUESTION: &str = "
struct Question { position: vec3f, triangle: u32, u: vec2f, padding: vec2f }
struct Answer { direction: vec3f, distance: f32, weights: vec2f, density: f32, density_again: f32 }

fn answer(q: Question) -> Answer {
    let seen = triangle_from(0u, q.triangle, q.position);
    let point = point_on_triangle(seen, q.u);
    let again = triangle_density(seen, point.direction, point.distance);
    return Answer(point.direction, point.distance, point.weights, point.density, again);
}
";

/// Points on a triangle must be spread the way their densities say. Then sums over them give the
/// known answers, for all of it and for each quarter.
#[test]
fn points_on_a_triangle_are_spread_evenly() {
    let large = [
        vec3(-1.0, 1.0, -0.5),
        vec3(1.5, 1.2, -0.7),
        vec3(0.2, 0.8, 1.3),
    ];
    let sliver = |width: f32| {
        [
            vec3(-1.0, 1.0, 0.0),
            vec3(1.0, 1.0, 0.0),
            vec3(0.0, 1.0, width),
        ]
    };
    let cases = [
        ("right below", large, Vec3::ZERO),
        ("off to one side", large, vec3(4.0, 0.3, -2.0)),
        ("almost touching", large, vec3(0.2, 0.94, 0.0)),
        ("in its corner", large, vec3(1.45, 1.15, -0.68)),
        ("almost in its plane", large, vec3(-3.0, 0.88, 2.0)),
        ("far away", large, vec3(30.0, 90.0, -20.0)),
        ("farther away", large, vec3(3e3, 9e3, -2e3)),
        ("a thin one", sliver(1e-3), vec3(0.1, 0.0, 0.2)),
        ("a thread", sliver(1e-5), vec3(0.1, 0.0, 0.2)),
        (
            "dust",
            large.map(|corner| 1e-4 * corner),
            vec3(0.3, 0.2, 0.1),
        ),
    ];
    const SIDE: u32 = 128;
    let mut scene = empty_scene();
    let points: Vec<Vec3> = cases.iter().flat_map(|(_, corners, ..)| *corners).collect();
    let triangles = (0..cases.len() as u32).map(|i| [3 * i, 3 * i + 1, 3 * i + 2]);
    let shape = Shape {
        points: &points,
        triangles: &triangles.collect::<Vec<_>>(),
        normals: None,
        named: &[],
    };
    let object = Object {
        shape: scene.add_shape(&shape).unwrap(),
        material: scene.add_material(glowing(1.0)).unwrap(),
        to_world: DAffine3::IDENTITY,
    };
    scene.add_object(object).unwrap();
    for (triangle, (name, corners, position)) in (0..).zip(cases) {
        let questions: Vec<PointQuestion> = (0..SIDE * SIDE)
            .map(|i| PointQuestion {
                position,
                triangle,
                u: vec2((i % SIDE) as f32 + 0.5, (i / SIDE) as f32 + 0.5) / SIDE as f32,
                padding: Vec2::ZERO,
            })
            .collect();
        let answers: Vec<PointAnswer> = ask_about(&mut scene, POINT_QUESTION, &questions);
        // The middle one and those at the corners.
        let mut sums = [DVec3::ZERO; 4];
        for answer in &answers {
            let PointAnswer {
                density, weights, ..
            } = *answer;
            assert_eq!(density, answer.density_again, "{name}: {answer:?}");
            let on_it = 1.0 - weights.x - weights.y;
            let part = [on_it, weights.x, weights.y]
                .iter()
                .position(|weight| *weight > 0.5);
            let part = part.map_or(0, |corner| corner + 1);
            let share = 1.0 / f64::from(density) / answers.len() as f64;
            sums[part] += share * answer.direction.as_dvec3();
        }
        let [a, b, c] = corners.map(|corner| (corner - position).as_dvec3());
        let (ab, bc, ca) = ((a + b) / 2.0, (b + c) / 2.0, (c + a) / 2.0);
        let parts = [[ab, bc, ca], [a, ab, ca], [b, bc, ab], [c, ca, bc]];
        // `arriving` points to the side on which the corners turn the other way around.
        let side = (b - a).cross(c - a).dot(a).signum();
        let all = arriving(&[a, b, c]);
        let off =
            |sum: DVec3, part: &[DVec3]| (sum - side * arriving(part)).length() / all.length();
        let whole = off(sums.iter().sum(), &[a, b, c]);
        let parts = sums
            .into_iter()
            .zip(parts)
            .map(|(sum, part)| off(sum, &part));
        assert!(whole < 5e-4, "{name}: {whole}");
        // Those that lie on the edge between two parts count for one of them.
        let worst = parts.fold(0.0, f64::max);
        assert!(worst < 2e-3, "{name}: a part is off by {worst}");
    }
}
