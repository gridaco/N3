//! Masks with edges as smooth as those of the picture.

use super::artwork::camera;
use super::holes::{glowing, sheet};
use super::lights::seen;
use super::materials::add;
use super::*;
use crate::picture::Exposed;
use crate::{LightForm, ObjectId, Seen};

fn picture_with_masks(renderer: &Renderer, size: UVec2) -> Picture {
    let mut picture = renderer.new_picture(size, camera()).unwrap();
    picture.keep_masks(true).unwrap();
    picture
}

/// Each thing glows in a color of its own, and nothing throws light back. So the picture itself
/// says how much of each pixel they cover, to the last bit.
#[test]
fn a_mask_covers_as_much_as_the_picture_shows() {
    let size = uvec2(48, 48);
    for search in searches() {
        let mut renderer = renderer(search);
        let mut scene = renderer.new_scene().unwrap();
        let sky = Sky {
            light: Vec3::ZERO,
            backdrop: None,
        };
        scene.set_sky(sky).unwrap();
        let leaning = DAffine3::from_translation(dvec3(-0.7, 0.3, 1.0))
            * DAffine3::from_rotation_z(0.3)
            * DAffine3::from_rotation_y(0.5);
        let small = DAffine3::from_scale(DVec3::splat(0.7));
        let veil = add(&mut scene, &sheet(), glowing(Vec3::X, 0.4), leaning * small);
        let ball = add(
            &mut scene,
            &ball(32),
            glowing(Vec3::Y, 1.0),
            DAffine3::IDENTITY,
        );
        let low = DAffine3::from_translation(dvec3(0.1, -1.2, 0.5)) * small;
        let black = add(&mut scene, &sheet(), glowing(Vec3::ZERO, 1.0), low);
        let form = LightForm::Disk {
            center: dvec3(0.9, 0.8, 1.5),
            right: 0.9 * Vec3::NEG_X,
            up: vec3(0.0, 0.8, 0.2),
        };
        let lamp = Seen::Light(scene.add_light(seen(form, Vec3::Z)).unwrap());
        let [veil, ball, black] = [veil, ball, black].map(Seen::Object);

        let mut picture = picture_with_masks(&renderer, size);
        assert!(picture.keeps_masks());
        renderer.finish(&mut scene, &mut picture, 64).unwrap();
        assert_eq!(picture.broken_samples(), 0);
        let colors = picture.read_color().unwrap();
        let alphas = picture.read_alpha().unwrap();
        let mask = |things: &[Seen]| picture.read_mask(things).unwrap();
        let masks = [&[veil], &[ball], &[lamp], &[black]].map(|thing| mask(thing));
        let two = mask(&[lamp, veil]);
        let all = mask(&[ball, black, veil, lamp]);
        let mut smooth = [0; 4];
        for (i, (color, alpha)) in colors.iter().zip(&alphas).enumerate() {
            for (mask, right) in masks.iter().zip(color.to_array()) {
                assert_eq!(mask[i], right, "{search:?}, pixel {i}: {color}");
            }
            // Nobody sees that one in the picture, but it covers what is left.
            let left = alpha - color.element_sum();
            assert!((masks[3][i] - left).abs() < 1e-6, "pixel {i}: {left}");
            assert!((two[i] - color.x - color.z).abs() < 1e-6, "pixel {i}");
            assert_eq!(all[i], *alpha, "pixel {i}");
            for (count, mask) in smooth.iter_mut().zip(&masks) {
                *count += u32::from(mask[i] > 0.0 && mask[i] < 1.0);
            }
        }
        assert!(smooth.iter().all(|count| *count > 40), "{smooth:?}");
        assert!(mask(&[]).iter().all(|mask| *mask == 0.0));

        // What the camera does not see any more is not there any more.
        let mut elsewhere = camera();
        elsewhere.to_world.translation.x = 50.0;
        picture.set_camera(elsewhere);
        renderer.finish(&mut scene, &mut picture, 16).unwrap();
        assert!(picture.has_smooth_masks());
        let all = picture.read_mask(&[ball, black, veil, lamp]).unwrap();
        assert!(all.iter().all(|mask| *mask == 0.0));
    }
}

/// A part of the sixth sample is there when somebody wants masks. The picture goes on as if nothing
/// had happened, and each pixel counts what comes from then on.
#[test]
fn masks_can_begin_and_end_at_any_time() {
    let size = uvec2(48, 48);
    let mut renderer = renderer(RaySearch::Software);
    let mut scene = renderer.new_scene().unwrap();
    let turned = DAffine3::from_rotation_z(0.3);
    let veil = add(&mut scene, &sheet(), glowing(Vec3::X, 0.6), turned);
    let behind = DAffine3::from_translation(dvec3(0.7, 0.5, -1.0));
    add(&mut scene, &sheet(), glowing(Vec3::Y, 1.0), behind);
    let veil = [Seen::Object(veil)];
    let mut without = renderer.new_picture(size, camera()).unwrap();
    let mut picture = renderer.new_picture(size, camera()).unwrap();
    renderer.finish(&mut scene, &mut picture, 5).unwrap();
    // One of four tiles.
    renderer
        .advance(&mut scene, &mut picture, Duration::ZERO)
        .unwrap();
    let steps = picture.read_mask(&veil).unwrap();
    assert!(steps.iter().all(|mask| *mask == 0.0 || *mask == 1.0));
    let before: Vec<Exposed> = renderer.gpu.read(picture.film()).unwrap();
    let edition = picture.edition();

    picture.keep_masks(true).unwrap();
    assert_eq!((picture.edition(), picture.samples()), (edition, 5));
    renderer.finish(&mut scene, &mut picture, 21).unwrap();
    assert!(
        !picture.has_smooth_masks(),
        "that is not enough for all pixels"
    );
    assert_eq!(picture.read_mask(&veil).unwrap(), steps);
    renderer.finish(&mut scene, &mut picture, 22).unwrap();
    assert!(picture.has_smooth_masks());
    let mask = picture.read_mask(&veil).unwrap();
    let after: Vec<Exposed> = renderer.gpu.read(picture.film()).unwrap();
    let mut counted = [0; 2];
    for (mask, (before, after)) in mask.iter().zip(before.iter().zip(&after)) {
        let samples = after.samples - before.samples;
        // Only the veil is red, and all of that is still a whole number.
        let red = after.light[0] - before.light[0];
        assert_eq!(*mask, red / f32::from(samples));
        counted[usize::from(samples - 16)] += 1;
    }
    assert!(counted.iter().all(|count| *count > 100), "{counted:?}");
    assert!(mask.iter().any(|mask| *mask > 0.0 && *mask < 1.0));

    // The masks have cost the picture nothing.
    renderer.finish(&mut scene, &mut without, 22).unwrap();
    assert_eq!(picture.read_color().unwrap(), without.read_color().unwrap());
    picture.keep_masks(false).unwrap();
    assert_eq!((picture.edition(), picture.samples()), (edition, 22));
    assert_eq!(picture.read_mask(&veil).unwrap(), steps);

    // Another picture counts from its first sample.
    picture.keep_masks(true).unwrap();
    assert!(!picture.has_smooth_masks());
    picture.set_seed(1);
    renderer.finish(&mut scene, &mut picture, 16).unwrap();
    assert!(picture.has_smooth_masks());
}

/// Six things in each pixel, and it only remembers four. What covers much is hardly touched, the
/// mean is right for all of them, and together they always cover everything. And the masks come to
/// rest.
#[test]
fn a_pixel_remembers_what_covers_the_most() {
    let shares = [0.05, 0.4, 0.05, 0.1, 0.2, 0.2];
    let mut renderer = renderer(RaySearch::Software);
    // Which samples see a thing does not depend on its color. So where only one of them is white,
    // the picture says how much of it there is.
    let mut draw = |white: usize| {
        let mut scene = renderer.new_scene().unwrap();
        let mut left = 1.0;
        let mut things = Vec::new();
        for (i, share) in shares.into_iter().enumerate() {
            let color = if i == white { Vec3::ONE } else { Vec3::ZERO };
            let place = DAffine3::from_scale(dvec3(9.0, 9.0, 1.0))
                * DAffine3::from_translation(-0.1 * i as f64 * DVec3::Z);
            let material = glowing(color, (share / left as f32).min(1.0));
            let id: ObjectId = add(&mut scene, &sheet(), material, place);
            things.push(Seen::Object(id));
            left -= f64::from(share);
        }
        let mut picture = picture_with_masks(&renderer, uvec2(32, 32));
        renderer.finish(&mut scene, &mut picture, 256).unwrap();
        let colors = picture.read_color().unwrap();
        let truth: Vec<f32> = colors.iter().map(|color| color.x).collect();
        let all = picture.read_mask(&things).unwrap();
        assert!(all.iter().all(|mask| *mask == 1.0));
        let mask = picture.read_mask(&things[white..=white]).unwrap();

        // Only where a place gets another name, one more sample changes much.
        renderer.finish(&mut scene, &mut picture, 257).unwrap();
        let later = picture.read_mask(&things[white..=white]).unwrap();
        let jumps = mask.iter().zip(&later);
        let jumps = jumps.filter(|(a, b)| (*a - *b).abs() > 0.05).count();
        assert!(jumps < 10, "{jumps} pixels");
        (mask, truth)
    };
    for (i, share) in shares.into_iter().enumerate() {
        let (mask, truth) = draw(i);
        let mean = |values: &[f32]| values.iter().sum::<f32>() / values.len() as f32;
        let (seen, right) = (mean(&mask), mean(&truth));
        assert!((right - share).abs() < 0.005, "{share} became {right}");
        assert!((seen - right).abs() < 0.015, "{share}: {seen}, not {right}");
        let off = mask.iter().zip(&truth).map(|(a, b)| (a - b) * (a - b));
        let off = mean(&off.collect::<Vec<_>>()).sqrt();
        // The same counting on the processor, with things that dice have chosen, is off by 0.009,
        // 0.044 and 0.09.
        let most = match share {
            0.4 => 0.012,
            0.2 => 0.05,
            _ => 0.11,
        };
        assert!(off < most, "{share}: {off}");
    }
}

/// A sun is as far away as the sky, but somebody can point at it.
#[test]
fn a_sun_has_a_mask() {
    let mut renderer = renderer(RaySearch::Software);
    let mut scene = renderer.new_scene().unwrap();
    let sky = Sky {
        light: Vec3::ZERO,
        backdrop: None,
    };
    scene.set_sky(sky).unwrap();
    let form = LightForm::Sun {
        direction: vec3(0.1, 0.0, 1.0),
        angle: 0.5,
    };
    let sun = Seen::Light(scene.add_light(seen(form, Vec3::ONE)).unwrap());
    let before =
        DAffine3::from_translation(dvec3(-0.4, 0.0, 1.0)) * DAffine3::from_scale(DVec3::splat(0.5));
    let card = Seen::Object(add(&mut scene, &sheet(), glowing(Vec3::ZERO, 1.0), before));
    let mut picture = picture_with_masks(&renderer, uvec2(32, 32));
    for samples in [4, 16] {
        renderer.finish(&mut scene, &mut picture, samples).unwrap();
        let mask = picture.read_mask(&[sun]).unwrap();
        let shown = picture.read_color().unwrap();
        let is_smooth = picture.has_smooth_masks();
        let mut parts = 0;
        for (mask, color) in mask.iter().zip(&shown) {
            parts += u32::from(*mask > 0.0 && *mask < 1.0);
            assert!(!is_smooth || *mask == color.x, "{mask}, not {color}");
        }
        assert_eq!(parts > 20, is_smooth, "{parts} pixels");
        assert!(mask.iter().sum::<f32>() > 50.0);
        let both = picture.read_mask(&[sun, card]).unwrap();
        assert!(both.iter().zip(&mask).any(|(both, sun)| both > sun));
    }
}

/// Without shares, a mask is about the middle of each pixel.
#[test]
fn masks_of_ordinary_pictures_have_steps() {
    let mut renderer = renderer(RaySearch::Software);
    let mut scene = renderer.new_scene().unwrap();
    let turned = DAffine3::from_rotation_z(0.3);
    let card = Seen::Object(add(&mut scene, &sheet(), glowing(Vec3::ONE, 1.0), turned));
    let mut picture = renderer.new_picture(uvec2(48, 48), camera()).unwrap();
    renderer.finish(&mut scene, &mut picture, 16).unwrap();
    let hits = picture.read_first_hits().unwrap();
    let mask = picture.read_mask(&[card]).unwrap();
    for (mask, hit) in mask.into_iter().zip(hits) {
        assert_eq!(mask, f32::from(hit.seen == Some(card)));
    }
}
