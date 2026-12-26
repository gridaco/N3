//! What pictures leave out that are only looked at for a moment.

use super::lights::unseen;
use super::materials::{add, made_of};
use super::*;
use crate::picture::Exposed;
use crate::{LightForm, LivePicture, OpenPbr};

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

/// A picture of that. It has moved for a while, so one slice holds all of a quick picture by now,
/// unless something else keeps the card busy.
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
        for (away, on_box) in [(2.0, 10_000..50_000), (100.0, 5..20)] {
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

/// Paths below the skin of something take part in the same rounds as all others. So there have to
/// be few of both together, and then all of them end.
#[test]
fn paths_below_the_skin_count_as_well() {
    // Most light comes out where it went in, also if this is thin.
    let wax = made_of(OpenPbr {
        subsurface_weight: 1.0,
        subsurface_color: Vec3::ONE,
        subsurface_radius: 0.0001,
        specular_weight: 0.0,
        ..Default::default()
    });
    let size = |x, y, z| DAffine3::from_scale(dvec3(x, y, z));
    let small = size(0.04, 0.001, 0.04);
    let sun = LightForm::Sun {
        direction: Vec3::NEG_Y,
        angle: 1.0,
    };
    // The colors of the pixels that show the first thing.
    let on_first = |live: &LivePicture| {
        let quick = live.quick().unwrap();
        assert!(!quick.is_provisional());
        let hits = quick.read_first_hits().unwrap();
        let first = hits[hits.len() / 2 + QUICK.x as usize / 2].seen;
        assert!(first.is_some());
        let colors = quick.read_color().unwrap().into_iter().zip(hits);
        let on_first = colors.filter(|(_, hit)| hit.seen == first);
        on_first.map(|(color, _)| color).collect::<Vec<_>>()
    };
    for search in searches() {
        let mut renderer = renderer(search);
        // A few paths meet something matte. The many others are below the wax behind it, and then
        // all of them go on.
        let mut scene = renderer.new_scene().unwrap();
        scene.set_sky(Sky::even(Vec3::splat(0.5))).unwrap();
        add(&mut scene, &cube(), Material::matte(Vec3::ONE), small);
        let below = DAffine3::from_translation(-DVec3::Y) * size(20.0, 1.0, 20.0);
        add(&mut scene, &cube(), wax.clone(), below);
        // Until its programs are ready, wax is only matte.
        let small_picture = renderer.new_picture(uvec2(8, 8), into_the_box(2.0, 0));
        let mut small_picture = small_picture.unwrap();
        renderer.finish(&mut scene, &mut small_picture, 1).unwrap();
        let live = moving_picture(&mut renderer, &mut scene, 2.0, 100);
        let colors = on_first(&live);
        assert!((20..60).contains(&colors.len()), "{}", colors.len());
        let dark = colors.iter().filter(|color| color.x < 0.1).count();
        assert!(dark < colors.len() / 4, "{search:?}: {dark}");

        // Only those few are there, and below the skin. Nobody waits for them. On a busy card, a
        // picture comes in many slices, and they are not few for one of those. So this may take
        // some attempts.
        let mut scene = renderer.new_scene().unwrap();
        scene.add_light(unseen(sun, Vec3::ONE)).unwrap();
        add(&mut scene, &cube(), wax.clone(), small);
        let mut live = moving_picture(&mut renderer, &mut scene, 5.0, 100);
        let nobody_waits = (10..40).any(|step| {
            draw(
                &mut renderer,
                &mut scene,
                &mut live,
                into_the_box(5.0, step),
                1.0,
            );
            let colors = on_first(&live);
            assert!((2..10).contains(&colors.len()), "{}", colors.len());
            colors.iter().all(|color| *color == Vec3::ZERO)
        });
        assert!(nobody_waits, "{search:?}");
        while live.full().is_none() {
            let budget = Duration::from_millis(10);
            advance(&mut renderer, &mut scene, &mut live, budget);
        }
        let colors = live.full().unwrap().read_color().unwrap();
        assert!(colors.iter().any(|color| *color != Vec3::ZERO));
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
