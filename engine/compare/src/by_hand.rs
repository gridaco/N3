//! Scenes whose light can be worked out by hand. A comparison cannot find a mistake that both
//! renderers make, but this can.

use std::f32::consts::PI;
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

/// Small balls that glow at different distances, and a lens that is sharp at two meters. Those
/// closer or farther away become round spots, and all of a spot is equally bright.
fn check_lens(draw: Draw) {
    const SIZE: [u32; 2] = [480, 270];
    let mut request = request("../../../fixtures/usd/n3/lens-blur.usda", SIZE);
    request.camera = Some("/Lens/Camera".into());
    request.samples = 256;
    request.bounces = 0;
    let (picture, left_out) = draw(&request);
    assert_eq!(left_out, []);
    let pixels = SIZE[0] as f32 * 0.85 / 0.36;
    let lens = 0.085 / 1.4 / 2.0;
    // All balls look equally large.
    let ball = 0.002 * pixels;
    for (away, aside) in [
        (1.0, -0.16),
        (1.5, -0.08),
        (2.0, 0.0),
        (4.0, 0.08),
        (8.0, 0.16),
    ] {
        let spot = lens * (1.0_f32 / away - 1.0 / 2.0).abs() * pixels;
        let middle = [SIZE[0] as f32 / 2.0 + aside * pixels, SIZE[1] as f32 / 2.0];
        let light = picture.pixels().iter().enumerate().map(|(i, [red, ..])| {
            let (x, y) = (i as u32 % SIZE[0], i as u32 / SIZE[0]);
            let far = [x as f32 + 0.5 - middle[0], y as f32 + 0.5 - middle[1]];
            (far[0].hypot(far[1]), *red)
        });
        // The next spot is twice as far away.
        let light: Vec<_> = light.filter(|&(far, _)| far < 0.04 * pixels).collect();
        let within = |radius: f32| {
            let light = light.iter().filter(|&&(far, _)| far < radius);
            light.map(|(_, light)| light).sum::<f32>()
        };
        let all = within(f32::INFINITY);
        let right = 50.0 * PI * ball * ball;
        assert!(
            (all / right - 1.0).abs() < 0.03,
            "{away} m: {all}, not {right}"
        );
        // The average of the squared distance from the middle is half of the squared radius.
        let spread = light
            .iter()
            .map(|(far, light)| far * far * light)
            .sum::<f32>()
            / all;
        let (found, right) = ((2.0 * spread).sqrt(), spot.hypot(ball));
        assert!(
            (found - right).abs() < 0.25,
            "{away} m: {found} pixels, not {right}"
        );
        if spot > 4.0 * ball {
            let inside = within(0.5 * spot) / all;
            assert!(
                (inside - 0.25).abs() < 0.03,
                "{away} m: {inside} in its inner quarter"
            );
        }
    }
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
/// screens. A coat takes away the shine of what bends light as much as it does. A color may
/// come out of many steps, worked out by hand from their definitions. And copies may have
/// their own.
fn check_materials(draw: Draw) {
    let (sheet, block) = ([0.5, 0.8, 1.0], [0.25, 0.64, 1.0]);
    let (light, screen) = ([0.7922, 0.1882, 0.0118], [0.5906, 0.0296, 0.0009]);
    let worked = [0.6885, 0.1793, 1.246];
    let copies = [[0.8, 0.1, 0.3], [0.2, 0.6, 0.4]];
    let expected = [
        sheet,
        block,
        light,
        screen,
        [0.04; 3],
        worked,
        copies[0],
        copies[1],
        light,
        [0.25, 0.5, 0.75],
    ];
    check_squares(draw, "materials.usda", 4, expected);

    // Zero opacity reveals the colored sky. Diffuse light is sky × weight ×
    // reflectance, whereas an emitter adds its own radiance at any brightness.
    let sky = [0.5, 0.25, 1.0];
    let paper = [0.1, 0.1, 0.25];
    let lamp = [1.5, 0.3, 0.1];
    let both = [1.6, 0.4, 0.35];
    check_squares(draw, "constructor.usda", 4, [sky, paper, lamp, both]);
}

/// Chance decides where light turns in a cloud, so this takes many pixels together. If the way were
/// counted wrong, or what is turned also counted as lost, red would be up to 7% too dark.
fn check_cloud(draw: Draw) {
    let mut request = request("cloud.usda", [64, 64]);
    request.samples = 64;
    let (picture, left_out) = draw(&request);
    let pixels = picture.pixels();
    for color in 0..3 {
        let sum: f32 = pixels.iter().map(|pixel| pixel[color]).sum();
        let mean = sum / pixels.len() as f32;
        assert!((mean - 1.0).abs() < 0.003, "{color}: {mean}");
    }
    assert_eq!(left_out, []);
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
    check_lens(&mut draw);
    check_colors(&mut draw);
    check_smooth(&mut draw);
    check_materials(&mut draw);
    check_cloud(&mut draw);
}

#[test]
fn ours_gives_as_much_light_as_there_is() {
    let mut ours = Ours::open().unwrap();
    let mut draw = |request: &Request| {
        let mut view = View::made_up(request.size.unwrap());
        view.scene = request.scene.clone();
        view.camera = request.camera.clone().unwrap_or("/Scene/Camera".into());
        view.frame = request.frame.unwrap_or_default();
        view.samples = request.samples;
        view.bounces = request.bounces;
        let drawing = ours.draw(&view).unwrap();
        (drawing.picture, drawing.leaves_out)
    };
    check_corner(&mut draw);
    check_lamp(&mut draw);
    check_lens(&mut draw);
    check_colors(&mut draw);
    check_smooth(&mut draw);
    check_materials(&mut draw);
    check_cloud(&mut draw);
}
