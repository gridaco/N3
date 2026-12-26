//! What pictures leave out that are only looked at for a moment.

use super::materials::{add, made_of};
use super::*;
use crate::picture::Exposed;
use crate::{LivePicture, OpenPbr};

/// The size of a picture for while things move.
const QUICK: UVec2 = uvec2(256, 256);

/// Many bounces go by before light gets out of it, and no surface keeps any.
fn open_white_box(renderer: &Renderer) -> Scene {
    let mut mesh = cube();
    let lid = mesh.1.len() - 2;
    mesh.1.truncate(lid);
    let mut scene = scene_with(renderer, &mesh, None, Vec3::ONE, DAffine3::IDENTITY);
    scene.set_sky(Sky::even(Vec3::splat(0.5))).unwrap();
    scene
}

/// Looks into the box from so far away. Every `step` is another camera, but nobody sees it.
fn into_the_box(away: f64, step: u32) -> Camera {
    let shot = Shot {
        eye: away * dvec3(0.2, 1.0, 0.45),
        target: DVec3::ZERO,
        half_width: 0.4,
        size: 2 * QUICK,
    };
    Camera {
        near: 0.001 * step as f32,
        ..shot.camera()
    }
}

/// A picture of that. It has moved for a while and gets more time than it needs, so one slice holds
/// all of a quick picture by now. With just as much, there would be many small ones whenever the card
/// seems to be a little slower than the last time.
fn moving_picture(
    renderer: &mut Renderer,
    scene: &mut Scene,
    away: f64,
    bounces: u32,
) -> LivePicture {
    let mut live = renderer
        .new_live_picture(2 * QUICK, into_the_box(away, 0))
        .unwrap();
    live.set_bounces(bounces);
    for step in 0..10 {
        draw(renderer, scene, &mut live, into_the_box(away, step), 1.5);
    }
    live
}

/// Draws until there is a quick picture for this camera. Each call gets so many times what one
/// sample needs.
fn draw(
    renderer: &mut Renderer,
    scene: &mut Scene,
    live: &mut LivePicture,
    camera: Camera,
    times: f64,
) {
    let is_there = |live: &LivePicture| live.quick().is_some_and(|it| *it.camera() == camera);
    let needed = live.quick().map(Picture::time_after_a_change);
    let budget = needed.unwrap_or(Duration::from_millis(10)).mul_f64(times);
    live.set_camera(camera);
    while !is_there(live) {
        advance(renderer, scene, live, budget);
    }
}

/// Waits for the card, as a slow window would.
fn advance(renderer: &mut Renderer, scene: &mut Scene, live: &mut LivePicture, budget: Duration) {
    live.advance(renderer, scene, budget).unwrap();
    let everything = wgpu::PollType::wait_indefinitely();
    renderer.gpu.device.poll(everything).unwrap();
}

/// Every round takes its time, however few paths are left. So the last ones end when they are
/// fewer than one in 1,024. That only takes light away, and only from their own pixels. At rest,
/// none of it is missing.
#[test]
fn the_last_paths_of_a_quick_picture_end_early() {
    let right = Vec3::splat(0.5);
    for search in searches() {
        let mut renderer = renderer(search);
        let mut scene = open_white_box(&renderer);
        // From far away, only a few paths meet the box. They are not the last of many.
        for (away, on_box) in [(2.0, 10_000..50_000), (100.0, 5..20)] {
            let mut live = moving_picture(&mut renderer, &mut scene, away, 100);
            let quick = live.quick().unwrap();
            let hits = quick.read_first_hits().unwrap();
            let hits = hits.iter().filter(|hit| hit.seen.is_some()).count();
            assert!(on_box.contains(&hits), "{hits}");
            let colors = quick.read_color().unwrap();
            assert!(colors.iter().all(|color| color.max_element() < 0.500_001));
            let ended = colors.iter().filter(|color| color.x < 0.499).count();
            let as_expected = if away > 2.0 {
                ended == 0
            } else {
                (1..64 * quick.samples() as usize).contains(&ended)
            };
            assert!(as_expected, "{search:?}, {away}: {ended}");

            while live.full().is_none() {
                let budget = Duration::from_millis(10);
                advance(&mut renderer, &mut scene, &mut live, budget);
            }
            let colors = live.full().unwrap().read_color().unwrap();
            assert!(largest_error(&colors, right) < 1e-6);
        }
    }
}

/// Most paths can end soon, and all that go on can be in one small thing. It does not turn dark, as
/// long as it is no deeper than a hollow glass.
#[test]
fn small_things_with_long_paths_stay_bright() {
    for (panes, brightness) in [(2, 0.5), (4, 0.0)] {
        let mut renderer = renderer(RaySearch::default());
        let mut scene = renderer.new_scene().unwrap();
        scene.set_sky(Sky::even(Vec3::splat(0.5))).unwrap();
        // From below, one sees the sky through a tiny hole in a ceiling, and through the panes on it.
        for (x, z) in [(1.0, 0.0), (-1.0, 0.0), (0.0, 1.0), (0.0, -1.0)] {
            let place = DAffine3::from_translation(5.008 * dvec3(x, 0.0, z));
            let size = DAffine3::from_scale(dvec3(10.0, 0.01, 10.0));
            let white = Material::matte(Vec3::splat(0.9));
            add(&mut scene, &cube(), white, place * size);
        }
        for pane in 0..panes {
            let place = DAffine3::from_translation(0.1 * f64::from(pane + 1) * DVec3::Y);
            let size = DAffine3::from_scale(dvec3(0.5, 0.01, 0.5));
            add(&mut scene, &cube(), clear(), place * size);
        }
        wait_for_programs(&mut renderer, &mut scene, into_the_box(-2.0, 0));
        let live = moving_picture(&mut renderer, &mut scene, -2.0, 100);
        let quick = live.quick().unwrap();
        assert!(!quick.is_provisional());
        let colors = quick.read_color().unwrap();
        let through = colors[colors.len() / 2 + QUICK.x as usize / 2];
        assert!((through.x - brightness).abs() < 1e-3, "{panes}: {through}");
    }
}

/// Paths below the skin of something take part in the same rounds as all others. As long as there
/// are many of either kind, all go on.
#[test]
fn paths_below_the_skin_count_as_well() {
    let wax = made_of(OpenPbr {
        subsurface_weight: 1.0,
        subsurface_color: Vec3::ONE,
        subsurface_radius: 0.001,
        specular_weight: 0.0,
        ..Default::default()
    });
    for search in searches() {
        let mut renderer = renderer(search);
        let mut scene = renderer.new_scene().unwrap();
        scene.set_sky(Sky::even(Vec3::splat(0.5))).unwrap();
        // One half of the picture shows wax behind three panes. In the other half, all paths leave
        // after their first stop, and none of them comes back to the panes.
        let half = |side: f64, height: f64| {
            let place = DAffine3::from_translation(dvec3(5.0 * side, height, 0.0));
            place * DAffine3::from_scale(dvec3(10.0, 0.01, 10.0))
        };
        add(&mut scene, &cube(), clear(), half(-1.0, 0.1));
        add(&mut scene, &cube(), clear(), half(-1.0, 0.2));
        add(&mut scene, &cube(), clear(), half(-1.0, 0.3));
        add(&mut scene, &cube(), wax.clone(), half(-1.0, 0.0));
        let gray = Material::matte(Vec3::splat(0.2));
        add(&mut scene, &cube(), gray, half(1.0, 0.4));
        wait_for_programs(&mut renderer, &mut scene, into_the_box(2.0, 0));
        let on_wax = |picture: &Picture| {
            assert!(!picture.is_provisional());
            let hits = picture.read_first_hits().unwrap();
            let pane = hits[hits.len() / 2].seen;
            assert!(pane.is_some());
            let colors = picture.read_color().unwrap().into_iter().zip(hits);
            let on_wax = colors.filter(|(_, hit)| hit.seen == pane);
            let on_wax: Vec<f32> = on_wax.map(|(color, _)| color.y).collect();
            assert!(on_wax.len() > 20_000, "{}", on_wax.len());
            on_wax.iter().sum::<f32>() / on_wax.len() as f32
        };
        let live = moving_picture(&mut renderer, &mut scene, 2.0, 100);
        let quick = on_wax(live.quick().unwrap());
        // It follows every path to its end.
        let mut patient = renderer.new_picture(QUICK, into_the_box(2.0, 0)).unwrap();
        patient.set_bounces(100);
        renderer.finish(&mut scene, &mut patient, 4).unwrap();
        let right = on_wax(&patient);
        assert!(
            (quick / right - 1.0).abs() < 0.01,
            "{search:?}: {quick}, {right}"
        );
    }
}

/// Glass that light goes through as if it was not there. It meets every side of it all the same.
fn clear() -> Material {
    made_of(OpenPbr {
        transmission_weight: 1.0,
        specular_ior: 1.0,
        ..Default::default()
    })
}

/// Until then, everything is matte.
fn wait_for_programs(renderer: &mut Renderer, scene: &mut Scene, camera: Camera) {
    let mut picture = renderer.new_picture(uvec2(8, 8), camera).unwrap();
    renderer.finish(scene, &mut picture, 1).unwrap();
}

/// Another sample for only some of the pixels would take almost as long as for all of them.
#[test]
fn a_quick_picture_has_only_whole_samples() {
    let mut renderer = renderer(RaySearch::default());
    let mut scene = open_white_box(&renderer);
    // With few bounces, there would be enough time to begin with another sample.
    let mut live = moving_picture(&mut renderer, &mut scene, 2.0, 4);
    let mut samples = Vec::new();
    for (step, times) in [0.5, 1.5, 2.5, 3.5, 4.5].into_iter().enumerate() {
        let camera = into_the_box(2.0, 10 + step as u32);
        draw(&mut renderer, &mut scene, &mut live, camera, times);
        let quick = live.quick().unwrap();
        let film: Vec<Exposed> = renderer.gpu.read(quick.film()).unwrap();
        let all = quick.samples();
        let is_whole = |pixel: &Exposed| u32::from(pixel.samples) == all;
        assert!(film.iter().all(is_whole), "{times}, {all}");
        samples.push(quick.samples());
    }
    assert!(samples[0] == 1 && samples[4] > 1, "{samples:?}");
}
