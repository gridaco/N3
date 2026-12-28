use super::lights::unseen;
use super::*;
use crate::{Curves, LightForm, Rays, Role};

pub(super) fn wire(radius: &[f32; 2]) -> Curves<'_> {
    const ENDS: [Vec3; 2] = [Vec3::NEG_Y, Vec3::Y];
    Curves {
        points: &ENDS,
        radii: radius,
        counts: &[2],
        named: &[],
    }
}

fn front() -> Shot {
    Shot {
        eye: 2.0 * DVec3::Z,
        target: DVec3::ZERO,
        half_width: 0.05,
        size: uvec2(16, 16),
    }
}

#[test]
fn curves_return_their_color_under_an_even_sky() {
    let mut renderer = renderer(RaySearch::Software);
    let mut scene = renderer.new_scene().unwrap();
    let expected = vec3(0.125, 0.5, 0.75);
    let shape = scene.add_curves(&wire(&[0.25; 2])).unwrap();
    let material = scene.add_material(Material::matte(expected)).unwrap();
    let id = scene
        .add_object(Object {
            shape,
            material,
            to_world: DAffine3::IDENTITY,
        })
        .unwrap();
    scene.set_sky(Sky::even(Vec3::ONE)).unwrap();
    let (colors, hits) = front().draw(&mut renderer, &mut scene, 8, 4);
    assert!(hits.iter().all(|hit| hit.seen == Some(Seen::Object(id))));
    // A convex matte surface sees the same sky in every direction.
    assert!(largest_error(&colors, expected) < 1e-6);
    let bounds = scene.bounds_of(id).unwrap();
    assert_eq!(bounds.low, dvec3(-0.25, -1.25, -0.25));
    assert_eq!(bounds.high, -bounds.low);
    assert!(scene.set_curves(shape, &wire(&[-0.1; 2])).is_err());
    assert_eq!(scene.bounds_of(id).unwrap(), bounds);
    scene.set_curves(shape, &wire(&[0.01; 2])).unwrap();
    let (_, hits) = front().draw(&mut renderer, &mut scene, 1, 1);
    let seen = hits.iter().filter(|hit| hit.seen.is_some()).count();
    assert!(seen > 0 && seen < 64, "{seen}");
}

#[test]
fn curves_can_hide_from_the_camera_and_still_cast_a_shadow() {
    let mut renderer = renderer(RaySearch::Software);
    let screen = (
        vec![vec3(-2., -1., 0.), vec3(2., -1., 0.), vec3(0., 2., 0.)],
        vec![[0, 1, 2]],
    );
    let mut scene = scene_with(&renderer, &screen, None, Vec3::ONE, DAffine3::IDENTITY);
    let shape = scene.add_curves(&wire(&[0.25; 2])).unwrap();
    let material = scene.add_material(Material::matte(Vec3::ONE)).unwrap();
    let id = scene
        .add_object(Object {
            shape,
            material,
            to_world: DAffine3::from_translation(DVec3::Z),
        })
        .unwrap();
    let lamp = LightForm::Disk {
        center: 3.0 * DVec3::Z,
        right: 0.15 * Vec3::X,
        up: 0.15 * Vec3::Y,
    };
    scene.add_light(unseen(lamp, Vec3::splat(1000.))).unwrap();
    let draw = |renderer: &mut Renderer, scene: &mut Scene, seen_by| {
        scene
            .set_role(
                id,
                Role {
                    seen_by,
                    ..Default::default()
                },
            )
            .unwrap();
        let (colors, hits) = front().draw(renderer, scene, 1, 16);
        assert!(
            hits.iter()
                .all(|h| h.seen.is_some() && h.seen != Some(Seen::Object(id)))
        );
        colors
    };
    assert_eq!(
        largest_error(&draw(&mut renderer, &mut scene, Rays::SHADOW), Vec3::ZERO),
        0.
    );
    assert!(
        draw(&mut renderer, &mut scene, Rays::empty())
            .iter()
            .all(|v| v.min_element() > 0.1)
    );
}

/// On every path all the energy must come out, even after crossing the
/// strand. This checks the path weight and the position of the outgoing ray.
#[test]
fn white_hair_disappears_under_a_white_sky() {
    let mut renderer = renderer(RaySearch::Software);
    let mut scene = renderer.new_scene().unwrap();
    let shape = scene.add_curves(&wire(&[0.15, 0.1])).unwrap();
    let material = scene.add_material(Material::hair(Vec3::ZERO)).unwrap();
    let id = scene
        .add_object(Object {
            shape,
            material,
            to_world: DAffine3::IDENTITY,
        })
        .unwrap();
    scene.set_sky(Sky::even(Vec3::ONE)).unwrap();
    let shot = Shot {
        half_width: 0.12,
        size: uvec2(32, 16),
        ..front()
    };
    let (colors, hits) = shot.draw(&mut renderer, &mut scene, 1, 8);
    let count = hits
        .iter()
        .filter(|hit| hit.seen == Some(Seen::Object(id)))
        .count();
    assert!(count > 192 && count < 320, "{count}");
    // Dividing two weighted sums calculated in a different order rounds a few times.
    let error = largest_error(&colors, Vec3::ONE);
    assert!(error < 2e-6, "{error}");
}

#[test]
fn hair_absorbs_light_on_each_diameter_it_crosses() {
    let mut renderer = renderer(RaySearch::Software);
    let mut scene = renderer.new_scene().unwrap();
    let shape = scene.add_curves(&wire(&[0.25; 2])).unwrap();
    let absorption = vec3(0.0, 0.5, 3.0);
    let material = scene.add_material(Material::hair(absorption)).unwrap();
    let id = scene
        .add_object(Object {
            shape,
            material,
            to_world: DAffine3::IDENTITY,
        })
        .unwrap();
    scene.set_sky(Sky::even(Vec3::ONE)).unwrap();
    let shot = Shot {
        half_width: 0.0001,
        ..front()
    };
    let (colors, hits) = shot.draw(&mut renderer, &mut scene, 1, 128);
    assert!(hits.iter().all(|hit| hit.seen == Some(Seen::Object(id))));
    // Normal incidence, then the geometric series of internal reflections.
    let f = ((1.55_f32 - 1.) / (1.55 + 1.)).powi(2);
    let t = (-2.0 * absorption).exp();
    let expected = f + (1.0 - f).powi(2) * t / (1.0 - f * t);
    let mean = colors.iter().copied().sum::<Vec3>() / colors.len() as f32;
    // 32k draws of the RGB mixture. The dim channel sees mostly reflections.
    assert!(
        (mean - expected).abs().max_element() < 0.006,
        "{mean} vs {expected}"
    );
}

/// The hit used for opacity must carry the same segment and parameter as
/// shading. A hole in the first strand exposes the one behind it.
#[test]
fn curve_primvars_reach_holes_and_shading() {
    use crate::{Setting, Step};
    let mut renderer = renderer(RaySearch::Software);
    let mut scene = renderer.new_scene().unwrap();
    let colors = [Vec3::X, Vec3::Y, Vec3::Z, Vec3::Z];
    let present = [0., 0., 1., 1.];
    let points = [
        Vec3::NEG_Y,
        Vec3::Y,
        Vec3::NEG_Y - Vec3::Z,
        Vec3::Y - Vec3::Z,
    ];
    let named = [
        ("color", NamedValues::Three(Values::Points(&colors))),
        ("coverage", NamedValues::One(Values::Points(&present))),
    ];
    let wires = Curves {
        points: &points,
        radii: &[0.3; 4],
        counts: &[2, 2],
        named: &named,
    };
    let shape = scene.add_curves(&wires).unwrap();
    let mut material = Material::unlit(Vec3::ONE);
    let tint = material.network.add(Step::Named {
        name: "color".into(),
        otherwise: glam::Vec4::ZERO,
    });
    material.network.set(Setting::EmissionColor, tint);
    let opacity = material.network.add(Step::Named {
        name: "coverage".into(),
        otherwise: glam::Vec4::ZERO,
    });
    material.network.set(Setting::GeometryOpacity, opacity);
    let id = scene.add_material(material).unwrap();
    scene
        .add_object(Object {
            shape,
            material: id,
            to_world: DAffine3::IDENTITY,
        })
        .unwrap();
    let (blue, _) = front().draw(&mut renderer, &mut scene, 2, 4);
    assert_eq!(largest_error(&blue, Vec3::Z), 0.);
    let named = [
        named[0],
        ("coverage", NamedValues::One(Values::Everywhere(1.))),
    ];
    scene
        .set_curves(
            shape,
            &Curves {
                named: &named,
                ..wires
            },
        )
        .unwrap();
    let (blend, _) = front().draw(&mut renderer, &mut scene, 2, 16);
    // A linear gradient along Y is redder at the bottom and greener above.
    let middle = blend.iter().sum::<Vec3>() / blend.len() as f32;
    assert!(middle.abs_diff_eq(vec3(0.5, 0.5, 0.), 0.001), "{middle}");
    assert!(blend[0].y > blend[0].x && blend.last().unwrap().x > 0.5);
}

#[test]
fn a_tuft_of_white_fur_keeps_the_light() {
    let mut renderer = renderer(RaySearch::Software);
    let mut scene = renderer.new_scene().unwrap();
    let mut points = vec![];
    let mut radii = vec![];
    for layer in 0..2 {
        for i in -4..=4 {
            let x = 0.075 * i as f32 + 0.0375 * layer as f32;
            let z = 0.08 * layer as f32;
            points.extend([vec3(x, -0.35, z), vec3(x + 0.035, 0., z), vec3(x, 0.35, z)]);
            radii.extend([0.023, 0.018, 0.]);
        }
    }
    let shape = scene
        .add_curves(&Curves {
            points: &points,
            counts: &[3; 18],
            radii: &radii,
            named: &[],
        })
        .unwrap();
    let material = scene.add_material(Material::hair(Vec3::ZERO)).unwrap();
    let id = scene
        .add_object(Object {
            shape,
            material,
            to_world: DAffine3::IDENTITY,
        })
        .unwrap();
    scene.set_sky(Sky::even(Vec3::ONE)).unwrap();
    let (colors, hits) = Shot {
        half_width: 0.17,
        size: uvec2(64, 64),
        ..front()
    }
    .draw(&mut renderer, &mut scene, 64, 16);
    let on_strands = hits
        .iter()
        .filter(|h| h.seen == Some(Seen::Object(id)))
        .count();
    assert!(on_strands > 2048 && on_strands < 4096, "{on_strands}");
    // Allow accumulated rounding after repeated crossings. Losing even
    // one of the sixteen paths at any pixel would cost 0.0625.
    let error = largest_error(&colors, Vec3::ONE);
    assert!(error < 1e-5, "{error}");
}

#[test]
fn the_same_object_can_change_between_an_emitting_curve_and_a_mesh() {
    let mut renderer = renderer(RaySearch::Software);
    let mut scene = renderer.new_scene().unwrap();
    let mut lamp = Material::matte(Vec3::ZERO);
    lamp.settings.emission_luminance = 1.;
    lamp.settings.emission_color = Vec3::ONE;
    let material = scene.add_material(lamp).unwrap();
    let strand = wire(&[0.25; 2]);
    let shape = scene.add_curves(&strand).unwrap();
    let id = scene
        .add_object(Object {
            shape,
            material,
            to_world: DAffine3::IDENTITY,
        })
        .unwrap();
    let triangle = crate::Shape {
        points: &[vec3(-1., -1., 0.), vec3(1., -1., 0.), Vec3::Y],
        triangles: &[[0, 1, 2]],
        normals: None,
        named: &[],
    };
    for i in 0..5 {
        match i {
            0 => {}
            1 | 3 => scene.set_shape(shape, &triangle).unwrap(),
            _ => scene.set_curves(shape, &strand).unwrap(),
        }
        assert!(scene.has_light());
        let (colors, hits) = front().draw(&mut renderer, &mut scene, 2, 3);
        assert!(hits.iter().all(|hit| hit.seen == Some(Seen::Object(id))));
        assert!(largest_error(&colors, Vec3::ONE) < 1e-6);
    }
    scene.remove_object(id).unwrap();
    scene.remove_shape(shape).unwrap();
    assert!(!scene.has_light());
}
