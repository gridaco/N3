//! Pictures that show more than one moment.

use super::holes::sheet;
use super::materials::add;
use super::*;
use crate::{Error, Guide, Guides, ObjectId, Seen};

const SIZE: UVec2 = uvec2(16, 16);

/// Two sheets that need no light, in front of nothing, and a camera that always looks through the
/// middle of its pixels. So there is no noise.
struct Stage {
    renderer: Renderer,
    scene: Scene,
    bright: ObjectId,
}

impl Stage {
    fn new() -> Self {
        let renderer = renderer(RaySearch::Software);
        let mut scene = renderer.new_scene().unwrap();
        let small = DAffine3::from_scale(DVec3::splat(0.5));
        let [bright, dark] = [4.0, 0.5].map(|gray| Material::unlit(Vec3::splat(gray)));
        let bright = add(&mut scene, &sheet(), bright, small);
        add(&mut scene, &sheet(), dark, small);
        Self {
            renderer,
            scene,
            bright,
        }
    }

    fn picture(&self) -> Picture {
        let mut picture = self.renderer.new_picture(SIZE, camera(0)).unwrap();
        picture.set_place_in_pixel(Some(Vec2::ZERO));
        picture.set_guides(Guides::Still).unwrap();
        picture
    }

    /// Puts the bright one where it is after some steps.
    fn show(&mut self, step: u32) {
        let object: Object = *self.scene.object(self.bright).unwrap();
        let mut to_world = object.to_world;
        to_world.translation = 0.13 * f64::from(step) * DVec3::X - 0.2 * DVec3::Z;
        let object = Object { to_world, ..object };
        self.scene.set_object(self.bright, object).unwrap();
    }
}

/// It moves as well.
fn camera(step: u32) -> Camera {
    let to_world = DAffine3::from_translation(dvec3(0.0, 0.11 * f64::from(step), 1.0));
    Camera::centered(to_world, Projection::Perspective, 1.0, 1.0)
}

#[test]
fn a_picture_of_several_moments_is_their_mean() {
    let mut stage = Stage::new();
    let mut exposed = stage.picture();
    let mut colors = vec![Vec3::ZERO; SIZE.element_product() as usize];
    let mut guides = colors.clone();
    let mut samples = 0;
    // The second time around it has to forget the first.
    for round in 0..2 {
        samples = 0;
        colors.fill(Vec3::ZERO);
        guides.fill(Vec3::ZERO);
        for step in 0..4 {
            stage.show(step);
            // Another object, so that the tables of the scene are others as well.
            let away = DAffine3::from_translation(9.0 * DVec3::Z);
            add(&mut stage.scene, &sheet(), Material::default(), away);
            let more = step + 1;
            let Stage {
                renderer, scene, ..
            } = &mut stage;
            if step == 0 {
                exposed.set_camera(camera(step));
                renderer.finish(scene, &mut exposed, more).unwrap();
            } else {
                let before = exposed.edition();
                renderer
                    .expose(scene, &mut exposed, camera(step), more)
                    .unwrap();
                assert_ne!(exposed.edition(), before);
            }
            samples += more;
            assert_eq!(exposed.samples(), samples, "round {round}");

            let mut alone = stage.picture();
            alone.set_camera(camera(step));
            let Stage {
                renderer, scene, ..
            } = &mut stage;
            renderer.finish(scene, &mut alone, 1).unwrap();
            let add = |sums: &mut [Vec3], more_of: Vec<Vec3>| {
                assert!(more_of.iter().any(|color| *color != more_of[0]));
                for (sum, one) in sums.iter_mut().zip(more_of) {
                    *sum += more as f32 * one;
                }
            };
            add(&mut colors, alone.read_color().unwrap());
            add(&mut guides, alone.read_guide(Guide::SurfaceColor).unwrap());
        }
    }
    let ours = [
        exposed.read_color().unwrap(),
        exposed.read_guide(Guide::SurfaceColor).unwrap(),
    ];
    for (ours, sums) in ours.iter().zip([colors, guides]) {
        for (pixel, (ours, sum)) in ours.iter().zip(sums).enumerate() {
            let right = sum / samples as f32;
            assert!(
                ours.abs_diff_eq(right, 1e-5),
                "{pixel}: {ours}, not {right}"
            );
        }
        // Some pixels only had it for a while.
        let partly = |color: &&Vec3| (0.1..3.9).contains(&color.x);
        assert!(ours.iter().filter(partly).count() > 20);
    }

    // It keeps them only for as long as it gets new ones, even if those are none.
    let Stage {
        renderer, scene, ..
    } = &mut stage;
    renderer.expose(scene, &mut exposed, camera(3), 0).unwrap();
    assert_eq!(exposed.samples(), samples);
    stage.show(9);
    let Stage {
        renderer, scene, ..
    } = &mut stage;
    renderer.finish(scene, &mut exposed, 1).unwrap();
    assert_eq!(exposed.samples(), 1);
}

#[test]
fn what_is_left_out_is_so_at_all_moments() {
    let mut stage = Stage::new();
    let mut picture = stage.picture();
    picture.leave_out(&[Seen::Object(stage.bright)]);
    for step in 0..3 {
        stage.show(step);
        let Stage {
            renderer, scene, ..
        } = &mut stage;
        renderer.expose(scene, &mut picture, camera(0), 1).unwrap();
    }
    assert_eq!(picture.samples(), 3);
    let brightest = |colors: Vec<Vec3>| colors.iter().map(|color| color.x).fold(0.0, f32::max);
    assert!(brightest(picture.read_color().unwrap()) < 4.0);

    picture.leave_out(&[]);
    let Stage {
        renderer, scene, ..
    } = &mut stage;
    renderer.finish(scene, &mut picture, 1).unwrap();
    assert_eq!(brightest(picture.read_color().unwrap()), 4.0);
}

/// Then all of the picture has to be drawn again.
#[test]
fn a_picture_that_got_lost_starts_over() {
    let mut stage = Stage::new();
    let mut picture = stage.picture();
    let Stage {
        renderer, scene, ..
    } = &mut stage;
    renderer.finish(scene, &mut picture, 3).unwrap();
    picture.lose_a_slice();
    let error = renderer.expose(scene, &mut picture, camera(1), 2);
    assert!(matches!(error, Err(Error::LostWork)), "{error:?}");
    assert_eq!(picture.samples(), 0);
    renderer.expose(scene, &mut picture, camera(1), 2).unwrap();
    assert_eq!(picture.samples(), 2);
}

/// Nobody could tell that some moments are not in it.
#[test]
fn a_picture_without_all_of_a_moment_starts_over() {
    let mut stage = Stage::new();
    let mut picture = stage.picture();
    let Stage {
        renderer, scene, ..
    } = &mut stage;
    renderer.finish(scene, &mut picture, 3).unwrap();
    let gray = Material::unlit(Vec3::splat(2.0));
    add(scene, &sheet(), gray, DAffine3::from_translation(-DVec3::Z));
    renderer.gpu.lose_uploads();
    let error = renderer.expose(scene, &mut picture, camera(1), 2);
    assert!(matches!(error, Err(Error::LostWork)), "{error:?}");
    assert_eq!(picture.samples(), 0);
    renderer.expose(scene, &mut picture, camera(1), 2).unwrap();
    assert_eq!(picture.samples(), 2);
}

/// It lacks what the card has no programs for yet, and a mean with that would stay wrong.
#[test]
fn a_provisional_picture_starts_over() {
    let mut stage = Stage::new();
    let mut picture = stage.picture();
    let Stage {
        renderer, scene, ..
    } = &mut stage;
    renderer.finish(scene, &mut picture, 3).unwrap();
    picture.set_provisional(true);
    renderer.expose(scene, &mut picture, camera(1), 2).unwrap();
    assert_eq!(picture.samples(), 2);
}
