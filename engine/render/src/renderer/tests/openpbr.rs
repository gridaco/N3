//! What pictures show of a material, against what Adobe's code says about it on the processor.

use glam::Mat3;

use super::holes::sheet;
use super::lights::{Way, renderer_that_finds, unseen};
use super::materials::add;
use super::*;
use crate::openpbr::known::{Case, cases};
use crate::scene::Kind;
use crate::{Light, LightForm, OpenPbr, Setting, Step};

/// A lamp so small that all its light comes from one direction. At the origin, what arrives where
/// a surface faces it adds up to one.
fn small_lamp(center: Vec3) -> Light {
    let share = 1e-4_f32;
    let form = LightForm::Ball {
        center: center.as_dvec3(),
        radius: share * center.length(),
    };
    let radiance = 1.0 / (std::f32::consts::PI * share.powi(2));
    unseen(form, Vec3::splat(radiance))
}

/// A sheet, seen from one direction and lit from another one. A pixel then shows what
/// `openpbr_eval` says about these two: that the smaller programs know enough about each
/// material, on which side of it they are, and which way it was brushed.
#[test]
fn a_pixel_shows_what_adobes_code_says() {
    // Nothing is left to chance.
    let mut renderer = renderer_that_finds(Way::Chosen, RaySearch::Software);
    let mut scene = renderer.new_scene().unwrap();
    let id = add(
        &mut scene,
        &sheet(),
        Material::default(),
        DAffine3::IDENTITY,
    );
    let material_id = scene.object(id).unwrap().material;
    let light = scene.add_light(small_lamp(Vec3::Z)).unwrap();
    // It is brushed at an angle. Without a tangent, X would do as well as any other direction.
    let turn = Mat3::from_rotation_z(0.7);
    let mut drawn = [0; Kind::SURFACES.len()];
    for (i, (name, Case { question, answer })) in cases().enumerate() {
        let settings = question.settings();
        // Light that goes below a skin comes out somewhere else, and Adobe's code does not say
        // where. And normals turn towards a viewer who would hardly see them.
        let has_skin = settings.subsurface_weight > 0.0 && !settings.geometry_thin_walled;
        if has_skin || question.view.z.abs() < 1e-3 {
            continue;
        }
        let has_inside = settings.transmission_weight > 0.0 && !settings.geometry_thin_walled;
        let from_behind = question.view.z < 0.0;
        // The camera and the lamp are so far away.
        let absorbs = answer.extinction * (1.0 - answer.albedo);
        let distance = 1.0 / absorbs.max_element().max(1.0);
        // What light has lost on the ways that lead through the inside.
        let ways = [question.view, question.elsewhere].map(|way| u8::from(way.z < 0.0));
        let inside = distance * f32::from(ways[0] + ways[1]);
        let left = if has_inside {
            (-inside * absorbs).exp()
        } else {
            Vec3::ONE
        };
        let right = left * answer.elsewhere;
        // Without an inside, things look the same from behind.
        let sides: &[f32] = match (has_inside, from_behind) {
            (true, _) => &[1.0],
            (false, true) if !settings.geometry_thin_walled => &[],
            (false, _) => &[1.0, -1.0],
        };

        let mut material = Material {
            settings: OpenPbr {
                emission_luminance: 0.0,
                ..settings
            },
            ..Default::default()
        };
        let tangent = material.network.add(Step::color(turn * Vec3::X));
        material.network.set(Setting::Tangent, tangent);
        drawn[Kind::of(&material) as usize] += sides.len();
        scene.set_material(material_id, material).unwrap();
        for side in sides {
            let in_world = |direction| turn * (vec3(1.0, 1.0, *side) * direction);
            let from = in_world(question.elsewhere);
            scene.set_light(light, small_lamp(distance * from)).unwrap();
            let eye = f64::from(distance) * in_world(question.view).as_dvec3();
            let to_camera = glam::dcamera::rh::view::look_at_affine3(eye, DVec3::ZERO, DVec3::Y);
            // So small that a pixel meets the sheet at one place, even at a flat angle.
            let half_width = 1e-6 * distance;
            let camera =
                Camera::centered(to_camera.inverse(), Projection::Parallel, half_width, 1.0);
            let mut picture = renderer.new_picture(UVec2::ONE, camera).unwrap();
            // And none of it turns on its way.
            picture.set_turns(Some(0));
            renderer.finish(&mut scene, &mut picture, 1).unwrap();
            let ours = picture.read_color().unwrap()[0];
            let size = right.max_element().max(1e-3);
            assert!(
                ours.abs_diff_eq(right, 0.01 * size),
                "{name}, case {i}, side {side}: {ours}, not {right}"
            );
        }
    }
    let [_, others @ ..] = drawn;
    assert!(others.iter().all(|count| *count > 1), "{drawn:?}");
}
