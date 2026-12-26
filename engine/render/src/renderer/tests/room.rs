//! Things that come, go and grow need room on the card.

use super::floor::floor;
use super::lights::unseen;
use super::materials::add;
use super::*;
use crate::{Error, LightForm};

/// Shapes that fill most of the card can take turns there, one after the other.
#[test]
fn what_is_gone_makes_room() {
    let gpu = open_gpu(|limits| wgpu::Limits {
        max_storage_buffer_binding_size: 1 << 20,
        ..limits
    });
    let mut renderer = Renderer::new(&gpu.device, &gpu.queue, RaySearch::Software).unwrap();
    let mut scene = renderer.new_scene().unwrap();
    scene.set_sky(Sky::even(Vec3::ONE)).unwrap();
    let material = scene.add_material(Material::of_shape("color")).unwrap();
    let (points, triangles) = ball(128);
    for color in [Vec3::X, Vec3::Y, Vec3::Z] {
        // Colors for all corners take about as much room as the triangles.
        let colors = vec![color; 3 * triangles.len()];
        let shape = Shape {
            points: &points,
            triangles: &triangles,
            normals: None,
            named: &[("color", NamedValues::Three(Values::Corners(&colors)))],
        };
        let shape_id = scene.add_shape(&shape).unwrap();
        let second = scene.add_shape(&shape);
        assert!(
            matches!(second, Err(Error::OutOfMemory { .. })),
            "{second:?}"
        );
        let object = Object {
            shape: shape_id,
            material,
            to_world: DAffine3::IDENTITY,
        };
        let object = scene.add_object(object).unwrap();
        let shot = Shot {
            eye: dvec3(0.0, 0.0, 5.0),
            target: DVec3::ZERO,
            half_width: 0.05,
            size: uvec2(8, 8),
        };
        // Nothing takes light from a ball under an even sky, so it shows its true color.
        let (colors, _) = shot.draw(&mut renderer, &mut scene, 1, 1);
        assert!(largest_error(&colors, color) < 1e-6, "{colors:?}");
        scene.remove_object(object).unwrap();
        scene.remove_shape(shape_id).unwrap();
    }
}

/// Whatever a shape has no room for, nothing has changed then: also not that the thing glows, and
/// not where rays meet it.
#[test]
fn a_shape_that_does_not_fit_changes_nothing() {
    let gpu = open_gpu(|limits| wgpu::Limits {
        max_storage_buffer_binding_size: 1 << 20,
        ..limits
    });
    let mut renderer = Renderer::new(&gpu.device, &gpu.queue, RaySearch::Software).unwrap();
    let shot = Shot {
        eye: dvec3(0.0, 0.0, 5.0),
        target: DVec3::ZERO,
        half_width: 0.4,
        size: uvec2(16, 16),
    };
    let mut missing = Vec::new();
    for around in (40..=160).step_by(20) {
        let mut scene = renderer.new_scene().unwrap();
        let glowing = Material::unlit(Vec3::ONE);
        let id = add(&mut scene, &cube(), glowing, DAffine3::IDENTITY);
        // Something that it shines on, so that somebody looks for its light.
        let below = DAffine3::from_translation(-3.0 * DVec3::Y);
        add(&mut scene, &floor(), Material::matte(Vec3::ONE), below);
        let before = shot.draw(&mut renderer, &mut scene, 1, 1);

        let shape = scene.object(id).unwrap().shape;
        let (points, triangles) = ball(around);
        let ball = Shape {
            points: &points,
            triangles: &triangles,
            normals: None,
            named: &[],
        };
        let changed = scene.set_shape(shape, &ball);
        // Now the search has to look at everything again.
        let far_behind = DAffine3::from_translation(50.0 * DVec3::Z);
        add(&mut scene, &cube(), Material::matte(Vec3::ONE), far_behind);
        let after = shot.draw(&mut renderer, &mut scene, 1, 1);
        assert_eq!(before == after, changed.is_err(), "{around}: {changed:?}");
        match changed {
            Err(Error::OutOfMemory { what }) => missing.push(what),
            other => other.unwrap(),
        }
    }
    // Everything else about it was there already when this did not fit.
    assert!(missing.contains(&"light trees"), "{missing:?}");
}

/// The lists in which paths wait are as long as the largest picture so far needs them.
#[test]
fn a_larger_picture_can_come_later() {
    let draw_in_turn = |sizes: &[UVec2]| {
        let mut renderer = renderer(RaySearch::Software);
        let mut scene = scene_with(&renderer, &ball(64), None, Vec3::ONE, DAffine3::IDENTITY);
        let lamp = LightForm::Rectangle {
            center: dvec3(0.0, 3.0, 3.0),
            right: 2.0 * Vec3::Z,
            up: 2.0 * Vec3::X,
        };
        scene.add_light(unseen(lamp, Vec3::ONE)).unwrap();
        let mut last = Vec::new();
        for &size in sizes {
            let shot = Shot {
                eye: dvec3(0.0, 0.0, 5.0),
                target: DVec3::ZERO,
                half_width: 0.2,
                size,
            };
            // After a few samples, a slice has a path for each pixel.
            (last, _) = shot.draw(&mut renderer, &mut scene, 2, 16);
        }
        last
    };
    let (small, large) = (uvec2(256, 128), uvec2(256, 192));
    let later = draw_in_turn(&[small, large]);
    let differ = std::iter::zip(later, draw_in_turn(&[large])).filter(|(a, b)| a != b);
    assert_eq!(differ.count(), 0);
}
