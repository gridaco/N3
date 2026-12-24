//! What a surface is like where light meets it: its normal, its color and its two sides.

use super::lights::unseen;
use super::*;
use crate::LightForm;
use crate::scene::known::received;

const TRIANGLES: [[u32; 3]; 2] = [[0, 1, 2], [0, 2, 3]];

/// Which of these triangles is at a place on a card, and how much each corner counts there.
/// The card reaches from zero to one, and its triangles meet where `x` equals `y`.
fn triangle_at(Vec2 { x, y }: Vec2) -> (usize, [f32; 3]) {
    if x > y {
        (0, [1.0 - x, x - y, y])
    } else {
        (1, [1.0 - y, x, y - x])
    }
}

fn blend(values: Values, triangle: usize, weights: [f32; 3]) -> Vec3 {
    let corner = |i: usize| match values {
        Values::Everywhere(value) => value,
        Values::Triangles(values) => values[triangle],
        Values::Points(values) => values[TRIANGLES[triangle][i] as usize],
        Values::Corners(values) => values[3 * triangle + i],
    };
    (0..3).map(|i| weights[i] * corner(i)).sum()
}

/// A tiny lamp hangs over a card, so every place on it is as bright as its color and its
/// normal say. The card is turned, stretched and mirrored, and its normals have to follow.
#[test]
fn normals_and_colors_stay_where_they_were_put() {
    let points = [(0.0, 0.0), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0)];
    let points = points.map(|(x, y)| vec3(x, 0.0, -y));
    // One for each corner of both triangles. They lean to all sides, because directions with
    // a negative Z are packed in another way.
    let normals = [
        vec3(0.2, 1.0, -0.4),
        vec3(-0.3, 1.0, 0.1),
        vec3(0.1, 1.0, 0.3),
        vec3(-0.2, 1.0, -0.1),
        vec3(0.3, 1.0, 0.2),
        vec3(0.0, 1.0, -0.3),
    ]
    .map(Vec3::normalize);
    let colors = [
        vec3(0.9, 0.3, 0.1),
        vec3(0.2, 0.8, 0.4),
        vec3(0.1, 0.5, 0.9),
        vec3(0.7, 0.7, 0.2),
        vec3(0.3, 0.1, 0.6),
        vec3(0.8, 0.9, 0.5),
    ];
    let to_world = DAffine3::from_rotation_z(0.3)
        * DAffine3::from_rotation_x(0.2)
        * DAffine3::from_scale(dvec3(-1.5, 3.0, 2.0))
        * DAffine3::from_translation(dvec3(-0.5, 0.0, 0.5));
    let to_card = to_world.inverse();
    let lamp = unseen(
        LightForm::Rectangle {
            center: dvec3(0.4, 1.5, -0.3),
            right: 0.005 * Vec3::Z,
            up: 0.005 * Vec3::X,
        },
        Vec3::splat(3e5),
    );
    let shot = Shot {
        eye: dvec3(0.0, 3.0, 1.0),
        target: DVec3::ZERO,
        half_width: 0.18,
        size: uvec2(64, 64),
    };
    let mut renderer = renderer(RaySearch::Software);
    for (normals, colors) in [
        (
            Values::Everywhere(normals[0]),
            Values::Everywhere(colors[0]),
        ),
        (
            Values::Triangles(&normals[..2]),
            Values::Triangles(&colors[..2]),
        ),
        (Values::Points(&normals[..4]), Values::Points(&colors[..4])),
        (Values::Corners(&normals), Values::Corners(&colors)),
    ] {
        // Something else comes first in every table. It hangs behind the camera.
        let aside = DAffine3::from_translation(dvec3(0.0, 9.0, 9.0));
        let first = Some(Values::Everywhere(Vec3::X));
        let mut scene = scene_with(&renderer, &ball(8), first, Vec3::ZERO, aside);
        let card = Shape {
            points: &points,
            triangles: &TRIANGLES,
            normals: Some(normals),
            colors: Some(colors),
        };
        let its_own = Material {
            base_color: BaseColor::Shape,
        };
        let object = Object {
            shape: scene.add_shape(&card).unwrap(),
            material: scene.add_material(its_own).unwrap(),
            to_world,
        };
        scene.add_object(object).unwrap();
        scene.add_light(lamp).unwrap();
        let (seen, _) = shot.draw(&mut renderer, &mut scene, 0, 4);

        // The triangle at a place in the picture, and the color it has there.
        let right = |pixel: Vec2| {
            let eye = to_card.transform_point3(shot.eye);
            let ahead = to_card.transform_vector3(shot.ahead(pixel));
            let point = eye - eye.y / ahead.y * ahead;
            let (triangle, weights) = triangle_at(vec2(point.x as f32, -point.z as f32));
            // What stands upright on a surface turns with the inverse transpose.
            let normal = blend(normals, triangle, weights).as_dvec3();
            let normal = (to_card.matrix3.transpose() * normal).normalize();
            let light = received(&lamp.form, to_world.transform_point3(point), normal);
            let color = blend(colors, triangle, weights) * lamp.radiance / PI;
            (triangle, color * light.max(0.0) as f32)
        };
        for (i, color) in seen.iter().enumerate() {
            // Samples land up to one and a half pixels from the middle of theirs.
            let steps = [-1.5, 0.0, 1.5];
            let around = steps.map(|x| steps.map(|y| right(shot.middle_of(i) + vec2(x, y))));
            let around = around.as_flattened();
            if around.iter().any(|(triangle, _)| *triangle != around[0].0) {
                // Values jump where the triangles meet.
                continue;
            }
            // The last two percent are for the lamp's own size.
            let values = around.iter().map(|(_, value)| *value);
            let low = 0.98 * values.clone().fold(Vec3::MAX, Vec3::min);
            let high = 1.02 * values.fold(Vec3::MIN, Vec3::max);
            assert!(
                color.cmpge(low).all() && color.cmple(high).all(),
                "{normals:?}, {colors:?}, pixel {i}: {color} is not within {low} and {high}"
            );
        }
    }
}

/// Smooth normals only pretend that a surface leans. Light from below a thin sheet still
/// does not reach its upper side, even when the normals lean towards it.
#[test]
fn nothing_shines_through_a_sheet() {
    let lean = 1.25f32;
    let sheet = [(-1.0, 1.0), (1.0, 1.0), (1.0, -1.0), (-1.0, -1.0)];
    let sheet = sheet.map(|(x, z)| vec3(x, 0.0, z)).to_vec();
    let sheet = (sheet, TRIANGLES.to_vec());
    let leaning = Some(Values::Everywhere(vec3(lean.sin(), lean.cos(), 0.0)));
    let mut renderer = renderer(RaySearch::Software);
    let mut scene = scene_with(&renderer, &sheet, leaning, Vec3::ONE, DAffine3::IDENTITY);
    let from_below = unseen(
        LightForm::Rectangle {
            center: dvec3(60.0, -10.0, 0.0),
            right: 5.0 * Vec3::X,
            up: 5.0 * Vec3::Z,
        },
        Vec3::splat(1000.0),
    );
    scene.add_light(from_below).unwrap();
    let shot = Shot {
        eye: dvec3(0.0, 1.0, 0.01),
        target: DVec3::ZERO,
        half_width: 0.1,
        size: uvec2(32, 32),
    };
    let (colors, _) = shot.draw(&mut renderer, &mut scene, 0, 16);
    assert_eq!(largest_error(&colors, Vec3::ZERO), 0.0);

    // A surface that leans sees this much of an even sky above the ground. Without any
    // bounce, all of it comes from the last stretch of the paths.
    scene.set_sky(Sky::even(Vec3::ONE)).unwrap();
    let (colors, _) = shot.draw(&mut renderer, &mut scene, 0, 16);
    let seen = colors.iter().map(|color| color.x).sum::<f32>() / colors.len() as f32;
    let right = (1.0 + lean.cos()) / 2.0;
    // Every one of the 16,384 samples finds one or nothing. Pure chance would leave 0.004.
    assert!((seen - right).abs() < 0.015, "{seen} instead of {right}");
}

/// Where walls meet, a path can start within a rounding of all of them, and must not end up
/// behind one. The view is less than 20 micrometers wide, so that many paths start there.
#[test]
fn no_light_slips_in_where_walls_meet() {
    let turned = DAffine3::from_rotation_y(0.3) * DAffine3::from_rotation_x(0.5);
    let mut renderer = renderer(RaySearch::Software);
    let mut scene = scene_with(&renderer, &cube(), None, Vec3::ONE, turned);
    scene.set_sky(Sky::even(Vec3::ONE)).unwrap();
    for (what, place) in [
        ("edge", dvec3(-0.5, -0.5, 0.1)),
        ("corner", dvec3(0.5, 0.5, -0.5)),
    ] {
        let shot = Shot {
            eye: turned.transform_point3(dvec3(0.1, 0.05, 0.2)),
            target: turned.transform_point3(place),
            half_width: 1e-5,
            size: uvec2(32, 32),
        };
        let (colors, _) = shot.draw(&mut renderer, &mut scene, 2, 16);
        let lit = colors.iter().filter(|color| **color != Vec3::ZERO).count();
        assert_eq!(lit, 0, "light leaks in at the {what}");
    }
}
