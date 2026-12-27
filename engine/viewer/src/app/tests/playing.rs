//! Files with an animation.

use glam::dvec4;

use super::*;

/// The box goes from one side to the other in 24 frames.
const MOVING_ROOM: &str = "n3/room-moves.usda";
const PLAYING_CORNER: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/src/app/tests/corner-plays.usda"
);

const PLAYING_IN_SECONDS: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/src/app/tests/corner-plays-in-seconds.usda"
);

fn frame(window: &TestWindow) -> f64 {
    window.app.player.as_ref().unwrap().frame()
}

/// How far to the right the box is at a frame.
fn way(frame: f64) -> f64 {
    0.6 - 0.8 * (frame - 1.0) / 23.0
}

#[test]
fn a_scene_plays_in_its_own_time() {
    let mut window = TestWindow::open(MOVING_ROOM);
    window.settle(1);
    assert_eq!(frame(&window), 1.0);
    let start = window.middle_of(BOX);
    let play = window.text("Play");
    window.click(play);
    let began = window.time;
    window.frames(30);
    window.text("Pause");
    let passed = (window.time - began) * 24.0;
    assert_eq!(frame(&window), 1.0 + passed.floor());
    // The card may be some pictures behind, but it must have shown others by now.
    let world = window.app.world.as_mut().unwrap();
    let place = world.stage().place_of(BOX).unwrap().translation;
    assert!(place.x < way(1.0));

    window.click(play);
    let stopped = frame(&window);
    window.settle(1);
    window.text("Play");
    assert_eq!(frame(&window), stopped);
    let place = place_of(&mut window, BOX);
    assert!((place.x - way(stopped)).abs() < 1e-6, "{place}");
    assert!(window.middle_of(BOX).x < start.x - 20.0);
}

/// All its pictures but the first and the last are between two of its frames.
#[test]
fn a_file_that_counts_in_seconds_plays_as_well() {
    let mut window = TestWindow::open(PLAYING_IN_SECONDS);
    window.settle(1);
    let play = window.text("Play");
    window.click(play);
    let began = window.time;
    window.frames(30);
    let pictures = ((window.time - began) * 24.0).floor();
    assert!((frame(&window) - pictures / 24.0).abs() < 1e-9);

    window.click(play);
    let stopped = frame(&window);
    window.frames(10);
    assert_eq!(frame(&window), stopped);
    // The bar shows two digits, and the picture after the first one is at 0.0417.
    for picture in [1.0, 5.0, 23.0] {
        let shown = (picture / 24.0 * 100.0_f64).round() / 100.0;
        window.app.player.as_mut().unwrap().show(shown);
        window.frames(2);
        assert!((frame(&window) - picture / 24.0).abs() < 1e-9, "{shown}");
    }
}

#[test]
fn a_hand_goes_to_any_frame() {
    let mut window = TestWindow::open(MOVING_ROOM);
    window.settle(1);
    let rail = window.text("Play") + vec2(100.0, 0.0);
    window.drag(rail, vec2(600.0, 0.0));
    window.settle(1);
    assert_eq!(frame(&window), 24.0);
    assert!((place_of(&mut window, BOX).x - way(24.0)).abs() < 1e-6);

    // It stays there while the hand does, and plays on from there.
    let play = window.text("Play");
    window.click(play);
    window.press(rail);
    let held = frame(&window);
    window.frames(60);
    assert_eq!(frame(&window), held);
    window.release(rail);
    window.frames(10);
    assert!(frame(&window) > held);
}

#[test]
fn the_view_goes_with_its_camera_until_somebody_looks_around() {
    let mut window = TestWindow::open(PLAYING_CORNER);
    // Where it is, and the exposure of its picture.
    let look = |window: &TestWindow| {
        let eye = window.app.view.camera(MIDDLE).to_world.translation;
        eye.extend(window.app.look(1.0).exposure.into())
    };
    window.app.look_through("/Corner/Dim");
    window.settle(1);
    let first = dvec4(0.0, 1.0, 2.0, -3.0);
    assert!(look(&window).abs_diff_eq(first, 1e-6));
    let rail = window.text("Play") + vec2(100.0, 0.0);
    window.drag(rail, vec2(600.0, 0.0));
    window.settle(1);
    let last = dvec4(2.0, 1.0, 2.0, -5.0);
    assert!(look(&window).abs_diff_eq(last, 1e-6));

    window.drag(pos2(260.0, 200.0), vec2(30.0, 0.0));
    window.settle(1);
    let before = look(&window);
    assert!(!before.abs_diff_eq(last, 0.1));
    window.drag(rail, vec2(-100.0, 0.0));
    window.settle(1);
    assert!(frame(&window) < 10.0);
    assert_eq!(look(&window), before);
}

/// It is held only as long as somebody holds it, or has put it somewhere.
#[test]
fn what_is_taken_back_plays_on() {
    let mut window = TestWindow::open(MOVING_ROOM);
    window.settle(1);
    let at = window.middle_of(BOX);
    window.click(at);
    let hand = at + vec2(0.0, -40.0);
    for is_let_go in [false, true] {
        window.press(at);
        window.frame([Event::PointerMoved(hand)]);
        if is_let_go {
            window.release(hand);
            assert!(place_of(&mut window, BOX).y > 0.1);
            window.key(Modifiers::COMMAND, Key::Z);
        } else {
            window.key(Modifiers::NONE, Key::Escape);
            window.release(hand);
        }
        for frame in [24.0, 1.0] {
            window.app.player.as_mut().unwrap().show(frame);
            let place = place_of(&mut window, BOX);
            assert!((place.x - way(frame)).abs() < 1e-6, "{place}");
        }
    }
}

#[test]
fn a_file_without_an_animation_has_nothing_to_play() {
    let mut window = TestWindow::open(ROOM);
    window.settle(1);
    assert!(!window.has_text("Play"));
}
