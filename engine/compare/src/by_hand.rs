//! Scenes whose light can be worked out by hand. A comparison cannot find a mistake that both
//! renderers make, but this can.

use std::path::Path;

use crate::{Note, Ours, Picture, Request, View};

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
}
