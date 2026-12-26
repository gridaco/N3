//! Places that somebody types.

use super::*;
use crate::testing::PICTURE;

/// The room with its box selected, and where that is.
fn open() -> (TestWindow, DVec3) {
    let mut window = TestWindow::open(ROOM);
    window.settle(1);
    let on_the_box = window.middle_of(BOX);
    window.click(on_the_box);
    let place = place_of(&mut window, BOX);
    (window, place)
}

fn click_field(window: &mut TestWindow, name: &str) {
    let field = window.text(name);
    window.click(field);
}

fn write(window: &mut TestWindow, text: &str) {
    window.frame([Event::Text(text.to_owned())]);
}

/// People go from field to field without a break, with Tab or with a click.
#[test]
fn every_place_that_is_typed_counts_as_one_move() {
    let (mut window, start) = open();
    click_field(&mut window, "X ");
    write(&mut window, "0.25");
    window.key(Modifiers::NONE, Key::Tab);
    write(&mut window, "0.75");
    click_field(&mut window, "Z ");
    write(&mut window, "-0.5");
    window.key(Modifiers::NONE, Key::Enter);

    let one = DVec3 { x: 0.25, ..start };
    let two = DVec3 { y: 0.75, ..one };
    let three = DVec3 { z: -0.5, ..two };
    assert_eq!(place_of(&mut window, BOX), three);
    // In a field the keys belong to the text, so they take back no move.
    click_field(&mut window, "X ");
    window.key(Modifiers::COMMAND, Key::Z);
    window.key(Modifiers::NONE, Key::Escape);
    assert_eq!(place_of(&mut window, BOX), three);

    // Somebody can press a key more than once before the next frame.
    window.keys(Modifiers::COMMAND, Key::Z, 2);
    assert_eq!(place_of(&mut window, BOX), one);
    window.key(Modifiers::COMMAND, Key::Z);
    assert_eq!(place_of(&mut window, BOX), start);
    assert!(!window.app.moves.can_undo());
    window.keys(Modifiers::COMMAND | Modifiers::SHIFT, Key::Z, 2);
    assert_eq!(place_of(&mut window, BOX), two);
}

#[test]
fn looking_into_a_field_moves_nothing() {
    let (mut window, start) = open();
    let on_the_box = window.middle_of(BOX);
    window.drag(on_the_box, vec2(-37.0, 0.0));
    let place = place_of(&mut window, BOX);
    // A hand leaves things at places with more digits than a field shows.
    assert_ne!(place.x, (1000.0 * place.x).round() / 1000.0);
    for leave in [Key::Enter, Key::Tab, Key::Escape] {
        click_field(&mut window, "X ");
        window.key(Modifiers::NONE, leave);
        click_field(&mut window, "Undo");
        assert_eq!(place_of(&mut window, BOX), start, "{leave:?}");
        window.key(Modifiers::COMMAND | Modifiers::SHIFT, Key::Z);
        assert_eq!(place_of(&mut window, BOX), place, "{leave:?}");
    }
}

/// If the panel got wider with them, the picture would get another size and start over.
#[test]
fn long_numbers_leave_the_picture_its_size() {
    let (mut window, _) = open();
    for name in ["X ", "Y ", "Z "] {
        click_field(&mut window, name);
        write(&mut window, "-12345.678");
        window.key(Modifiers::NONE, Key::Enter);
    }
    window.settle(1);
    assert_eq!(place_of(&mut window, BOX), DVec3::splat(-12345.678));
    assert_eq!(window.app.size(), PICTURE);
}
