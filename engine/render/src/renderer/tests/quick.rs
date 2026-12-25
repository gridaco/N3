//! What pictures leave out that are only looked at for a moment.

use super::*;
use crate::LivePicture;
use crate::picture::Exposed;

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

/// A picture of that. It has moved for a while, so one slice holds all of a quick picture by now.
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
        draw(renderer, scene, &mut live, into_the_box(away, step), 1.0);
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
        // From far away, only a few paths meet the box, and none of them goes on.
        for (away, on_box) in [(2.0, 10_000..50_000), (50.0, 20..60)] {
            let mut live = moving_picture(&mut renderer, &mut scene, away, 100);
            let quick = live.quick().unwrap();
            let hits = quick.read_first_hits().unwrap();
            let hits = hits.iter().filter(|hit| hit.seen.is_some()).count();
            assert!(on_box.contains(&hits), "{hits}");
            let colors = quick.read_color().unwrap();
            assert!(colors.iter().all(|color| color.max_element() < 0.500_001));
            let ended = colors.iter().filter(|color| color.x < 0.499).count();
            let least = if away > 2.0 { hits / 2 } else { 1 };
            let most = 64 * quick.samples() as usize;
            assert!(
                (least..most).contains(&ended),
                "{search:?}, {away}: {ended}"
            );

            while live.full().is_none() {
                let budget = Duration::from_millis(10);
                advance(&mut renderer, &mut scene, &mut live, budget);
            }
            let colors = live.full().unwrap().read_color().unwrap();
            assert!(largest_error(&colors, right) < 1e-6);
        }
    }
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
