//! Exercise the viewport owners through the same input frames as the window.

use super::*;
use crate::view::Axis;
use egui::{PointerButton, Popup};
use winit::keyboard::{KeyCode, PhysicalKey};

pub(super) fn stroke(key: Key, pressed: bool) -> Event {
    Event::Key {
        key,
        physical_key: None,
        modifiers: Modifiers::NONE,
        pressed,
        repeat: false,
    }
}

#[test]
fn a_period_belongs_to_the_whole_gesture() {
    let mut w = TestWindow::open(ROOM);
    w.settle(2);
    let camera = w.app.camera.clone();
    let period = |pressed| stroke(Key::Period, pressed);
    w.frame([period(false)]);
    w.frame([period(true)]);
    let mut repeat = period(true);
    if let Event::Key { repeat, .. } = &mut repeat {
        *repeat = true;
    }
    w.frame([repeat]);
    assert_eq!(w.app.camera, camera);
    w.frame([Event::WindowFocused(false)]);
    w.frame([period(false)]);
    assert_eq!(w.app.camera, camera);
    w.app.exposure = 1.5;
    w.frames(2);
    w.click(w.text("1.5"));
    w.frames(1);
    assert!(w.app.is_typing);
    w.frame([period(true), Event::Text(".".to_owned())]);
    w.key(Modifiers::NONE, Key::Escape);
    w.frame([period(false)]);
    assert_eq!(w.app.camera, camera);
    w.click(w.text("View"));
    w.frames(2);
    assert!(Popup::is_any_open(w.app.context()));
    w.key(Modifiers::NONE, Key::Period);
    w.key(Modifiers::NONE, Key::Escape);
    w.frames(2);
    assert_eq!(w.app.camera, camera);
    w.frame([period(true)]);
    assert_eq!(w.app.camera, camera);
    w.frame([period(false)]);
    assert!(w.app.view.parallel());
    assert!(w.app.camera.is_none());
    w.frame([period(false)]);
    assert!(w.app.view.parallel());
}

#[test]
fn the_number_rows_and_the_compass_offer_distinct_routes() {
    let mut w = TestWindow::open(ROOM);
    w.settle(2);
    let camera = w.app.camera.clone();
    w.key(Modifiers::SHIFT, Key::Num2);
    assert_eq!(w.app.camera, camera);
    w.app.nav.duration_ms = 0;
    w.key(Modifiers::NONE, Key::Num1);
    assert!(!w.app.view.parallel());
    // Physical digits keep their place when the preceding click and
    // the number pad events arrive in the same native update.
    let pos = pos2(226., 204.);
    let button = |pressed| Event::PointerButton {
        pos,
        button: PointerButton::Primary,
        pressed,
        modifiers: Modifiers::NONE,
    };
    w.app.remember_key(4, PhysicalKey::Code(KeyCode::Numpad1));
    w.frame([
        Event::PointerMoved(pos),
        button(true),
        button(false),
        stroke(Key::Num1, true),
        stroke(Key::Num1, false),
    ]);
    assert_eq!(w.app.nav.plane, Some(Axis::Front));
    w.key(Modifiers::NONE, Key::Escape);
    w.frames(1);
    w.click(w.text("Z"));
    assert_eq!(w.app.nav.plane, Some(Axis::Back));
    w.click(w.text("3D"));
    assert!(!w.app.view.parallel());
    w.frames(2);
    let before = w.app.view.angle();
    w.click(w.text("Persp"));
    assert!(w.app.view.parallel());
    assert!(w.app.nav.plane.is_none());
    assert_eq!(w.app.view.angle(), before);
    let axis = w.text("X");
    w.drag(axis, vec2(-110., 66.));
    assert!(w.app.view.parallel());
    assert!(w.app.view.angle().dot(before).abs() < 0.97);
    assert!(selected(&w).is_none());
    w.app.remember_key(1, PhysicalKey::Code(KeyCode::Numpad6));
    let angle = w.app.view.angle();
    w.key(Modifiers::NONE, Key::Num6);
    let radians = 2. * angle.dot(w.app.view.angle()).abs().acos();
    assert!((radians - 15_f64.to_radians()).abs() < 1e-6);
    w.key(Modifiers::SHIFT, Key::Num1);
    assert!(w.app.view.parallel());
    assert!(w.app.view.angle().dot(View::default_angle()).abs() > 1. - 1e-9);
}

#[test]
fn pies_and_right_drags_do_not_fire_a_second_command() {
    let mut w = TestWindow::open(ROOM);
    w.settle(2);
    let at = pos2(240., 200.);
    w.click(at);
    let before = w.app.view;
    let path = selected(&w).unwrap().to_string();
    let pie = |pressed| stroke(Key::Backtick, pressed);
    for delta in [vec2(0., 0.), vec2(-53., 53.), vec2(55., 0.)] {
        w.frame([Event::PointerMoved(at), pie(true)]);
        w.frame([Event::PointerMoved(at + delta)]);
        assert_eq!(w.app.view, before);
        if delta.x > 0. {
            w.key(Modifiers::NONE, Key::Escape);
        }
        w.frame([pie(false)]);
        assert_eq!(w.app.view, before);
        assert_eq!(selected(&w), Some(path.as_str()));
    }
    w.frame([Event::PointerMoved(at), pie(true)]);
    w.frame([Event::PointerMoved(at + vec2(85., 0.))]);
    w.frame([pie(false)]);
    w.frames(9);
    assert_eq!(w.app.nav.plane, Some(Axis::Right));
    let right = |pressed| Event::PointerButton {
        pos: at,
        button: PointerButton::Secondary,
        pressed,
        modifiers: Modifiers::NONE,
    };
    w.frame([Event::PointerMoved(at)]);
    w.frame([right(true)]);
    w.frame([Event::PointerMoved(at + vec2(6., 0.))]);
    w.frame([Event::PointerMoved(at)]);
    w.frame([right(false)]);
    assert!(!Popup::is_any_open(w.app.context()));
    w.frame([right(true)]);
    w.frame([right(false)]);
    w.frames(2);
    assert!(Popup::is_any_open(w.app.context()));
    w.text("Frame selection");
}

#[test]
fn releasing_a_temporary_tool_consumes_the_rest_of_the_drag() {
    let mut w = TestWindow::open(ROOM);
    w.settle(2);
    let at = w.middle_of(BOX);
    let space = |pressed| stroke(Key::Space, pressed);
    w.held = Modifiers::ALT;
    w.frame([space(true)]);
    w.press(at);
    let before = w.app.view.angle();
    w.frame([Event::PointerMoved(at + vec2(-15., -8.))]);
    assert_eq!(w.app.view.angle(), before);
    let moved = w.app.view;
    w.frame([space(false)]);
    w.frame([Event::PointerMoved(at + vec2(80., 15.))]);
    w.release(at);
    assert_eq!(w.app.view, moved);
    assert_eq!(selected(&w), None);
    w.press(at);
    w.held = Modifiers::NONE;
    w.frame([]);
    w.release(at);
    assert_eq!(selected(&w), None);
    assert_eq!(w.app.view, moved);
}
