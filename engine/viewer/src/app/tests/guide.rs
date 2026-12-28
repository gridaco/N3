//! Replay the inspector guide. With N3_INSPECTOR_CAPTURE, keep the actual offscreen
//! window as a still and a 60 Hz RGB stream, including every intermediate frame.

use super::*;

const WINDOW: UVec2 = uvec2(1280, 760);

fn snapshot(window: &TestWindow, directory: &Option<PathBuf>, name: &str) {
    if let Some(directory) = directory {
        let frame = window.target.read();
        image::save_buffer(
            directory.join(name),
            bytemuck::cast_slice(&frame),
            WINDOW.x,
            WINDOW.y,
            image::ExtendedColorType::Rgb8,
        )
        .unwrap();
    }
}

#[test]
fn inspect_room_moving() {
    let capture = std::env::var_os("N3_INSPECTOR_CAPTURE").map(PathBuf::from);
    // Exercise the same two files in the checkout or beside a moved executable.
    crate::bundle::locate().unwrap();
    let scenes = crate::bundle::samples().unwrap_or_else(|| fixture("n3"));
    let mut window = TestWindow::open(scenes.join("artwork.usda").to_str().unwrap());
    window.app.samples = Some(scenes);
    window.target = Target::new(WINDOW);
    window.settle(16);
    window.text("artwork.usda");
    if let Some(folder) = &capture {
        std::fs::create_dir_all(folder).unwrap();
        window.recording = Some(std::fs::File::create(folder.join("guide.rgb")).unwrap());
        window.frames(48);
    }
    snapshot(&window, &capture, "artwork.png");
    window.click(window.text("Room Moving"));
    window.frames(2);
    window.settle(16);
    window.text("room-moves.usda");
    window.click(window.text("ShortBox"));
    window.settle(24);
    assert_eq!(selected(&window), Some(BOX));
    window.text("0.6000 m");
    if capture.is_some() {
        window.frames(48);
    }
    snapshot(&window, &capture, "inspector.png");
    let from = window.middle_of(BOX);
    window.click(window.text("Play"));
    window.frames(36);
    window.click(window.text("Pause"));
    window.settle(8);
    assert!(window.middle_of(BOX).x < from.x);
    if capture.is_some() {
        window.frames(36);
    }
    let rail = window.text("Play") + vec2(140.0, 0.0);
    window.drag(rail, vec2(900.0, 0.0));
    window.settle(24);
    window.text("-0.2000 m");
    assert_eq!(window.app.world.as_ref().unwrap().frame(), Some(24.0));
    assert_eq!(selected(&window), Some(BOX));
    assert!(window.app.world.as_ref().unwrap().missing().is_empty());
    assert!(window.app.can_render());
    if capture.is_some() {
        window.frames(60);
    }
    snapshot(&window, &capture, "last.png");
}
