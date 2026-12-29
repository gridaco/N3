use std::ops::Range;
use std::process::{self, Command};
use std::{env, mem, ptr};

use objc2_metal::{MTLBuffer, MTLCommandQueue, MTLDevice};

use super::levels::Levels;
use super::*;
use crate::testing::{Dice, Gpu, Picture, test_gpu};

/// What there is to see at one place.
#[derive(Clone, Copy)]
struct Point {
    light: [f32; 3],
    surface: [f32; 3],
    mirror: [f32; 3],
    normal: [f32; 3],
    roughness: f32,
    depth: f32,
    motion: [f32; 2],
}

/// A light wall that looks at the camera.
const WALL: Point = Point {
    light: [1.0; 3],
    surface: [0.8; 3],
    mirror: [0.0; 3],
    normal: [0.0, 0.0, 1.0],
    roughness: 1.0,
    depth: 4.0,
    motion: [0.0; 2],
};

impl Point {
    fn layer(&self, layer: Layer) -> [f32; 4] {
        let [r, g, b] = match layer {
            Layer::Color => self.light,
            Layer::SurfaceColor => self.surface,
            Layer::MirrorColor => self.mirror,
            Layer::Normal => self.normal,
            Layer::Roughness => [self.roughness; 3],
            Layer::Depth => [self.depth; 3],
            Layer::Motion => [self.motion[0], self.motion[1], 0.0],
        };
        [r, g, b, 1.0]
    }
}

/// A ball in front of a wall, on a floor, at places in the smaller picture.
fn room([x, y]: [f32; 2]) -> Point {
    let (across, up) = ((x - 110.0) / 50.0, (80.0 - y) / 50.0);
    let inside = 1.0 - across * across - up * up;
    let (surface, normal, light) = if inside > 0.0 {
        let normal = [across, up, inside.sqrt()];
        let light = 0.2 + (0.5 * normal[0] + 0.7 * normal[1] + 0.5 * normal[2]).max(0.0);
        ([0.7, 0.2, 0.2], normal, light)
    } else if y > 126.0 {
        ([0.3, 0.4, 0.6], [0.0, 1.0, 0.0], 1.0 - 0.5 * x / 320.0)
    } else {
        ([0.8, 0.7, 0.6], [0.0, 0.0, 1.0], 0.4 + 0.6 * x / 320.0)
    };
    Point {
        light: surface.map(|part| 10.0 * part * light),
        surface,
        normal,
        ..WALL
    }
}

const FROM: [u32; 2] = [320, 180];
const TO: [u32; 2] = [640, 360];

fn frame(time: u32) -> Frame {
    // Halton's places, which are spread evenly no matter where one stops.
    let place = |base: u32| {
        let (mut index, mut step, mut place) = (time % 32 + 1, 1.0, 0.0);
        while index > 0 {
            step /= base as f32;
            place += step * (index % base) as f32;
            index /= base;
        }
        place - 0.5
    };
    Frame {
        from: FROM,
        to: TO,
        place_in_pixel: [place(2), place(3)],
        is_cut: time == 0,
    }
}

/// On a Mac without it, the tests only make sure that it says so.
fn open() -> Option<Moving> {
    let gpu = test_gpu();
    let moving = Moving::new(&gpu.device, &gpu.queue);
    if Moving::is_supported(&gpu.device) {
        return Some(moving.unwrap());
    }
    assert!(matches!(moving, Err(Error::Unsupported(_))));
    None
}

/// What the caller paints when `see` says what there is at a place.
fn points(frame: Frame, noise: Option<u32>, see: impl Fn([f32; 2]) -> Point) -> Vec<Point> {
    let mut dice = Dice::new(noise.unwrap_or_default());
    let [right, down] = frame.place_in_pixel;
    let [width, height] = frame.from;
    let places = (0..height).flat_map(|y| (0..width).map(move |x| [x as f32, y as f32]));
    let look = |[x, y]: [f32; 2]| {
        let mut point = see([x + 0.5 + right, y + 0.5 + down]);
        if noise.is_some() {
            // As if a single path had looked for the light: the mean stays, and single pixels
            // are far from it.
            let luck = -(1.0 - dice.roll()).ln();
            point.light = point.light.map(|part| part * luck);
        }
        point
    };
    places.map(look).collect()
}

/// Hands in one picture, without the layer that is `missing`. Waits only for another size.
fn hand_in(
    moving: &mut Moving,
    frame: Frame,
    points: &[Point],
    missing: Option<Layer>,
) -> Result<wgpu::Texture, Error> {
    paint_with(moving, frame, points, missing, Optics::Surface)
}

fn paint_with(
    moving: &mut Moving,
    frame: Frame,
    points: &[Point],
    missing: Option<Layer>,
    optics: Optics,
) -> Result<wgpu::Texture, Error> {
    loop {
        let result = moving.next_with_optics(frame, optics, |layer, encoder, view, format| {
            if missing == Some(layer) {
                return;
            }
            let picture = Picture {
                size: frame.from,
                pixels: points.iter().map(|point| point.layer(layer)).collect(),
            };
            test_gpu().paint(&picture, encoder, view, format);
        })?;
        if let Some(texture) = result {
            return Ok(texture.clone());
        }
        moving.wait()?;
    }
}

/// Tries something again when the card has lost work meanwhile. Other programs can make this
/// happen.
fn undisturbed<T>(mut attempt: impl FnMut() -> Result<T, Error>) -> T {
    for _ in 0..5 {
        match attempt() {
            Err(Error::LostWork) => {}
            result => return result.unwrap(),
        }
    }
    panic!("the card loses everything");
}

/// Shows pictures one after the other and gives back the last one. `see` is asked for a place
/// and a time.
fn show(
    moving: &mut Moving,
    times: Range<u32>,
    is_noisy: bool,
    see: impl Fn([f32; 2], u32) -> Point,
) -> Result<Picture, Error> {
    let mut last = None;
    for time in times {
        let noise = is_noisy.then_some(time + 1);
        let points = points(frame(time), noise, |place| see(place, time));
        last = Some(hand_in(moving, frame(time), &points, None)?);
        moving.wait()?;
    }
    Ok(test_gpu().read(&last.expect("there is a picture")))
}

/// The same, whatever other programs do.
fn film(
    moving: &mut Moving,
    times: Range<u32>,
    is_noisy: bool,
    see: impl Fn([f32; 2], u32) -> Point,
) -> Picture {
    undisturbed(|| show(moving, times.clone(), is_noisy, &see))
}

/// The larger picture that has to come out.
fn right(see: impl Fn([f32; 2]) -> Point) -> Picture {
    Picture::new(TO, |x, y| {
        let mut sum = [0.0; 3];
        for index in 0..16 {
            let [across, down] = [index % 4, index / 4].map(|part| (part as f32 + 0.5) / 4.0);
            let light = see([(x as f32 + across) / 2.0, (y as f32 + down) / 2.0]).light;
            for (sum, light) in sum.iter_mut().zip(light) {
                *sum += light / 16.0;
            }
        }
        [sum[0], sum[1], sum[2], 1.0]
    })
}

/// The numbers that only the card uses.
fn levels(moving: &Moving) -> Levels {
    let stage = moving.stage.as_ref().unwrap();
    // SAFETY: the memory is as large as that, and the card has nothing to do.
    unsafe { stage.levels.contents().cast::<Levels>().read_volatile() }
}

fn scale(moving: &Moving) -> f32 {
    levels(moving).scale
}

fn through_lens(
    moving: &mut Moving,
    size: [u32; 2],
    scale: [f32; 2],
    see: impl Fn([f32; 2]) -> Point,
) -> Picture {
    let frame = Frame {
        from: size,
        to: size,
        place_in_pixel: [0.0; 2],
        is_cut: true,
    };
    let points = points(frame, None, see);
    let optics = Optics::Lens { scale, focus: 4.0 };
    undisturbed(|| {
        let texture = paint_with(moving, frame, &points, None, optics)?;
        moving.wait()?;
        Ok(test_gpu().read(&texture))
    })
}

#[test]
fn a_uniform_wall_stays_uniform_through_a_lens() {
    let Some(mut moving) = open() else { return };
    for (size, depth) in [([5, 7], 1.0), ([161, 95], 4.0), ([161, 95], 1.0e33)] {
        let picture = through_lens(&mut moving, size, [64.0, 48.0], |_| Point {
            light: [4.0; 3],
            depth,
            ..WALL
        });
        // Same allowance for the scaler as in a_flat_picture_stays_what_it_is.
        assert!(picture.light().all(|part| (part / 4.0 - 1.0).abs() < 0.02));
        assert!(picture.pixels.iter().all(|v| v[3] == 1.0));
    }
}

/// A lamp one input pixel wide covers four output pixels at twice the size.
/// Interpolating the compressed values can lose almost all that light.
#[test]
fn a_small_direct_light_keeps_its_energy_when_enlarged() {
    let Some(mut moving) = open() else { return };
    let frame = Frame {
        from: [128, 96],
        to: [256, 192],
        place_in_pixel: [0.0; 2],
        is_cut: true,
    };
    let background = 0.25;
    let lamp = 128.0;
    for width in [1, 2, 4] {
        let input = points(frame, None, |[x, y]| {
            if (64..64 + width).contains(&(x as usize)) && (48..48 + width).contains(&(y as usize))
            {
                Point {
                    light: [lamp; 3],
                    normal: [0.0; 3],
                    surface: [1.0; 3],
                    depth: 2.0,
                    ..WALL
                }
            } else {
                Point {
                    light: [background; 3],
                    ..WALL
                }
            }
        });
        for optics in [Optics::Surface, Optics::Through] {
            let large = undisturbed(|| {
                let texture = paint_with(&mut moving, frame, &input, None, optics)?;
                moving.wait()?;
                Ok(test_gpu().read(&texture))
            });
            // The largest lamp is eight pixels wide. Include a six-pixel
            // margin so that light on both sides of its edges counts.
            let mut above = 0.;
            for y in 90..110 {
                for x in 122..142 {
                    above += large.pixels[256 * y + x][0] - background;
                }
            }
            let right = (4 * width * width) as f32 * (lamp - background);
            // As for a uniform wall, allow two percent for the half-float
            // round trip and the scaler's share at the faint outer edge.
            let fraction = above / right;
            assert!(
                (fraction - 1.).abs() < 0.02,
                "{optics:?} width {width}: {fraction}"
            );
        }
    }
}

#[test]
fn the_aperture_spreads_a_near_light_across_a_sharp_background() {
    let Some(mut moving) = open() else { return };
    // One four-by-four tile of direct light. At two meters with focus at four,
    // its radius is 64 * (1/2 - 1/4) = 16 pixels. Its neighbors are sharp.
    let picture = through_lens(&mut moving, [128, 96], [64.0; 2], |[x, y]| {
        let lamp = (60.0..64.0).contains(&x) && (44.0..48.0).contains(&y);
        Point {
            light: if lamp { [40.0; 3] } else { [0.0; 3] },
            depth: if lamp { 2.0 } else { 4.0 },
            normal: [0.0; 3],
            ..WALL
        }
    });
    let total = 16.0 * 40.0;
    let expected = total / (std::f32::consts::PI * 16.0 * 16.0);
    // The rim is integrated over one tile. Allow a tile's area relative to
    // the squared radius for the discrete integral and half floats.
    let allowance = (4.0f32 / 16.0).powi(2);
    let mut sum = 0.0;
    for y in 0..96 {
        for x in 0..128 {
            let light = picture.at(x, y)[0];
            let radius = (x as f32 + 0.5 - 62.0).hypot(y as f32 + 0.5 - 46.0);
            if radius < 12.0 {
                assert!(
                    (light / expected - 1.0).abs() < allowance,
                    "{x} {y}: {light} vs {expected}"
                );
            } else if radius > 20.0 {
                assert!(light < expected * allowance, "{x} {y}: {light}");
            }
            sum += light;
        }
    }
    assert!((sum / total - 1.0).abs() < allowance, "{sum} vs {total}");
}

/// A bright point is in one corner of a four by four group. Its blurred
/// image must stay centered on the point, not the middle of the group.
#[test]
fn a_small_lamp_keeps_its_place_under_the_lens() {
    let Some(mut moving) = open() else { return };
    let picture = through_lens(&mut moving, [127, 95], [64.0; 2], |place| {
        let lamp = place == [60.5, 44.5];
        Point {
            light: if lamp { [40.0; 3] } else { [0.0; 3] },
            depth: if lamp { 2.0 } else { 4.0 },
            normal: [0.0; 3],
            ..WALL
        }
    });
    let (mut energy, mut x_sum, mut y_sum) = (0.0, 0.0, 0.0);
    for y in 0..95 {
        for x in 0..127 {
            let value = picture.at(x, y)[0];
            energy += value;
            x_sum += value * (x as f32 + 0.5);
            y_sum += value * (y as f32 + 0.5);
        }
    }
    assert!((energy / 40.0 - 1.0).abs() < 0.0625, "{energy}");
    // Within half an input pixel on both axes.
    assert!((x_sum / energy - 60.5).abs() < 0.5, "{}", x_sum / energy);
    assert!((y_sum / energy - 44.5).abs() < 0.5, "{}", y_sum / energy);
}

/// One path of a hundred found a lamp on a matte wall. The lens averages
/// over many such paths. Removing the bright path loses half the light.
#[test]
fn a_wide_blur_keeps_light_that_only_a_few_paths_found() {
    let Some(mut moving) = open() else { return };
    let picture = through_lens(&mut moving, [200, 160], [64.0; 2], |[x, y]| {
        let found = x as u32 % 10 == 5 && y as u32 % 10 == 5;
        Point {
            light: [if found { 101.0 } else { 1.0 }; 3],
            depth: 2.0,
            ..WALL
        }
    });
    // Each ten-by-ten square has mean (99 + 101) / 100. Avoid the border
    // where the lens has to guess what lies beyond the frame. Same allowance
    // for a sixteen-pixel disc as in the near light test.
    let mut sum = 0.0;
    for y in 40..120 {
        for x in 40..160 {
            sum += f64::from(picture.at(x, y)[0]);
        }
    }
    let mean = sum / (80.0 * 120.0);
    assert!((mean / 2.0 - 1.0).abs() < 0.0625, "{mean}");
}

/// Light from in-focus neighbors must not shrink a lamp's blur disc.
/// One bright point replaces one pixel of a sharp gray background.
#[test]
fn a_lamps_radius_is_independent_of_the_background() {
    let Some(mut moving) = open() else { return };
    for gray in [0.0, 1.0] {
        let picture = through_lens(&mut moving, [127, 95], [64.0; 2], |place| {
            let lamp = place == [60.5, 44.5];
            Point {
                light: if lamp { [40.0; 3] } else { [gray; 3] },
                depth: if lamp { 2.0 } else { 4.0 },
                normal: [0.0; 3],
                ..WALL
            }
        });
        // Well inside the disc, one pixel of the aperture sees the lamp.
        // The rest sees the background. Same allowance as for a full tile.
        let expected = (40.0 - gray) / (std::f32::consts::PI * 16.0 * 16.0);
        for (x, y) in [(60, 44), (66, 45), (51, 44), (60, 33)] {
            let extra = picture.at(x, y)[0] - gray;
            assert!(
                (extra / expected - 1.0).abs() < 0.0625,
                "({x}, {y}) over {gray}: {extra} vs {expected}"
            );
        }
    }
}

/// A known reflection should stay bright even when the ray took the other
/// branch and the guide needs replacing. Ordinary outliers still get removed.
#[test]
fn one_known_highlight_keeps_its_light() {
    let Some(mut moving) = open() else { return };
    let frame = Frame {
        from: [60, 40],
        to: [60, 40],
        place_in_pixel: [0.0; 2],
        is_cut: true,
    };
    let hot = [40.0_f32, 8.0, 2.0];
    let lit = hot.map(|channel| channel + 0.1);
    let input = points(frame, None, |p| Point {
        light: if p == [30.5, 20.5] {
            hot
        } else if p == [45.5, 20.5] {
            lit
        } else {
            [0.1; 3]
        },
        roughness: 0.0,
        ..WALL
    });
    let result = undisturbed(|| {
        loop {
            let texture = moving
                .next_with_optics(frame, Optics::Through, |layer, encoder, view, format| {
                    let mut picture = Picture {
                        size: frame.from,
                        pixels: input.iter().map(|p| p.layer(layer)).collect(),
                    };
                    if layer == Layer::SurfaceColor {
                        // The first path missed the wall, the second saw it.
                        picture.pixels[20 * 60 + 30][3] = -(1.0 + hot[0]);
                        picture.pixels[20 * 60 + 45][3] = 1.0 + hot[0];
                    }
                    test_gpu().paint(&picture, encoder, view, format);
                })?
                .cloned();
            moving.wait()?;
            if let Some(texture) = texture {
                break Ok(test_gpu().read(&texture));
            }
        }
    });
    for x in [30, 45] {
        for (actual, expected) in result.at(x, 20).into_iter().zip(lit) {
            // Same two percent as the flat wall, here on every color.
            assert!(
                (actual / expected - 1.0).abs() < 0.02,
                "{x}: {actual} vs {expected}"
            );
        }
        assert!(result.at(x - 1, 20)[0] < 0.2);
    }
}

/// The light reflected by a window adds to both stripes equally. A filter
/// that assumes the light is proportional to the stripe color alone will
/// darken the black stripes or brighten the white ones.
#[test]
fn the_same_reflection_over_light_and_dark_stripes() {
    let Some(mut moving) = open() else { return };
    let frame = Frame {
        from: [192, 128],
        to: [192, 128],
        place_in_pixel: [0.0; 2],
        is_cut: true,
    };
    let stripe = |x: u32| (x / 8 % 2) as usize;
    let colors = [0.05_f32, 0.75];
    let expected = colors.map(|v| 0.2 + 0.8 * v);
    let input = points(frame, Some(17), |[x, _]| {
        let i = stripe(x as u32);
        Point {
            light: [expected[i]; 3],
            surface: [0.0; 3],
            mirror: [colors[i]; 3],
            roughness: 0.0,
            ..WALL
        }
    });
    let picture = undisturbed(|| {
        let texture = paint_with(&mut moving, frame, &input, None, Optics::Through)?;
        moving.wait()?;
        Ok(test_gpu().read(&texture))
    });
    let mut sum = [0.0; 2];
    let mut count = [0_u32; 2];
    for y in 8..120 {
        for x in 8..184 {
            // Leave the two pixels at each boundary to the scaler.
            if (1..7).contains(&(x % 8)) {
                sum[stripe(x)] += f64::from(picture.at(x, y)[0]);
                count[stripe(x)] += 1;
            }
        }
    }
    for i in 0..2 {
        let mean = sum[i] / f64::from(count[i]);
        // The raw exponential noise alone gives a relative standard error
        // of 1/sqrt(7392). Allow five such errors, including reconstruction.
        assert!(
            (mean / f64::from(expected[i]) - 1.0).abs() < 5.0 / f64::from(count[i]).sqrt(),
            "stripe {i}: {mean}"
        );
    }
}

/// The mirror itself stands still. Its motion vector says nothing about
/// the strip of white paper moving in its reflection.
#[test]
fn a_reflection_can_move_while_the_mirror_stands_still() {
    let Some(mut moving) = open() else { return };
    for optics in [
        Optics::Through,
        Optics::Lens {
            scale: [32.0; 2],
            focus: 4.0,
        },
    ] {
        let last = undisturbed(|| {
            let mut last = None;
            for time in 0..=8 {
                let middle = if time < 8 { 90.0 } else { 190.0 };
                let input = points(frame(time), None, |[x, _]| {
                    let color = if (x - middle).abs() < 24.0 { 0.8 } else { 0.2 };
                    Point {
                        light: [color; 3],
                        surface: [0.0; 3],
                        mirror: [color; 3],
                        roughness: 0.0,
                        ..WALL
                    }
                });
                last = Some(paint_with(&mut moving, frame(time), &input, None, optics)?);
                moving.wait()?;
            }
            Ok(test_gpu().read(&last.unwrap()))
        });
        let now = light_at(&last, [190.0, 90.0], 8.0);
        let before = light_at(&last, [90.0, 90.0], 8.0);
        // Same limits as a_shadow_leaves_nothing_behind. Here the color
        // guide sees the change, so check the very first new picture.
        assert!(
            now > 0.7 && before < 0.24,
            "{optics:?}, here {now}, there {before}"
        );
    }
}

#[test]
fn a_cut_also_discards_the_small_optical_history() {
    let Some(mut moving) = open() else { return };
    let mut paint = |time, value| {
        let frame = frame(time);
        let input = points(frame, None, |_| Point {
            light: [value; 3],
            ..WALL
        });
        undisturbed(|| {
            let texture = paint_with(&mut moving, frame, &input, None, Optics::Through)?;
            moving.wait()?;
            Ok(test_gpu().read(&texture))
        })
    };
    let alone = paint(0, 0.5);
    paint(1, 3.0);
    paint(2, 3.0);
    let after = paint(0, 0.5);
    assert!(alone == after, "off by {}", alone.distance(&after));
}

#[test]
fn a_flat_picture_stays_what_it_is() {
    let Some(mut moving) = open() else { return };
    for (from, to, light) in [
        ([4, 4], [4, 4], 1.0),
        ([5, 7], [15, 21], 1e12),
        ([64, 64], [128, 128], 1e-6),
        ([321, 179], [481, 300], 1.0),
        ([321, 179], [481, 300], 1e6),
        ([321, 179], [481, 300], 1e-6),
    ] {
        let mut picture = None;
        for time in 0..4 {
            let frame = Frame {
                from,
                to,
                ..frame(time)
            };
            let points = points(frame, None, |_| Point {
                light: [light; 3],
                ..WALL
            });
            let texture = hand_in(&mut moving, frame, &points, None).unwrap();
            moving.wait().unwrap();
            picture = Some(test_gpu().read(&texture));
        }
        let picture = picture.unwrap();
        assert_eq!(picture.size, to);
        assert!(picture.pixels.iter().all(|pixel| pixel[3] == 1.0));
        let name = format!("{from:?} to {to:?} pixels of {light:e}");
        let mean = picture.mean() / f64::from(light);
        assert!((mean - 1.0).abs() < 0.01, "{name}: {mean} on the whole");
        let off = picture.light().map(|part| (part / light - 1.0).abs());
        let most = off.fold(0.0, f32::max);
        assert!(most < 0.02, "{name}: {most} off");
    }
}

#[test]
fn a_noisy_picture_gets_much_closer_to_the_right_one() {
    let Some(mut moving) = open() else { return };
    let right = right(room);
    let raw = points(frame(0), Some(1), room);
    let raw = Picture::new(TO, |x, y| {
        raw[(y / 2 * FROM[0] + x / 2) as usize].layer(Layer::Color)
    });
    let clean = film(&mut moving, 0..16, true, |place, _| room(place));
    let (before, after) = (raw.distance(&right), clean.distance(&right));
    assert!(after < before / 20.0, "{before} became {after}");
    let light = clean.mean() / right.mean();
    assert!((light - 1.0).abs() < 0.01, "{light} of the light is left");
}

#[test]
fn an_edge_that_only_one_guide_shows_stays_sharp() {
    let Some(mut moving) = open() else { return };
    const DARK: Point = Point {
        surface: [0.5; 3],
        mirror: [0.2; 3],
        roughness: 0.1,
        ..WALL
    };
    let light = [1.5; 3];
    let mut step = |bright: Point| {
        let picture = film(&mut moving, 0..16, true, |[x, _], _| {
            if x < 160.0 { DARK } else { bright }
        });
        let column = |x: u32| {
            let part = Picture::new([2, TO[1]], |across, y| picture.at(x + across, y));
            part.mean()
        };
        (column(323) - column(315)) / 0.5
    };
    let blind = step(Point { light, ..DARK });
    assert!(blind < 0.5, "{blind} of the step without any guide");
    for (name, bright) in [
        (
            "surface color",
            Point {
                surface: [0.75; 3],
                light,
                ..DARK
            },
        ),
        (
            "mirror color",
            Point {
                mirror: [0.5; 3],
                light,
                ..DARK
            },
        ),
        (
            "normal",
            Point {
                normal: [1.0, 0.0, 0.0],
                light,
                ..DARK
            },
        ),
        (
            "roughness",
            Point {
                roughness: 0.9,
                light,
                ..DARK
            },
        ),
        (
            "depth",
            Point {
                depth: 6.0,
                light,
                ..DARK
            },
        ),
    ] {
        let sharp = step(bright);
        // Apple's scaler alone does not care about the depth much.
        let least = if name == "depth" { 0.5 } else { 0.8 };
        assert!(sharp > least, "{sharp} of the step with the {name}");
    }
}

/// The others can be told apart by what comes out, but these two do the same for most pictures.
#[test]
fn surface_color_and_mirror_color_are_not_mixed_up() {
    use objc2_metal_fx::MTLFXTemporalDenoisedScalerBase;
    let Some(mut moving) = open() else { return };
    film(&mut moving, 0..1, false, |place, _| room(place));
    let stage = moving.stage.as_ref().unwrap();
    let painted = |layer| {
        let painted = stage.layers.iter().find(|painted| painted.layer == layer);
        painted.map(|painted| painted.raw.clone())
    };
    let scaler = stage.scaler.raw();
    // SAFETY: these only ask.
    let (surface, mirror) = unsafe {
        (
            scaler.diffuseAlbedoTexture(),
            scaler.specularAlbedoTexture(),
        )
    };
    assert_eq!(surface, painted(Layer::SurfaceColor));
    assert_eq!(mirror, painted(Layer::MirrorColor));
}

#[test]
fn the_picture_is_neither_mirrored_nor_shifted() {
    let Some(mut moving) = open() else { return };
    // Light lines at all four edges, and two that cross at an uneven place.
    let see = |[x, y]: [f32; 2]| {
        let across = [0.8, 101.3, 319.2].map(|line: f32| (x - line).abs() < 0.8);
        let down = [0.8, 60.7, 179.2].map(|line: f32| (y - line).abs() < 0.8);
        let is_line = across.contains(&true) || down.contains(&true);
        let color = [if is_line { 0.9 } else { 0.1 }; 3];
        Point {
            light: color,
            surface: color,
            ..WALL
        }
    };
    let off = film(&mut moving, 0..32, false, |place, _| see(place)).distance(&right(see));
    // It is 0.06 when nobody says where in the pixel the camera looked, 0.04 when that is so for
    // one direction only, and 0.08 when both are wrong.
    assert!(off < 0.035, "{off}");
}

#[test]
fn a_moving_room_stays_sharp() {
    let Some(mut moving) = open() else { return };
    // Three pixels to the right and one down with each picture.
    let see = |[x, y]: [f32; 2], time: u32| Point {
        motion: [-3.0, -1.0],
        ..room([x - 3.0 * time as f32 + 48.0, y - time as f32 + 16.0])
    };
    let last = film(&mut moving, 0..32, false, see);
    let off = last.distance(&right(|place| see(place, 31)));
    // It is 0.61 with motion that is ignored.
    assert!(off < 0.1, "{off}");
}

#[test]
fn what_is_in_front_covers_what_is_behind() {
    let Some(mut moving) = open() else { return };
    // A striped disk goes by in front of a striped wall. The camera can have both behind it, if
    // its rays are parallel.
    for [front, back] in [[2.0, 5.0], [2.0, 1e33], [-3.0, -1.0], [-1.0, 1.0]] {
        let see = |[x, y]: [f32; 2], time: u32| {
            let middle = 60.0 + 4.0 * time as f32;
            let is_disk = (x - middle).hypot(y - 90.0) < 40.0;
            let (stripe, colors) = if is_disk {
                (
                    (x - middle + 400.0) * 0.2,
                    [[0.9, 0.1, 0.1], [0.9, 0.9, 0.1]],
                )
            } else {
                ((x + y) * 0.15, [[0.1, 0.2, 0.7], [0.6, 0.7, 0.8]])
            };
            let surface = colors[stripe as usize % 2];
            Point {
                light: surface.map(|part| 5.0 * part),
                surface,
                depth: if is_disk { front } else { back },
                motion: if is_disk { [-4.0, 0.0] } else { [0.0; 2] },
                ..WALL
            }
        };
        let last = film(&mut moving, 0..32, false, see);
        // The stripes are blurred a little everywhere. It is about the edge of the disk.
        let edge = |picture: &Picture| {
            Picture::new(TO, |x, y| {
                let [x, y] = [x, y].map(|part| (part as f32 + 0.5) / 2.0);
                let is_edge = ((x - 184.0).hypot(y - 90.0) - 40.0).abs() < 1.5;
                if is_edge {
                    picture.at((x * 2.0) as u32, (y * 2.0) as u32)
                } else {
                    [0.0; 4]
                }
            })
        };
        let off = edge(&last).distance(&edge(&right(|place| see(place, 31))));
        // It is 0.13 when the two are mixed up.
        assert!(off < 0.1, "{front} before {back} meters: {off}");
    }
}

/// The mean light around a place in the smaller picture.
fn light_at(picture: &Picture, [x, y]: [f32; 2], radius: f32) -> f64 {
    let side = (4.0 * radius) as u32;
    let [left, top] = [x, y].map(|part| (2.0 * (part - radius)) as u32);
    Picture::new([side, side], |x, y| picture.at(left + x, top + y)).mean()
}

#[test]
fn a_shadow_leaves_nothing_behind() {
    let Some(mut moving) = open() else { return };
    // It goes over a wall, and no guide knows about it.
    let last = film(&mut moving, 0..32, true, |[x, y], time| {
        let middle = 60.0 + 4.0 * time as f32;
        let is_shadow = (x - middle).hypot(y - 90.0) < 30.0;
        Point {
            light: [if is_shadow { 0.2 } else { 0.8 }; 3],
            ..WALL
        }
    });
    let now = light_at(&last, [184.0, 90.0], 10.0);
    assert!(now < 0.24, "{now} in the shadow");
    let before = light_at(&last, [184.0 - 48.0, 90.0], 10.0);
    assert!(before > 0.7, "{before} where it was twelve pictures before");
}

#[test]
fn a_shadow_without_noise_stays_sharp() {
    let Some(mut moving) = open() else { return };
    let last = film(&mut moving, 0..16, false, |[x, _], _| Point {
        light: [if x < 160.0 { 0.2 } else { 0.8 }; 3],
        ..WALL
    });
    let step = light_at(&last, [161.5, 90.0], 0.5) - light_at(&last, [158.5, 90.0], 0.5);
    assert!(step > 0.95 * 0.6, "{step}");
}

#[test]
fn a_pattern_stays_sharp_in_spite_of_noise() {
    let Some(mut moving) = open() else { return };
    // Stripes that are three pixels wide.
    let last = film(&mut moving, 0..16, true, |[x, _], _| {
        let color = [if (x / 6.0).fract() < 0.5 { 0.1 } else { 0.8 }; 3];
        Point {
            light: color,
            surface: color,
            ..WALL
        }
    });
    let step = light_at(&last, [160.5, 90.0], 0.5) - light_at(&last, [157.5, 90.0], 0.5);
    assert!(step.abs() > 0.9 * 0.7, "{step}");
}

#[test]
fn a_floor_gets_as_clean_as_a_wall() {
    let Some(mut moving) = open() else { return };
    let mut off = |is_floor: bool| {
        let see = |[_, y]: [f32; 2]| Point {
            normal: if is_floor {
                [0.0, 1.0, 0.0]
            } else {
                WALL.normal
            },
            // Up to a tenth farther away from one pixel to the next.
            depth: if is_floor {
                400.0 / (y + 10.0)
            } else {
                WALL.depth
            },
            ..WALL
        };
        film(&mut moving, 0..4, true, |place, _| see(place)).distance(&right(see))
    };
    let (floor, wall) = (off(true), off(false));
    assert!(floor < 1.3 * wall, "{floor} and {wall}");
}

#[test]
fn a_bright_sky_keeps_its_details() {
    let Some(mut moving) = open() else { return };
    // Clouds that are different in every pixel, which could be noise as well. The guides cannot
    // tell, because no color is brighter than white. But the sky has no normal.
    let see = |[x, y]: [f32; 2]| Point {
        light: [3.0 + (1.1 * x + 0.7 * y).sin(); 3],
        surface: [1.0; 3],
        normal: [0.0; 3],
        depth: 1e33,
        ..WALL
    };
    let off = film(&mut moving, 0..32, false, |place, _| see(place)).distance(&right(see));
    assert!(off < 0.2, "{off}");
}

#[test]
fn a_path_that_finds_a_lamp_by_chance_leaves_no_spot() {
    let Some(mut moving) = open() else { return };
    let last = undisturbed(|| {
        let mut last = None;
        for time in 0..8 {
            let mut points = points(frame(time), Some(time + 1), |_| WALL);
            let mut dice = Dice::new(time);
            for point in &mut points {
                if dice.roll() < 0.0005 {
                    point.light = [400.0; 3];
                }
            }
            last = Some(hand_in(&mut moving, frame(time), &points, None)?);
            moving.wait()?;
        }
        Ok(test_gpu().read(&last.expect("there is a picture")))
    });
    let most = last.light().fold(0.0, f32::max);
    assert!(most < 1.5, "{most}");
}

#[test]
fn light_that_changes_much_is_right_from_the_next_picture_on() {
    let Some(mut moving) = open() else { return };
    let right = right(room).mean();
    undisturbed(|| {
        show(&mut moving, 0..4, true, |place, _| room(place))?;
        let mut time = 4;
        for light in [1e3, 1.0, 1e-3, 1.0] {
            let see = |place: [f32; 2], _: u32| {
                let point = room(place);
                Point {
                    light: point.light.map(|part| part * light),
                    ..point
                }
            };
            // The picture with the change in it still has the scale for the old light.
            show(&mut moving, time..time + 1, true, see)?;
            let (row, first) = (moving.row, scale(&moving));
            for time in time + 1..time + 6 {
                let picture = show(&mut moving, time..time + 1, true, see)?;
                let got = picture.mean() / f64::from(light) / right;
                assert!((got - 1.0).abs() < 0.02, "{got} of the light {light}");
            }
            // And then there is no reason to change anything.
            assert_eq!(moving.row, row);
            assert_ne!(scale(&moving), first);
            time += 6;
        }
        Ok(())
    });
}

#[test]
fn light_that_changes_a_little_makes_nothing_start_afresh() {
    let Some(mut moving) = open() else { return };
    undisturbed(|| {
        show(&mut moving, 0..1, true, |place, _| room(place))?;
        let before = (moving.row, levels(&moving));
        show(&mut moving, 1..10, true, |place, time| {
            let point = room(place);
            let light = 1.0 + 0.1 * time as f32;
            Point {
                light: point.light.map(|part| part * light),
                ..point
            }
        })?;
        assert_eq!((moving.row, levels(&moving)), before);
        Ok(())
    });
}

/// It has to be right by itself then, because the pictures before are not forgotten.
#[test]
fn light_that_gets_three_times_brighter_is_right_at_once() {
    let Some(mut moving) = open() else { return };
    let right = right(room).mean();
    undisturbed(|| {
        show(&mut moving, 0..4, true, |place, _| room(place))?;
        let before = (moving.row, levels(&moving));
        for time in 4..12 {
            let picture = show(&mut moving, time..time + 1, true, |place, _| {
                let point = room(place);
                Point {
                    light: point.light.map(|part| 3.0 * part),
                    ..point
                }
            })?;
            let got = picture.mean() / 3.0 / right;
            assert!((got - 1.0).abs() < 0.03, "{got} of the light at {time}");
        }
        let now = levels(&moving);
        assert_eq!((moving.row, now.scale), (before.0, before.1.scale));
        assert!(now.exposure < 0.5 * before.1.exposure, "{now:?}");
        Ok(())
    });
}

/// As if only two paths of a hundred found the one bright spot that lights everything.
#[test]
fn light_that_few_pixels_have_is_not_lost() {
    let Some(mut moving) = open() else { return };
    let right = right(room).mean();
    // What is too bright to be true depends on how bright everything is, also when that changes.
    for later in [1.0, 3.0] {
        let last = undisturbed(|| {
            let mut last = None;
            moving.start_afresh();
            for time in 0..20 {
                let light = if time < 4 { 1.0 } else { later };
                let mut dice = Dice::new(time);
                let mut points = points(frame(time), None, room);
                for point in &mut points {
                    let luck = if dice.roll() < 0.02 { 50.0 } else { 0.0 };
                    point.light = point.light.map(|part| part * luck * light);
                }
                last = Some(hand_in(&mut moving, frame(time), &points, None)?);
                moving.wait()?;
            }
            Ok(test_gpu().read(&last.expect("there is a picture")))
        });
        let got = last.mean() / f64::from(later) / right;
        assert!((got - 1.0).abs() < 0.1, "{got} of the light");
    }
}

/// The scaler thinks of colors as a screen shows them, where both of these are simply white. It
/// always loses some of their light, but not nearly all of it.
#[test]
fn patches_of_sunlight_stay_bright() {
    let Some(mut moving) = open() else { return };
    // They would keep 0.36 and 0.12 of it if nobody squeezed them.
    for (times, least) in [(30.0, 0.7), (100.0, 0.45)] {
        let see = |[x, y]: [f32; 2]| {
            let is_sunny = (x - 200.0).hypot(y - 60.0) < 10.0;
            Point {
                light: [if is_sunny { times } else { 1.0 }; 3],
                ..WALL
            }
        };
        let picture = film(&mut moving, 0..16, true, |place, _| see(place));
        let got = light_at(&picture, [200.0, 60.0], 6.0) / f64::from(times);
        assert!((least..1.1).contains(&got), "{got} of {times}");
    }
}

/// The scaler adds a little to everything. To some pixels it adds more, but not to all.
#[test]
fn black_stays_black() {
    let Some(mut moving) = open() else { return };
    let black = |_, _| Point {
        light: [0.0; 3],
        ..WALL
    };
    let picture = film(&mut moving, 0..4, false, black);
    let count = picture.light().filter(|light| *light == 0.0).count();
    assert!(count > picture.pixels.len() / 4, "{count}");
}

#[test]
fn light_that_cannot_be_counts_as_black() {
    let Some(mut moving) = open() else { return };
    // It is there from the first picture on, which decides how all light is scaled.
    let mut with = |light: f32| {
        film(&mut moving, 0..2, false, |place, _| {
            let mut point = room(place);
            if (place[0] - 200.0).hypot(place[1] - 60.0) < 3.0 {
                point.light = [light; 3];
            }
            point
        })
    };
    let black = with(0.0);
    for light in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY, -1.0] {
        let found = with(light);
        assert!(found == black, "{light}: off by {}", found.distance(&black));
    }
}

#[test]
fn a_pixel_that_is_far_too_bright_is_soon_forgotten() {
    let Some(mut moving) = open() else { return };
    let last = undisturbed(|| {
        let mut last = None;
        let mut row = None;
        for time in 0..6 {
            // In a smaller picture it would weigh so much that all pictures start afresh.
            let frame = Frame {
                from: TO,
                ..frame(time)
            };
            let points = points(frame, None, |place| {
                let mut point = room(place.map(|part| part / 2.0));
                if time == 1 && place.map(f32::floor) == [400.0, 120.0] {
                    // The scaler remembers light with 16 bits, which do not reach that far. It
                    // knows how to deal with that, so we do not have to.
                    point.light = [1e8; 3];
                }
                point
            });
            last = Some(hand_in(&mut moving, frame, &points, None)?);
            moving.wait()?;
            assert_eq!(*row.get_or_insert(moving.row), moving.row);
        }
        Ok(test_gpu().read(&last.expect("there is a picture")))
    });
    let off = last.distance(&right(room));
    assert!(off < 0.1, "off by {off}");
}

#[test]
fn numbers_that_are_not_finite_are_soon_forgotten() {
    let Some(mut moving) = open() else { return };
    let right = right(room);
    const NAN: f32 = f32::NAN;
    for (layer, ..) in stage::LAYERS {
        let see = |place: [f32; 2], time: u32| {
            let mut point = room(place);
            if time == 2 && (place[0] - 200.0).hypot(place[1] - 60.0) < 3.0 {
                match layer {
                    Layer::Color => point.light = [f32::INFINITY; 3],
                    Layer::SurfaceColor => point.surface = [NAN; 3],
                    Layer::MirrorColor => point.mirror = [NAN; 3],
                    Layer::Normal => point.normal = [NAN; 3],
                    Layer::Roughness => point.roughness = NAN,
                    Layer::Depth => point.depth = NAN,
                    Layer::Motion => point.motion = [NAN; 2],
                }
            }
            point
        };
        let last = film(&mut moving, 0..6, false, see);
        let off = last.distance(&right);
        // It is as much as without them.
        assert!(off < 0.1, "{layer:?}: {off}");
    }
}

#[test]
fn after_a_cut_nothing_is_left_of_the_pictures_before() {
    let Some(mut moving) = open() else { return };
    let alone = film(&mut moving, 0..3, true, |place, _| room(place));
    film(&mut moving, 0..5, true, |_, _| WALL);
    // The first of these pictures is a cut.
    let after = film(&mut moving, 0..3, true, |place, _| room(place));
    assert!(alone == after, "off by {}", alone.distance(&after));
}

#[test]
fn another_size_takes_a_moment() {
    let Some(mut moving) = open() else { return };
    film(&mut moving, 0..3, true, |_, _| WALL);
    let smaller = Frame {
        to: [480, 270],
        ..frame(3)
    };
    let mut painted = 0;
    let texture = moving.next(smaller, |_, _, _, _| painted += 1).unwrap();
    assert!(texture.is_none());
    assert_eq!(painted, 0);
    // Whoever changes the mind meanwhile gets what was asked for last.
    let alone = film(&mut open().unwrap(), 0..1, true, |place, _| room(place));
    let back = film(&mut moving, 0..1, true, |place, _| room(place));
    assert!(alone == back, "off by {}", alone.distance(&back));
}

#[test]
fn a_caller_that_never_waits_gets_the_same_pictures() {
    let Some(mut moving) = open() else { return };
    let patient = film(&mut moving, 0..6, true, |place, _| room(place));
    let painted: Vec<_> = (0..6)
        .map(|time| points(frame(time), Some(time + 1), room))
        .collect();
    let hasty = undisturbed(|| {
        let mut last = None;
        for (time, points) in (0..).zip(&painted) {
            last = Some(hand_in(&mut moving, frame(time), points, None)?);
        }
        let last = test_gpu().read(&last.expect("there is a picture"));
        moving.wait().map(|()| last)
    });
    assert!(patient == hasty, "off by {}", patient.distance(&hasty));
}

#[test]
fn what_is_lost_on_the_way_is_told_once() {
    let Some(mut moving) = open() else { return };
    film(&mut moving, 0..2, true, |place, _| room(place));
    let points = points(frame(2), Some(2), room);
    let mut losses = 0;
    for time in 2..12 {
        // Two pictures in a row miss something, and nobody waits for them.
        let missing = [2, 3].contains(&time).then_some(Layer::Depth);
        match hand_in(&mut moving, frame(time), &points, missing) {
            Ok(_) => {}
            Err(Error::NotPainted) => losses += 1,
            Err(error) => panic!("{error}"),
        }
    }
    moving.wait().unwrap();
    assert_eq!(losses, 1);
}

#[test]
fn sizes_that_are_said_ahead_are_ready_for_the_first_picture() {
    let Some(mut moving) = open() else { return };
    // The thread is still busy with the first ones when the last ones come.
    moving.prepare(FROM, FROM).unwrap();
    moving.prepare(FROM, [480, 270]).unwrap();
    moving.prepare(FROM, TO).unwrap();
    moving.wait().unwrap();
    let mut painted = 0;
    let texture = moving.next(frame(0), |_, _, _, _| painted += 1).unwrap();
    assert!(texture.is_some());
    assert_eq!(painted, stage::LAYERS.len());
    let refused = moving.prepare(TO, FROM);
    assert!(matches!(refused, Err(Error::Enlargement { .. })));
}

#[test]
fn what_changes_no_size_disturbs_nothing() {
    let Some(mut moving) = open() else { return };
    let alone = film(&mut moving, 0..4, true, |place, _| room(place));
    let after = undisturbed(|| {
        show(&mut moving, 0..2, true, |place, _| room(place))?;
        let wrong = Frame {
            to: [100, 100],
            ..frame(2)
        };
        let refused = moving.next(wrong, |_, _, _, _| panic!("there is nothing to paint"));
        assert!(matches!(refused, Err(Error::Enlargement { .. })));
        moving.prepare(FROM, TO)?;
        show(&mut moving, 2..4, true, |place, _| room(place))
    });
    assert!(alone == after, "off by {}", alone.distance(&after));
}

#[test]
fn what_nobody_paints_is_noticed() {
    let Some(mut moving) = open() else { return };
    let good = film(&mut moving, 0..3, true, |place, _| room(place));
    let wall = points(frame(3), Some(3), |_| WALL);
    for (missing, ..) in stage::LAYERS {
        let texture = hand_in(&mut moving, frame(3), &wall, Some(missing)).unwrap();
        assert!(
            matches!(moving.wait(), Err(Error::NotPainted)),
            "{missing:?}"
        );
        // The caller may be showing it, so it had better be the picture before.
        assert!(test_gpu().read(&texture) == good, "{missing:?}");
        assert!(moving.is_fresh);
        // It is said once.
        moving.wait().unwrap();
        film(&mut moving, 0..3, true, |place, _| room(place));
    }
}

#[test]
fn work_that_does_not_end_well_makes_the_picture_worthless() {
    let Some(mut moving) = open() else { return };
    film(&mut moving, 0..3, true, |place, _| room(place));
    // Commands that nobody hands in are the only ones that surely do not end well.
    let queue = moving.metal.newCommandQueue().unwrap();
    let ends = |well: bool| {
        let commands = queue.commandBuffer().unwrap();
        if well {
            objc2_metal::MTLCommandBuffer::commit(&*commands);
        }
        Handed::new(commands)
    };
    for well in [[false, true], [true, false]] {
        moving.is_fresh = false;
        moving.running.push_back(Run {
            _stage: moving.stage.clone().unwrap(),
            handed: well.map(ends),
            found: Found::memory(&moving.metal).unwrap(),
            row: moving.row,
        });
        assert!(matches!(moving.wait(), Err(Error::LostWork)));
        assert!(moving.is_fresh);
    }
}

/// What this program uses, also what the system has moved out of the way, in megabytes.
fn memory() -> f64 {
    // SAFETY: These are only numbers.
    let mut usage: libc::rusage_info_v4 = unsafe { mem::zeroed() };
    let into = ptr::from_mut(&mut usage).cast();
    let this = process::id().try_into().unwrap();
    // SAFETY: The system fills in what belongs to version 4, and that is what `usage` is.
    let answer = unsafe { libc::proc_pid_rusage(this, libc::RUSAGE_INFO_V4, into) };
    assert_eq!(answer, 0);
    usage.ri_phys_footprint as f64 / (1024.0 * 1024.0)
}

#[test]
fn pictures_leave_nothing_behind() {
    // Other tests take and give back memory at the same time. So this one gets its own program.
    let mut alone = Command::new(env::current_exe().unwrap());
    alone.args([
        "--exact",
        "--ignored",
        "moving::tests::memory_stays_the_same",
    ]);
    let said = String::from_utf8(alone.output().unwrap().stdout).unwrap();
    // It would be content as well if no test had this name.
    assert!(said.contains("1 passed"), "{said}");
}

#[test]
#[ignore = "needs a program of its own, which `pictures_leave_nothing_behind` starts"]
fn memory_stays_the_same() {
    let Some(mut moving) = open() else { return };
    let small = Frame {
        from: [64, 36],
        to: [128, 72],
        ..frame(1)
    };
    let points = points(small, None, |_| WALL);
    let mut megabytes_after = |pictures: u32| {
        for _ in 0..pictures {
            // It does not matter here whether another program makes the card lose something.
            let _ = hand_in(&mut moving, small, &points, None);
            let _ = moving.wait();
        }
        memory()
    };
    // The first ones fill what is used again and again. This thread is like that of a program
    // without windows: nobody but us clears away what Apple's code leaves there.
    let first = megabytes_after(200);
    let last = megabytes_after(400);
    assert!(last - first < 8.0, "{first} MB became {last} MB");
}

#[test]
fn a_mistake_in_the_painting_is_told() {
    let Some(mut moving) = open() else { return };
    film(&mut moving, 0..3, true, |place, _| room(place));
    let refused = moving.next(frame(3), |_, encoder, _, _| {
        // Nobody can copy from a buffer into itself.
        let buffer = test_gpu().device.create_buffer(&wgpu::BufferDescriptor {
            label: None,
            size: 16,
            usage: wgpu::BufferUsages::COPY_SRC,
            mapped_at_creation: false,
        });
        encoder.copy_buffer_to_buffer(&buffer, 0, &buffer, 0, 16);
    });
    assert!(matches!(refused, Err(Error::Device(_))));
    // The scaler believes that it has seen that picture, so it has to forget all of them.
    let next = film(&mut moving, 4..5, true, |place, _| room(place));
    let alone = film(&mut open().unwrap(), 4..5, true, |place, _| room(place));
    assert!(next == alone, "off by {}", next.distance(&alone));
}

#[test]
fn sizes_that_cannot_be_are_refused() {
    let Some(mut moving) = open() else { return };
    for (from, to) in [
        ([0, 10], [0, 10]),
        ([3, 100], [6, 200]),
        ([100, 3], [200, 6]),
        ([8000, 8000], [16385, 16000]),
    ] {
        let frame = Frame {
            from,
            to,
            ..frame(0)
        };
        let refused = moving.next(frame, |_, _, _, _| panic!("there is nothing to paint"));
        assert!(matches!(refused, Err(Error::Size(_))), "{from:?} to {to:?}");
    }
    for to in [[99, 100], [100, 99], [301, 300], [300, 301]] {
        let frame = Frame {
            from: [100, 100],
            to,
            ..frame(0)
        };
        let refused = moving.next(frame, |_, _, _, _| panic!("there is nothing to paint"));
        assert!(matches!(refused, Err(Error::Enlargement { .. })), "{to:?}");
    }
}

#[test]
fn a_device_that_is_gone_is_told() {
    let gpu = Gpu::open();
    if !Moving::is_supported(&gpu.device) {
        return;
    }
    let mut moving = Moving::new(&gpu.device, &gpu.queue).unwrap();
    assert!(moving.next(frame(0), |_, _, _, _| {}).unwrap().is_none());
    moving.wait().unwrap();
    gpu.device.destroy();
    let next = moving.next(frame(1), |_, _, _, _| {});
    assert!(matches!(next, Err(Error::DeviceLost | Error::Device(_))));
}
