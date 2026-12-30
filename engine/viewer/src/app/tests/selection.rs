//! App-level input, names and renderer visibility in the same evaluation.

use super::*;

const TALL: &str = "/Room/TallBox";

fn wide(scene: &str) -> TestWindow {
    let mut w = TestWindow::open(scene);
    w.target = Target::new(uvec2(1160, 680));
    w.settle(4);
    w
}

#[test]
fn hover_is_independent_and_shift_toggles_the_active_prim() {
    let mut w = wide(ROOM);
    let short = w.middle_of(BOX);
    let tall = w.middle_of(TALL);
    let edition = |w: &TestWindow| w.app.canvas.as_ref().unwrap().edition();
    let before = edition(&w);
    w.frame([Event::PointerMoved(short)]);
    assert_eq!(w.app.hover.path.as_deref(), Some(BOX));
    assert_eq!(selected(&w), None);
    let at = w.text("TallBox");
    w.frame([Event::PointerMoved(at)]);
    assert_eq!(w.app.hover.path.as_deref(), Some(TALL));
    assert_eq!(w.app.hover.parts, w.app.world.as_ref().unwrap().parts(TALL));
    assert_eq!(edition(&w), before);
    w.click(short);
    w.held = Modifiers::SHIFT;
    w.click(tall);
    assert_eq!(selected(&w), Some(TALL));
    let group = w.app.selected.as_ref().unwrap();
    assert_eq!(group.paths, [BOX, TALL]);
    assert_eq!(group.spans.len(), 2);
    assert_eq!(group.parts.len(), 2);
    w.frame([Event::PointerGone]);
    assert_eq!(w.app.hover.path, None);
    assert_eq!(selected(&w), Some(TALL));
    w.click(at);
    assert_eq!(selected(&w), Some(BOX));
    w.held = Modifiers::NONE;
    w.click(w.text("Camera"));
    assert!(w.app.selected.as_ref().unwrap().parts.is_empty());
}

#[test]
fn boxes_cancel_commit_and_extend_without_moving_the_camera() {
    let mut w = wide(ROOM);
    let view = w.app.view;
    let short = w.middle_of(BOX);
    let tall = w.middle_of(TALL);
    w.click(short);
    w.click(w.text("Box"));
    assert!(w.app.hands.box_tool);
    let by = vec2(6., 6.);
    let (from, to) = (tall - by, tall + by);
    w.quick_drag(from, to);
    assert_eq!(selected(&w), Some(TALL));
    assert_eq!(w.app.view, view);
    w.click(short);
    for key in [Key::Escape, Key::Enter] {
        w.press(from);
        w.frame([Event::PointerMoved(to)]);
        assert!(w.app.hands.marquee.is_some());
        assert_eq!(selected(&w), Some(BOX));
        assert_eq!(w.app.hover.path, None);
        w.key(Modifiers::NONE, key);
        w.release(to);
        assert!(w.app.hands.marquee.is_none());
        assert_eq!(
            selected(&w),
            Some(if key == Key::Escape { BOX } else { TALL })
        );
    }
    w.held = Modifiers::SHIFT;
    w.drag(short - by, by * 2.);
    assert_eq!(w.app.selected.as_ref().unwrap().paths, [TALL, BOX]);
    assert_eq!(w.app.view, view);
    w.held = Modifiers::ALT;
    w.drag(short, vec2(25., 7.));
    assert_ne!(w.app.view, view);
    assert_eq!(selected(&w), Some(BOX));
}

#[test]
fn visible_path_order_wraps_and_stays_inside_local_view() {
    let mut w = wide(ROOM);
    let original = w.app.view;
    w.key(Modifiers::NONE, Key::Slash);
    assert!(w.app.local.is_none());
    let at = w.middle_of(BOX);
    w.click(at);
    w.key(Modifiers::COMMAND, Key::A);
    let paths = w.app.selected.as_ref().unwrap().paths.clone();
    assert!(paths.len() >= 4, "{paths:?}");
    assert!(paths.is_sorted());
    w.key(Modifiers::NONE, Key::Tab);
    assert_eq!(selected(&w), Some(paths[0].as_str()));
    w.key(Modifiers::SHIFT, Key::Tab);
    assert_eq!(selected(&w), paths.last().map(String::as_str));
    w.click(at);
    w.key(Modifiers::NONE, Key::Slash);
    w.settle(4);
    assert!(w.app.local.is_some());
    assert_eq!(selected(&w), Some(BOX));
    assert!(w.shows(|p| p == BOX));
    assert!(!w.shows(|p| p != BOX));
    w.key(Modifiers::COMMAND, Key::A);
    assert_eq!(w.app.selected.as_ref().unwrap().paths, [BOX]);
    w.target = Target::new(uvec2(1080, 640));
    w.settle(4);
    assert!(!w.shows(|p| p != BOX));
    w.click(w.text("Exit Local"));
    w.settle(4);
    assert!(w.app.local.is_none());
    assert_eq!(w.app.camera.as_deref(), Some(CAMERA));
    assert_eq!(w.app.view, original);
    assert!(w.shows(|p| p == TALL));
    assert_eq!(selected(&w), Some(BOX));
}

#[test]
fn a_local_subject_can_disappear_and_return_without_leaking_its_neighbors() {
    let mut w = wide(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/src/app/tests/visibility.usda"
    ));
    let at = w.middle_of(BOX);
    w.click(at);
    w.key(Modifiers::NONE, Key::Slash);
    for time in [2., 3.] {
        w.app.player.as_mut().unwrap().show(time);
        w.settle(3);
        assert_eq!(selected(&w), Some(BOX));
        let sel = w.app.selected.as_ref().unwrap();
        assert_eq!(sel.spans.len(), usize::from(time == 3.));
        assert_eq!(sel.parts.len(), sel.spans.len());
        assert!(!w.shows(|p| p != BOX));
        assert_eq!(w.shows(|p| p == BOX), time == 3.);
    }
}

#[test]
fn rulers_follow_the_evaluated_box_in_place_and_leave_the_image_alone() {
    let mut w = wide("n3/room-moves.usda");
    let at = w.middle_of(BOX);
    w.click(at);
    w.app.nav.duration_ms = 0;
    w.key(Modifiers::NONE, Key::Num2);
    w.settle(6);
    let (view, area) = (w.app.view, w.app.area);
    let edition = w.app.canvas.as_ref().unwrap().edition();
    w.key(Modifiers::SHIFT, Key::R);
    w.frames(2);
    assert!(w.app.rulers_visible());
    w.text("mm");
    assert_eq!((w.app.view, w.app.area), (view, area));
    assert_eq!(edition, w.app.canvas.as_ref().unwrap().edition());
    for (frame, x) in [(1., 0.6), (24., -0.2)] {
        w.app.player.as_mut().unwrap().show(frame);
        w.settle(4);
        let subject = w.app.selected.as_ref().unwrap().spans[0];
        assert!((subject.center().x - x).abs() < 1e-6, "{subject:?}");
        w.key(Modifiers::SHIFT, Key::Num2);
        w.settle(2);
        assert!((w.app.view.center().x - x).abs() < 1e-6);
    }
    w.key(Modifiers::NONE, Key::Period);
    w.frames(2);
    assert!(!w.app.rulers_visible());
    assert!(!w.has_text("mm"));
}

#[test]
fn escape_cancels_the_whole_scrub_including_its_release() {
    let mut w = wide("n3/room-moves.usda");
    let at = w.middle_of(BOX);
    w.click(at);
    let rail = w.text("Play") + vec2(110., 0.);
    for playing in [false, true] {
        if playing {
            w.app.player.as_mut().unwrap().play(w.time);
        }
        let before = w.app.player.as_ref().unwrap().frame();
        w.press(rail);
        let end = rail + vec2(900., 0.);
        w.frame([Event::PointerMoved(end)]);
        assert_eq!(w.app.player.as_ref().unwrap().frame(), 24.);
        w.key(Modifiers::NONE, Key::Escape);
        w.frame([Event::PointerMoved(rail)]);
        w.release(rail);
        let player = w.app.player.as_ref().unwrap();
        assert_eq!(player.is_playing(), playing);
        assert_eq!(player.frame(), before);
        assert_eq!(selected(&w), Some(BOX));
    }
}

#[test]
fn through_selection_is_independent_of_wireframe_and_respects_local_view() {
    let mut w = wide(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/src/app/tests/covered.usda"
    ));
    w.app.nav.duration_ms = 0;
    w.key(Modifiers::NONE, Key::Num2);
    w.settle(4);
    w.click(w.text("Rendered"));
    w.frames(2);
    w.click(w.text("Wireframe"));
    w.frames(3);
    assert_eq!(w.app.display.shading, n3_render::Shading::Wireframe);
    assert!(!w.app.xray);
    w.click(w.text("Box"));
    let center = w.app.viewport_rect().center();
    let area = vec2(35., 35.);
    w.drag(center - area, 2. * area);
    assert_eq!(w.app.selected.as_ref().unwrap().paths, ["/Front"]);
    w.key(Modifiers::ALT, Key::Z);
    w.drag(center - area, 2. * area);
    assert_eq!(w.app.selected.as_ref().unwrap().paths, ["/Front", "/Rear"]);
    w.click(center);
    assert_eq!(selected(&w), Some("/Front"));
    w.key(Modifiers::NONE, Key::Tab);
    assert_eq!(selected(&w), Some("/Rear"));
    w.key(Modifiers::NONE, Key::Slash);
    w.settle(5);
    w.key(Modifiers::COMMAND, Key::A);
    assert_eq!(w.app.selected.as_ref().unwrap().paths, ["/Rear"]);
    w.key(Modifiers::NONE, Key::Slash);
    w.settle(4);
    w.key(Modifiers::COMMAND, Key::A);
    assert_eq!(w.app.selected.as_ref().unwrap().paths, ["/Front", "/Rear"]);
    w.key(Modifiers::ALT, Key::Z);
    assert!(!w.app.xray);
    w.key(Modifiers::NONE, Key::Tab);
    assert_eq!(selected(&w), Some("/Front"));
}
