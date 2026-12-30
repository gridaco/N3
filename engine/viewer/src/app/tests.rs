use egui::{Event, pos2, vec2};
use glam::{DVec3, dvec3, uvec2};

use super::*;
use crate::canvas::ENOUGH;
use crate::testing::{DAWN, SIZE, Target, TestWindow, fixture};
use crate::theme::BACKGROUND;

mod cameras;
mod guide;
mod inspection;
mod navigation;
mod output;
mod playing;
mod selection;

const ROOM: &str = "n3/room.usda";
const CORNER: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/src/app/tests/corner.usda");

/// The middle of the picture, which is left of the panel.
const MIDDLE: UVec2 = uvec2(260, 200);

#[test]
fn the_bundled_scenes_can_be_opened_without_a_dialog() {
    let mut window = TestWindow::open("n3/artwork.usda");
    window.settle(1);
    assert!(!window.has_text("Room Moving"));
    window.app.samples = Some(fixture("n3"));
    window.frames(2);
    window.click(window.text("Room Moving"));
    window.frames(2);
    window.settle(1);
    window.text("room-moves.usda");
    let start = window.middle_of(BOX);
    let play = window.text("Play");
    window.click(play);
    window.frames(12);
    window.click(window.text("Pause"));
    window.settle(4);
    window.text("Play");
    assert!(window.middle_of(BOX).x < start.x);
    window.click(window.text("Artwork"));
    window.frames(2);
    window.settle(4);
    window.text("artwork.usda");
    window.text("Open…");
    assert!(!window.has_text("Play"));
}

#[test]
fn the_window_shows_the_room_beside_the_panel() {
    let mut window = TestWindow::open(ROOM);
    window.settle(64);
    let pixels = window.target.read();
    let at = |x: u32, y: u32| pixels[(y * SIZE.x + x) as usize];
    // The back wall is gray, and the left one red.
    let [red, green, blue] = at(MIDDLE.x, MIDDLE.y);
    assert!(
        red.abs_diff(green) < 25 && green.abs_diff(blue) < 25 && red > 60,
        "{red} {green} {blue}"
    );
    let [red, green, _] = at(15, 200);
    assert!(red > 3 * green, "{red} {green}");
    // The lamp is the brightest thing.
    let brightest = (0..SIZE.y / 2).map(|y| at(MIDDLE.x, y)).max().unwrap();
    assert_eq!(brightest, [255; 3]);
    assert_eq!(at(SIZE.x - 2, SIZE.y - 2), [BACKGROUND.r(); 3]);
}

/// The wall behind is evenly gray. Whatever differs between neighbors on it is noise.
fn noise(window: &TestWindow) -> f32 {
    let pixels = window.target.read();
    let wall = (MIDDLE.y - 20..MIDDLE.y + 20)
        .flat_map(|y| (MIDDLE.x - 20..MIDDLE.x + 20).map(move |x| (y * SIZE.x + x) as usize));
    let steps = wall.map(|at| f32::from(pixels[at][1].abs_diff(pixels[at + 1][1])));
    steps.sum::<f32>() / 1600.0
}

#[test]
fn the_noise_is_gone_long_before_the_picture_is_finished() {
    let mut window = TestWindow::open(ROOM);
    window.settle(8);
    let samples = window.app.canvas.as_ref().unwrap().samples();
    // That many take the noise from 11 to 2.2 all by themselves. The first clean picture comes
    // later on a busy card, and when the noise remover is started for the first time.
    assert!(samples < 200, "too late to say anything: {samples}");
    let left = noise(&window);
    assert!(left < 1.5, "{left} of 255");

    let show = window.text("Show the noise");
    window.click(show);
    let shown = noise(&window);
    assert!(shown > 1.5 * left, "{shown} {left}");
    window.click(show);
    let left = noise(&window);
    assert!(left < 1.5, "{left} of 255");
}

#[test]
fn a_picture_that_stands_still_gets_sharp_and_then_rests() {
    let mut window = TestWindow::open("n3/white-ball.usda");
    let samples = |window: &TestWindow| window.app.canvas.as_ref().unwrap().samples();
    // Small and simple, so it is done soon.
    let rest = |window: &mut TestWindow| {
        let rests = (0..10_000).any(|_| {
            window.frame([]);
            !window.app.is_drawing()
        });
        assert!(rests, "it never rests: {}", samples(window));
        samples(window)
    };
    window.settle(1);
    assert!(samples(&window) < ENOUGH);
    let done = rest(&mut window);
    assert!((ENOUGH..2 * ENOUGH).contains(&done), "{done}");
    window.frames(60);
    assert_eq!(samples(&window), done);

    // Neither the passive meter nor the inspection shader should cause a
    // finished picture to ask the host for another frame.
    window.app.meter = Some(Default::default());
    window.app.display.shading = n3_render::Shading::Solid;
    window.app.display.grid = true;
    window.frames(8);
    let idle = window.frame([]);
    assert!(!idle.again.is_zero());
    assert_eq!(samples(&window), done);
    window.app.display = Default::default();
    window.app.meter = None;

    // It goes on until the line around what is selected is smooth. Nothing starts over for that.
    let ball = window.middle_of("/World/Ball");
    window.click(ball);
    let selected = rest(&mut window);
    assert!((done + 16..2 * ENOUGH).contains(&selected), "{selected}");
    // What the line needs does not stay when nobody sees it any more.
    window.key(Modifiers::NONE, Key::Escape);
    assert_eq!(rest(&mut window), selected);
    window.click(ball);
    window.text("Finished");
    let again = rest(&mut window);
    assert!(again >= selected + 16, "{selected} {again}");
}

/// A seek during a partial frame cannot starve the renderer.
#[test]
fn a_change_waits_until_a_picture_is_whole() {
    let mut window = TestWindow::open("n3/room-moves.usda");
    window.frame([]);
    assert!(!window.app.canvas.as_ref().unwrap().is_ready_for_changes());
    window.app.player.as_mut().unwrap().show(24.0);
    window.frame([]);
    assert_eq!(window.app.world.as_ref().unwrap().frame(), Some(1.0));
    window.settle(1);
    assert_eq!(place_of(&mut window, BOX), dvec3(-0.2, 0.3, 0.4));
}

#[test]
fn a_window_of_another_size_gets_a_picture_that_fits() {
    let mut window = TestWindow::open(ROOM);
    window.settle(1);
    window.target = Target::new(uvec2(600, 300));
    window.frames(2);
    window.settle(1);
    let canvas = window.app.canvas.as_ref().unwrap();
    assert_eq!(canvas.size(), uvec2(320, 300));
}

#[test]
fn dragging_turns_the_room_and_a_camera_brings_it_back() {
    let mut window = TestWindow::open(ROOM);
    window.settle(1);
    assert_eq!(window.app.camera.as_deref(), Some(CAMERA));
    let before = window.app.view;
    window.drag(pos2(260.0, 200.0), vec2(40.0, 0.0));
    assert_eq!(window.app.camera, None);
    let camera = |view: &View| view.camera(uvec2(520, 400)).to_world.translation;
    // The room follows the hand to the right, so the eye goes to the left.
    let moved = camera(&window.app.view) - camera(&before);
    assert!(moved.x < -0.5 && moved.y.abs() < 1e-6, "{moved}");

    window.app.look_through(CAMERA);
    window.settle(1);
    assert_eq!(camera(&window.app.view), camera(&before));
}

fn selected(window: &TestWindow) -> Option<&str> {
    let selected = window.app.selected.as_ref();
    selected.map(|selected| &selected.path[..])
}

/// Where something is in the scene, once the picture shows the latest changes.
fn place_of(window: &mut TestWindow, path: &str) -> DVec3 {
    window.settle(1);
    let world = window.app.world.as_mut().unwrap();
    world.stage().place_of(path).unwrap().translation
}

#[test]
fn a_click_selects_what_is_there() {
    let mut window = TestWindow::open(ROOM);
    window.settle(1);
    window.click(pos2(260.0, 200.0));
    assert_eq!(selected(&window), Some("/Room/Walls/Back"));
    // The mesh is inside an instance, and a person means the whole box.
    let on_the_box = window.middle_of(BOX);
    window.click(on_the_box);
    assert_eq!(selected(&window), Some(BOX));
    let on_the_lamp = window.middle_of("/Room/Light");
    window.click(on_the_lamp);
    assert_eq!(selected(&window), Some("/Room/Light"));
    window.key(Modifiers::NONE, Key::Escape);
    assert_eq!(selected(&window), None);
}

const BOX: &str = "/Room/ShortBox";
const CAMERA: &str = "/Room/Camera";

#[test]
fn dragging_the_selection_navigates_without_an_edit() {
    let mut window = TestWindow::open(ROOM);
    window.settle(1);
    let at = window.middle_of(BOX);
    window.click(at);
    let before = place_of(&mut window, BOX);
    let view = window.app.view;
    window.drag(at, vec2(-40.0, 0.0));
    assert_ne!(window.app.view, view);
    assert_eq!(selected(&window), Some(BOX));
    window.key(Modifiers::COMMAND, Key::Z);
    window.key(Modifiers::COMMAND | Modifiers::SHIFT, Key::Z);
    assert_eq!(place_of(&mut window, BOX), before);
    for text in ["Undo", "Redo", "X ", "Y ", "Z "] {
        assert!(!window.has_text(text));
    }
}

#[test]
fn a_drag_for_the_view_leaves_everything_in_its_place() {
    let mut window = TestWindow::open(ROOM);
    window.settle(1);
    let at = window.middle_of(BOX);
    // Not selected yet, then with Option.
    for held in [Modifiers::NONE, Modifiers::ALT] {
        let (before, view) = (place_of(&mut window, BOX), window.app.view);
        window.held = held;
        window.drag(at, vec2(40.0, 0.0));
        window.held = Modifiers::NONE;
        assert_ne!(window.app.view, view);
        assert_eq!(place_of(&mut window, BOX), before);
        window.app.look_through(CAMERA);
        window.settle(1);
        window.click(at);
        assert_eq!(selected(&window), Some(BOX));
    }
}

#[test]
fn a_point_pick_keeps_its_number_and_inspects_its_instancer() {
    let mut window = TestWindow::open("n3/million.usda");
    window.settle(1);
    let on_a_copy = window.middle_where(|path| path.ends_with(']'));
    window.click(on_a_copy);
    window.frames(1);
    assert!(selected(&window).unwrap().ends_with(']'));
    assert_eq!(
        window
            .app
            .selected
            .as_ref()
            .unwrap()
            .details
            .as_ref()
            .unwrap()
            .prim
            .type_name,
        "PointInstancer"
    );
    window.text("Point instance");
    window.app.display.edges = true;
    window.frames(3);
    let wires = window.app.display.wires.as_ref().unwrap();
    assert_eq!(wires.count(), 0);
    assert!(wires.status().unwrap().1.contains("Local View"));
    assert!(!window.app.display.pending());
    window.key(Modifiers::NONE, Key::Enter);
    assert!(window.app.vertices.is_none());
    assert!(
        window
            .app
            .notice
            .as_ref()
            .unwrap()
            .contains("nested point instancers"),
        "{:?}",
        window.app.notice
    );
    let view = window.app.view;
    window.drag(on_a_copy, vec2(30.0, 0.0));
    assert_ne!(window.app.view, view);
}

#[test]
fn a_dropped_file_leaves_nothing_of_the_last_one() {
    let mut window = TestWindow::open(ROOM);
    window.settle(1);
    let at = window.middle_of(BOX);
    window.click(at);
    window.drag(at, vec2(-40.0, 0.0));
    assert_eq!(selected(&window), Some(BOX));
    window.dropped = Some(fixture(CORNER));
    window.frames(2);
    window.settle(1);
    assert_eq!(window.app.world.as_ref().unwrap().name(), "corner.usda");
    assert_eq!(selected(&window), None);
    assert!(!window.has_text("ShortBox"));
    // Everything that is not shown is told, each kind with its places.
    for text in [
        "Not shown (2)",
        "Its basis curves are left out: there are no widths.",
        "/Corner/Hair",
        "It is a `points`, which is not shown yet.",
        "/Corner/Dust",
    ] {
        window.text(text);
    }
}

/// The largest scenes take minutes, and nothing moves in the window meanwhile.
#[test]
fn the_window_says_what_it_reads_before_it_does() {
    let mut window = TestWindow::open(ROOM);
    let name = |window: &TestWindow| window.app.world.as_ref().map(World::name);
    for before in [Some("room.usda".to_owned()), None] {
        if before.is_some() {
            window.dropped = Some(fixture(CORNER));
        } else {
            // As when the window has just begun, with the name of a file.
            window.app.world = None;
            window.app.canvas = None;
            window.app.open(&fixture(CORNER));
        }
        let frame = window.frame([]);
        window.text("Reading corner.usda…");
        assert_eq!(name(&window), before);
        assert!(frame.again.is_zero(), "it goes on by itself");
        window.frame([]);
        assert!(!window.has_text("Reading"));
        assert_eq!(name(&window).as_deref(), Some("corner.usda"));
    }
}

#[test]
fn a_file_that_cannot_be_opened_leaves_the_last_one() {
    let mut window = TestWindow::open(ROOM);
    window.app.open(&fixture("there-is-no-such-file.usda"));
    window.app.read();
    assert!(matches!(window.app.problem, Some(Problem::Opening(_))));
    assert_eq!(window.app.world.as_ref().unwrap().name(), "room.usda");
    window.app.open(&fixture(CORNER));
    assert_eq!(window.app.problem, None);
}

#[test]
fn drawing_goes_on_after_a_restart_of_the_card_but_not_after_many() {
    let mut window = TestWindow::open(ROOM);
    window.settle(1);
    let restart = |window: &mut TestWindow| {
        window
            .app
            .drawing_failed(&n3_render::Error::LostWork.into());
        window.app.problem.is_none()
    };
    for _ in 0..MOST_RESTARTS {
        assert!(restart(&mut window));
    }
    // What was long ago does not count.
    window.time += LATELY;
    window.frames(1);
    for _ in 0..MOST_RESTARTS {
        assert!(restart(&mut window));
    }
    assert!(!restart(&mut window));
    window.app.try_again();
    assert!(restart(&mut window));
    window.settle(1);
}

#[test]
fn letters_that_got_lost_come_back() {
    let mut window = TestWindow::open(ROOM);
    window.frames(2);
    let button = window.text("Open");
    let look = |window: &TestWindow| -> Vec<[u8; 3]> {
        let pixels = window.target.read();
        let (x, y) = (button.x as u32, button.y as u32);
        let rows = (y - 6..y + 6).flat_map(|y| (x - 15..x + 15).map(move |x| (x, y)));
        rows.map(|(x, y)| pixels[(y * SIZE.x + x) as usize])
            .collect()
    };
    let right = look(&window);

    // As if the card had never got them.
    let letters = window.app.context.fonts(|fonts| fonts.image());
    let nothing = egui::ColorImage::filled(letters.resolution(), egui::Color32::TRANSPARENT);
    let mut images = TexturesDelta::default();
    images.push(
        TextureId::default(),
        ImageDelta::full(nothing, TextureAtlas::texture_options()),
    );
    window.app.painter.prepare(&[], &images, SIZE, 1.0);
    images.clear();
    window.frames(1);
    assert_ne!(look(&window), right);

    window
        .app
        .drawing_failed(&n3_render::Error::LostWork.into());
    window.frames(1);
    assert_eq!(look(&window), right);
}
