//! Numbers on the card have about seven digits. Far away from zero, little is left of them.

use glam::Quat;

use super::*;

/// A single sheet under an even sky is exactly as bright as its color, in every sample,
/// unless rays that leave it meet it again. Here its points lie far away from the shape's
/// own zero, as in terrains and in cities that are one large shape.
#[test]
fn sheets_do_not_shade_themselves() {
    let mut renderer = renderer(RaySearch::Software);
    let away = vec3(0.8, 0.31, -0.51).normalize();
    for (distance, half) in [
        (0.0, 0.01),
        (30.0, 1.0),
        (1e3, 1.0),
        (1e4, 10.0),
        (1e5, 100.0),
    ] {
        for tilt in [0.0, 0.3, 1.2] {
            let turn = Quat::from_rotation_z(tilt) * Quat::from_rotation_x(0.6 * tilt);
            let center = distance * away;
            let (right, up) = (turn * Vec3::X * half, turn * Vec3::NEG_Z * half);
            let points = vec![
                center - right - up,
                center + right - up,
                center + right + up,
                center - right + up,
            ];
            let sheet = (points, vec![[0, 1, 2], [0, 2, 3]]);
            let gray = Vec3::splat(0.5);
            let mut scene = scene_with(&renderer, &sheet, None, gray, DAffine3::IDENTITY);
            scene.set_sky(Sky::even(Vec3::ONE)).unwrap();
            let upright = (turn * Vec3::Y).as_dvec3() + 0.3 * DVec3::Z;
            let shot = Shot {
                eye: center.as_dvec3() + 3.0 * f64::from(half) * upright.normalize(),
                target: center.as_dvec3(),
                half_width: 0.1,
                size: uvec2(48, 48),
            };
            let (colors, hits) = shot.draw(&mut renderer, &mut scene, 4, 16);
            assert!(hits.iter().all(|hit| hit.seen.is_some()));
            let off = largest_error(&colors, gray);
            assert!(off < 1e-5, "{distance} m away, tilted by {tilt}: {off}");
        }
    }
}

/// A flat roof without any opening, white inside, with a bright sky around it. It is dark,
/// also when the card counts from a place far away.
#[test]
fn light_does_not_leak_into_sharp_corners() {
    let points = [(-1.0, 0.0), (1.0, 0.0), (0.0, 0.2)];
    let ends = [-1.0, 1.0].map(|z| points.map(|(x, y)| vec3(x, y, z)));
    let triangles = vec![
        [0, 2, 1],
        [3, 4, 5],
        [0, 1, 4],
        [0, 4, 3],
        [1, 2, 5],
        [1, 5, 4],
        [2, 0, 3],
        [2, 3, 5],
    ];
    let roof = (ends.concat(), triangles);
    let turned = DAffine3::from_rotation_y(0.4) * DAffine3::from_rotation_x(0.2);
    for first_camera in [0.0, 99.0] {
        let mut renderer = renderer(RaySearch::Software);
        let mut scene = scene_with(&renderer, &roof, None, Vec3::ONE, turned);
        scene.set_sky(Sky::even(Vec3::ONE)).unwrap();
        // The card counts from where the scene was first seen.
        let shot = Shot {
            eye: first_camera * dvec3(0.6, 0.5, 0.62).normalize(),
            target: dvec3(0.0, 0.0, -999.0),
            half_width: 0.5,
            size: uvec2(8, 8),
        };
        shot.draw(&mut renderer, &mut scene, 0, 1);
        // Into the sharp corner on the right.
        let shot = Shot {
            eye: turned.transform_point3(dvec3(0.6, 0.03, 0.6)),
            target: turned.transform_point3(dvec3(0.95, 0.005, 0.0)),
            half_width: 0.5,
            size: uvec2(96, 96),
        };
        let (colors, _) = shot.draw(&mut renderer, &mut scene, 8, 64);
        let mean = colors.iter().map(|color| color.x).sum::<f32>() / colors.len() as f32;
        // Rays start up to a fifth of a millimeter off a surface, so close to the corner
        // some start outside of the roof.
        assert!(mean < 3e-4, "first seen from {first_camera} m away: {mean}");
    }
}
