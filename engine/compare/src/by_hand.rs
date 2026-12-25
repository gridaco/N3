//! Scenes whose light can be worked out by hand. A comparison cannot find a mistake that both
//! renderers make, but this can.

use std::path::Path;

use crate::{Cycles, How, Look, Note, Ours, Picture, Request, View};

/// What a renderer makes of a request: the picture and what is not in it.
type Draw<'a> = &'a mut dyn FnMut(&Request) -> (Picture, Vec<Note>);

fn request(scene: &str, size: [u32; 2]) -> Request {
    let tests = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests");
    Request {
        size: Some(size),
        ..Request::new(tests.join(scene))
    }
}

/// The average of some pixels that are next to each other.
fn mean(picture: &Picture, row: usize, columns: std::ops::Range<usize>) -> f32 {
    let count = columns.len() as f32;
    let pixels = &picture.pixels()[row * picture.size()[0] as usize..];
    pixels[columns].iter().map(|[red, ..]| red).sum::<f32>() / count
}

/// A white wall on a white floor, under a sky with a brightness of 50.
fn check_corner(draw: Draw) {
    let mut request = request("corner.usda", [64, 32]);
    // The camera makes it twice as bright here, halfway between two of its samples.
    request.frame = Some(3.0);
    for (bounces, at_the_foot) in [(0, 50.0..65.0), (16, 98.5..100.01)] {
        request.bounces = bounces;
        let (picture, left_out) = draw(&request);
        let sky = mean(&picture, 0, 0..64);
        assert!((sky - 100.0).abs() < 0.001, "{sky}");
        // Half of what the foot of the wall sees is the floor, which has an end. And between
        // white things no light gets lost, as long as it may go back and forth.
        let light = mean(&picture, 23, 24..40);
        assert!(at_the_foot.contains(&light), "{light}, {bounces} bounces");
        let paths: Vec<_> = left_out.iter().flat_map(|note| &note.paths).collect();
        assert_eq!(paths, ["/Scene/Hair"]);
    }
}

/// A white wall, and in front of it a round lamp that is as wide as it is close.
fn check_lamp(draw: Draw) {
    let mut request = request("lamp.usda", [64, 32]);
    request.samples = 1024;
    let (picture, left_out) = draw(&request);
    // Of all that the middle of the wall sees, the lamp is radius² / (radius² + distance²).
    let light = mean(&picture, 16, 30..34);
    assert!((light - 0.5).abs() < 0.01, "{light}");
    assert_eq!(left_out, []);
}

/// Squares in a row, each for a rule of USD that shows in the color of its middle.
fn check_squares<const COUNT: usize>(
    draw: Draw,
    scene: &str,
    bounces: u32,
    expected: [[f32; 3]; COUNT],
) {
    // The pixels are small, because right beside the middle some colors are already darker.
    const SIDE: usize = 161;
    let mut request = request(scene, [SIDE * COUNT, SIDE].map(|side| side as u32));
    request.frame = Some(3.0);
    request.samples = 16;
    request.bounces = bounces;
    let (picture, left_out) = draw(&request);
    let row = &picture.pixels()[SIDE / 2 * SIDE * COUNT..];
    let found: Vec<_> = (0..COUNT).map(|n| row[n * SIDE + SIDE / 2]).collect();
    let off = |(a, b): (&f32, &f32)| (a - b).abs() > 0.003;
    let wrong = found.iter().flatten().zip(expected.iter().flatten());
    assert!(!wrong.into_iter().any(off), "{scene}: {found:?}");
    assert_eq!(left_out, []);
}

/// Colors that are easy to get wrong, and things that move by their speed.
fn check_colors(draw: Draw) {
    let (gray, dark, green) = ([0.5; 3], [0.214; 3], [0.0, 0.5, 0.0]);
    let expected = [dark, dark, dark, green, dark, gray, gray, gray];
    check_squares(draw, "squares.usda", 0, expected);
}

/// Smooth surfaces. In both directions two thirds are left of what only one point has.
fn check_smooth(draw: Draw) {
    let (one_point, gray, roof) = ([4.0 / 9.0; 3], [0.5; 3], [0.5_f32.sqrt(); 3]);
    let expected = [one_point, gray, one_point, gray, gray, roof];
    check_squares(draw, "smooth.usda", 0, expected);
}

/// Glass takes its share of the light at each surface. Pictures mean light, or colors for
/// screens. And a coat takes away the shine of what bends light as much as it does.
fn check_materials(draw: Draw) {
    let (sheet, block) = ([0.5, 0.8, 1.0], [0.25, 0.64, 1.0]);
    let (light, screen) = ([0.7922, 0.1882, 0.0118], [0.5906, 0.0296, 0.0009]);
    let expected = [sheet, block, light, screen, [0.04; 3]];
    check_squares(draw, "materials.usda", 4, expected);
}

#[test]
#[ignore = "draws with Blender, a few seconds"]
fn cycles_gives_as_much_light_as_there_is() {
    let cycles = Cycles::pinned().unwrap();
    let mut draw = |request: &Request| {
        let view = cycles.open(request).unwrap();
        let drawing = cycles.draw(&view, How::new(Look::Fair, 0)).unwrap();
        (drawing.picture, drawing.notes)
    };
    check_corner(&mut draw);
    check_lamp(&mut draw);
    check_colors(&mut draw);
    check_smooth(&mut draw);
    check_materials(&mut draw);
}

#[test]
fn ours_gives_as_much_light_as_there_is() {
    let mut ours = Ours::open().unwrap();
    let mut draw = |request: &Request| {
        let mut view = View::made_up(request.size.unwrap());
        view.scene = request.scene.clone();
        view.camera = "/Scene/Camera".into();
        view.frame = request.frame.unwrap_or_default();
        view.samples = request.samples;
        view.bounces = request.bounces;
        let drawing = ours.draw(&view).unwrap();
        (drawing.picture, drawing.leaves_out)
    };
    check_corner(&mut draw);
    check_lamp(&mut draw);
    check_colors(&mut draw);
    check_smooth(&mut draw);
    check_materials(&mut draw);
}
