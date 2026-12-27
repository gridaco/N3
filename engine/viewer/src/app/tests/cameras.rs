//! The cameras of a file, and looking around from there.

use super::*;
use crate::testing::PICTURE;

/// The cameras of [`CORNER`].
const FAR: &str = "/Corner/Far";
const NEAR: &str = "/Corner/Near";
const DIM: &str = "/Corner/Dim";

/// What the picture shows at a place of the window.
fn point_at(window: &TestWindow, at: Pos2) -> DVec3 {
    let place = dvec2(at.x.into(), at.y.into()) / PICTURE.as_dvec2();
    let (eye, ahead) = window.app.view.sight(place, PICTURE);
    let canvas = window.app.canvas.as_ref().unwrap();
    let depth = canvas.depth_at(place).unwrap();
    eye + ahead * depth.expect("something is there")
}

/// Up to a few pixels, which are a centimeter or two.
#[track_caller]
fn assert_same_point(a: DVec3, b: DVec3) {
    assert!(a.abs_diff_eq(b, 0.05), "{a} {b}");
}

fn shown_exposure(window: &TestWindow) -> f32 {
    window.app.look(1.0).exposure
}

fn fitting_exposure(window: &TestWindow) -> f32 {
    let canvas = window.app.canvas.as_ref().unwrap();
    canvas.fitting_exposure().unwrap().unwrap()
}

#[test]
fn a_picture_is_as_bright_as_its_camera_wants_it() {
    let mut window = TestWindow::open(CORNER);
    window.settle(1);
    // This one says nothing, so the window chooses.
    let chosen = shown_exposure(&window);
    assert!(chosen < -4.0, "{chosen}");
    assert_near(chosen, fitting_exposure(&window));
    window.app.look_through(DIM);
    window.settle(1);
    assert_eq!(shown_exposure(&window), -3.0);
    let fit = window.text("Fit");
    window.click(fit);
    assert_near(shown_exposure(&window), chosen);
    window.app.look_through(NEAR);
    window.settle(1);
    assert_near(shown_exposure(&window), chosen);
}

/// Nobody knows in the dark how bright it will be.
#[test]
fn a_picture_that_begins_in_the_dark_gets_its_exposure_with_the_light() {
    let mut window = TestWindow::open(DAWN);
    window.settle(1);
    assert_eq!(shown_exposure(&window), 0.0);
    // One more picture of the same.
    window.app.player.as_mut().unwrap().show(1.0);
    window.settle(1);
    assert_eq!(shown_exposure(&window), 0.0);
    window.app.player.as_mut().unwrap().show(2.0);
    window.settle(1);
    // The wall gives back all light, and now that is 0.05. 16 times as much is almost white.
    let chosen = shown_exposure(&window);
    assert_near(chosen, 4.0);
    // It does not change with every picture.
    window.app.player.as_mut().unwrap().show(1.0);
    window.settle(1);
    assert_eq!(shown_exposure(&window), chosen);
}

/// Every picture has other noise, which moves the exposure by a tenth of a stop or so.
#[track_caller]
fn assert_near(a: f32, b: f32) {
    assert!((a - b).abs() < 0.3, "{a} {b}");
}

#[test]
fn the_view_turns_around_what_its_middle_shows() {
    let mut window = TestWindow::open(CORNER);
    let middle = pos2(260.0, 200.0);
    // The file asks for its second camera, and nobody has to choose that one.
    assert_eq!(window.app.camera.as_deref(), Some(NEAR));
    for (camera, distance) in [(NEAR, 3.0), (FAR, 9.0)] {
        if window.app.camera.as_deref() != Some(camera) {
            window.app.look_through(camera);
        }
        window.settle(1);
        let before = point_at(&window, middle);
        assert_same_point(before, dvec3(0.0, 1.0, -1.0));
        window.drag(middle, vec2(30.0, 0.0));
        window.settle(1);
        assert_same_point(point_at(&window, middle), before);
        let eye = window.app.view.camera(PICTURE).to_world.translation;
        assert!((eye.distance(before) - distance).abs() < 0.05, "{eye}");
    }
}

#[test]
fn what_is_under_the_pointer_follows_it() {
    let mut window = TestWindow::open(ROOM);
    window.settle(1);
    // The box is nearer than what the middle shows.
    let at = window.middle_of(BOX);
    let held = point_at(&window, at);
    let hand = vec2(-60.0, 30.0);
    window.frame([space(true)]);
    window.drag(at, hand);
    window.frame([space(false)]);
    window.settle(1);
    assert_same_point(point_at(&window, at + hand), held);

    window.frame([Event::PointerMoved(at + hand), Event::Zoom(1.5)]);
    window.settle(1);
    assert_same_point(point_at(&window, at + hand), held);
}

fn space(pressed: bool) -> Event {
    Event::Key {
        key: Key::Space,
        physical_key: None,
        pressed,
        repeat: false,
        modifiers: Modifiers::NONE,
    }
}

#[test]
fn what_a_camera_cuts_off_is_there_for_who_looks_around() {
    let mut window = TestWindow::open(CORNER);
    window.app.look_through(FAR);
    window.settle(1);
    let is_pole = |path: &str| path == "/Corner/Pole";
    assert!(!window.shows(is_pole));
    window.drag(pos2(260.0, 200.0), vec2(-20.0, 0.0));
    window.settle(1);
    assert!(window.shows(is_pole));
}
