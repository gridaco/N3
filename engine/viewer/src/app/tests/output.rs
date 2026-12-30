//! The same room at the same time, with the same camera, sample count and exposure.

use super::*;
use crate::film::{self, Order, Printer, SAMPLES, tests::Temporary};
use n3_live::Cleaner;
use n3_render::Guides;

const MOVING: &str = "n3/room-moves.usda";

// A live tile can have more samples than the displayed minimum. Its primary hits are
// deterministic, though. Freeze the same scene and view at exactly 64 samples for color.
fn fixed_view(app: &mut App) -> Vec<u8> {
    let size = app.size();
    let camera = app.view.camera(size);
    let exposure = app.look(1.0).exposure;
    let live = app.canvas.as_ref().unwrap().full().unwrap();
    assert_eq!(live.camera(), &camera);
    assert_eq!(live.size(), size);
    assert!(!live.is_provisional());
    assert_eq!(live.broken_samples(), 0);
    let scene = &mut app.world.as_mut().unwrap().scene;
    let mut fixed = app.renderer.new_picture(size, camera).unwrap();
    fixed.set_guides(Guides::Still).unwrap();
    app.renderer.finish(scene, &mut fixed, SAMPLES).unwrap();
    assert_eq!(fixed.samples(), SAMPLES);
    assert!(!fixed.is_provisional());
    assert_eq!(fixed.broken_samples(), 0);
    let hits = fixed.read_first_hits().unwrap();
    assert_eq!(hits.len(), (size.x * size.y) as usize);
    assert!(hits == live.read_first_hits().unwrap());
    let parts = &app.selected.as_ref().unwrap().parts;
    let mask = fixed.read_mask(parts).unwrap();
    assert!(mask.contains(&1.0) && mask.contains(&0.0));
    for (hit, covered) in hits.iter().zip(mask) {
        assert_eq!(
            covered == 1.0,
            hit.seen.is_some_and(|id| parts.contains(&id))
        );
    }
    let mut cleaner = Cleaner::new(&app.device, &app.queue, &crate::bundle::intel()).unwrap();
    let clean = cleaner.clean(&mut app.renderer, &fixed).unwrap();
    Printer::new(&app.device, &app.queue)
        .print(&clean, exposure)
        .unwrap()
}

fn render(window: &mut TestWindow, path: &Path) {
    window.app.render_still(path.to_owned());
    assert!(window.app.is_rendering(), "{:?}", window.app.export);
    for _ in 0..=SAMPLES {
        let update = window.frame([]);
        assert!(update.again.is_zero());
        if !window.app.is_rendering() {
            break;
        }
    }
    assert_eq!(window.app.export, Some(Ok(path.to_owned())));
    window.frame([]);
    assert!(!window.has_text("Rendering PNG"));
}

#[test]
fn a_still_from_the_window_matches_a_sharp_film_frame_without_overlays() {
    let folder = Temporary::new("inspector");
    let files = [MOVING, ROOM, "n3/shapes.usda"].map(fixture);
    let before = files.each_ref().map(|file| std::fs::read(file).unwrap());
    let mut window = TestWindow::open(MOVING);
    window.target = Target::new(uvec2(560, 360));
    window.settle(8);
    let at = window.middle_of(BOX);
    window.click(at);
    let size = window.app.size();
    for frame in [1.0, 24.0] {
        window.app.player.as_mut().unwrap().show(frame);
        window.settle(16);
        assert_eq!(selected(&window), Some(BOX));
        assert_eq!(window.app.camera.as_deref(), Some(CAMERA));
        let place = window.middle_of(BOX);
        let depth = window
            .app
            .canvas
            .as_ref()
            .unwrap()
            .depth_at(place_in(
                Rect::from_min_size(Pos2::ZERO, vec2(size.x as f32, size.y as f32)),
                place,
            ))
            .unwrap()
            .unwrap();
        // Camera at Z = 4.2. Each box is 0.6 m wide, rotated 17 degrees around Y.
        assert!((3.4..4.3).contains(&depth), "{depth}");
        let png = folder.0.join(format!("still-{frame}.png"));
        window.app.exposure = -0.5;
        let view = fixed_view(&mut window.app);
        render(&mut window, &png);
        let order = Order {
            scene: fixture(MOVING),
            film: folder.0.join(format!("frame-{frame}")),
            camera: Some(CAMERA.to_owned()),
            size: Some(size),
            first_frame: Some(frame),
            last_frame: Some(frame),
            pictures_a_second: None,
            shutter: Some(0.0),
            samples: SAMPLES,
            exposure: Some(-0.5),
        };
        let mut news = Vec::new();
        film::make(&order, &mut |item| news.push(item)).unwrap();
        assert_eq!(news, [film::News::Done(1, 1)]);
        let still = image::open(&png).unwrap().into_rgb8();
        assert_eq!(view.len(), 4 * (size.x * size.y) as usize);
        assert!(
            still
                .pixels()
                .zip(view.as_chunks::<4>().0)
                .all(|(a, b)| a.0 == b[..3])
        );
        let film = image::open(order.film.join("0001.png"))
            .unwrap()
            .into_rgb8();
        assert_eq!(still.dimensions(), (size.x, size.y));
        assert_eq!(
            still
                .pixels()
                .zip(film.pixels())
                .filter(|(a, b)| a != b)
                .count(),
            0
        );
        assert!(still.pixels().any(|p| p[0] > 160));
        if frame == 24. {
            window.key(Modifiers::NONE, Key::Slash);
            window.app.look_through(CAMERA);
            window.settle(4);
            window.app.exposure = -0.5;
            assert!(window.app.local.is_some());
            assert!(!window.shows(|path| path != BOX));
            window.key(Modifiers::NONE, Key::Enter);
            window.key(Modifiers::ALT, Key::Z);
            window.key(Modifiers::COMMAND, Key::A);
            window.frames(2);
            assert_eq!(window.app.vertices.as_ref().unwrap().selected.len(), 8);
            assert!(window.app.xray);
            window.app.display.shading = n3_render::Shading::Wireframe;
            window.app.display.grid = true;
            window.app.display.edges = true;
            window.frames(3);
            assert!(window.app.display.wires.is_some());
            let local = folder.0.join("local.png");
            render(&mut window, &local);
            assert!(image::open(local).unwrap().into_rgb8() == still);
            assert!(window.app.world.as_ref().unwrap().stage().session_empty());
            assert!(window.app.local.is_some());
        }
    }
    for (file, bytes) in files.iter().zip(before) {
        assert!(
            std::fs::read(file).unwrap() == bytes,
            "changed {}",
            file.display()
        );
    }
}

#[test]
fn export_is_explicit_cancelable_and_never_overwrites_a_file() {
    let folder = Temporary::new("cancel");
    let mut window = TestWindow::open(ROOM);
    window.settle(4);
    let button = window.text("Render PNG");
    window.press(button);
    let release = Event::PointerButton {
        pos: button,
        button: egui::PointerButton::Primary,
        pressed: false,
        modifiers: Modifiers::NONE,
    };
    assert!(window.frame([release]).wants_still);
    let path = folder.0.join("image.png");
    window.app.render_still(path.clone());
    window.frames(3);
    window.text("Cancel");
    window.key(Modifiers::NONE, Key::Escape);
    assert!(!window.app.is_rendering());
    assert!(!path.exists());
    window.frames(2);
    window.app.render_still(fixture(ROOM));
    assert!(matches!(window.app.export, Some(Err(_))));
    std::fs::write(&path, b"an earlier picture").unwrap();
    window.app.render_still(path.clone());
    assert!(matches!(window.app.export, Some(Err(_))));
    assert_eq!(std::fs::read(path).unwrap(), b"an earlier picture");
}

#[test]
fn render_settings_are_transient_and_can_use_the_stages_resolution() {
    let folder = Temporary::new("stage-size");
    let mut window = TestWindow::open(ROOM);
    window.target = Target::new(uvec2(1100, 680));
    window.settle(4);
    window.click(window.text("Render settings"));
    window.frames(15);
    window.click(window.text("Use stage size"));
    window.frames(2);
    assert!(window.app.use_stage_size);
    let samples = window
        .app
        .texts
        .iter()
        .find(|(t, _)| t == "64")
        .unwrap()
        .1
        .center();
    window.click(samples);
    window.frames(2);
    let sixteen = window
        .app
        .texts
        .iter()
        .find(|(t, _)| t == "16")
        .unwrap()
        .1
        .center();
    window.click(sixteen);
    window.frames(2);
    assert_eq!(window.app.still_samples, 16);
    let path = folder.0.join("stage.png");
    render(&mut window, &path);
    assert_eq!(image::image_dimensions(path).unwrap(), (960, 540));
    assert_eq!(window.app.size(), uvec2(580, 680));
    window.dropped = Some(fixture(CORNER));
    window.frames(2);
    assert!(!window.app.use_stage_size);
}
