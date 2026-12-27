//! Things that somebody moves, and things that cannot move.

use super::*;
use crate::testing::PICTURE;
use crate::theme::SELECTED;

/// How many pixels of the picture belong to the line around what is selected. Once it is smooth,
/// only a third of them have its color, and the others are mixed with what is next to it. But they
/// are still closer to it than anything else in these pictures.
fn line(window: &TestWindow) -> usize {
    let [red, green, blue, _] = SELECTED.to_array();
    let is_line = |pixel: &[u8; 3]| {
        let off = pixel.iter().zip([red, green, blue]);
        off.map(|(a, b)| a.abs_diff(b)).max() < Some(60)
    };
    let pixels = window.target.read();
    let rows = pixels.chunks(SIZE.x as usize);
    let picture = rows.flat_map(|row| &row[..PICTURE.x as usize]);
    picture.filter(|pixel| is_line(pixel)).count()
}

#[test]
fn a_lamp_moves_with_its_line_and_takes_nothing_else_along() {
    let lamp = "/Room/Light";
    let mut window = TestWindow::open(ROOM);
    window.settle(1);
    assert_eq!(line(&window), 0);
    let on_the_lamp = window.middle_of(lamp);
    window.click(on_the_lamp);
    let before = place_of(&mut window, lamp);
    assert!(line(&window) > 100, "{}", line(&window));

    // The hand grabs the box, and the lamp is what is selected.
    let on_the_box = window.middle_of(BOX);
    let view = window.app.view;
    window.drag(on_the_box, vec2(20.0, 0.0));
    assert_eq!(place_of(&mut window, lamp), before);
    assert_ne!(window.app.view, view);

    let on_the_lamp = window.middle_of(lamp);
    window.drag(on_the_lamp, vec2(-40.0, 0.0));
    assert!(place_of(&mut window, lamp).x < before.x - 0.1);
    assert!(line(&window) > 100, "{}", line(&window));
}

/// The renderer refuses numbers that it cannot count with.
#[test]
fn what_goes_too_far_is_missing_until_it_comes_back() {
    let mut window = TestWindow::open(ROOM);
    window.settle(1);
    let on_the_box = window.middle_of(BOX);
    window.click(on_the_box);
    window.settle(1);
    assert!(line(&window) > 100);
    window.text("Everything in this file is shown.");

    let field = window.text("X ");
    window.click(field);
    window.frame([Event::Text("1e30".to_owned())]);
    window.key(Modifiers::NONE, Key::Enter);
    window.settle(1);
    window.text("Not shown (1)");
    window.text("The renderer refuses it: ");
    assert_eq!(line(&window), 0);

    window.key(Modifiers::COMMAND, Key::Z);
    window.settle(1);
    window.text("Everything in this file is shown.");
    assert!(line(&window) > 100);
}

/// It takes long in a large scene to find out what is missing.
#[test]
fn a_hand_does_not_wait_for_the_list_of_what_is_missing() {
    let mut window = TestWindow::open(ROOM);
    window.settle(1);
    let at = window.middle_of(BOX);
    window.click(at);
    window.press(at);
    window.frame([Event::PointerMoved(at + vec2(20.0, 0.0))]);
    let far_away = DAffine3::from_translation(DVec3::splat(1e30));
    let world = window.app.world.as_mut().unwrap();
    world.stage().place("/Room/TallBox", far_away).unwrap();
    for step in 1..=3 {
        let hand = vec2(20.0 + step as f32, 0.0);
        window.frame([Event::PointerMoved(at + hand)]);
        window.settle(1);
        window.text("Everything in this file is shown.");
    }
    window.release(at + vec2(23.0, 0.0));
    window.settle(1);
    window.text("Not shown (1)");
}

#[test]
fn what_cannot_move_says_why_and_leaves_nothing_to_take_back() {
    let mut window = TestWindow::open(CORNER);
    window.settle(1);
    let shelf = "/Corner/Shelf";
    let on_the_shelf = window.middle_of(shelf);
    window.click(on_the_shelf);
    assert_eq!(selected(&window), Some(shelf));
    let (before, view) = (place_of(&mut window, shelf), window.app.view);
    window.drag(on_the_shelf, vec2(30.0, 0.0));
    window.settle(1);
    let why = "It cannot be moved: it is a `Scope`, which has no place of its own.";
    window.text(why);
    assert_eq!(place_of(&mut window, shelf), before);
    assert_eq!(window.app.view, view);
    assert!(!window.app.moves.can_undo());

    // That is not said of anything else.
    window.click(pos2(260.0, 100.0));
    window.settle(1);
    assert_eq!(selected(&window), Some("/Corner/Wall"));
    assert!(!window.has_text(why));
}

#[test]
fn numbers_move_things_about_as_far_as_the_hand_goes() {
    let mut window = TestWindow::open(ROOM);
    window.settle(1);
    let on_the_box = window.middle_of(BOX);
    window.click(on_the_box);
    let mut before = place_of(&mut window, BOX);
    // Seen from close by, the same way on the screen is a shorter one in the room.
    for closer in [1.0, 100.0] {
        window
            .app
            .view
            .come_closer(closer, dvec2(0.5, 0.5), PICTURE);
        window.settle(1);
        let field = window.text("X ");
        window.drag(field, vec2(40.0, 0.0));
        let after = place_of(&mut window, BOX);
        let by = after.x - before.x;
        let hand = 40.0 * window.app.view.pixel(PICTURE);
        assert!((0.2..3.2).contains(&(by / hand)), "{by} {hand}");
        assert_eq!((after.y, after.z), (before.y, before.z));
        before = after;
    }
}
