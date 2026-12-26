use objc2_metal::{MTLBuffer, MTLCommandQueue, MTLDevice};

use super::sheet::MARGIN;
use super::worker::Desk;
use super::*;
use crate::testing::{Dice, Gpu, Picture, intel, test_gpu};

const BOTH: [Quality; 2] = [Quality::Fast, Quality::High];

/// What a caller paints for a picture that stands still.
#[derive(Clone)]
struct Layers {
    color: Picture,
    surface: Picture,
    normal: Picture,
}

impl Layers {
    /// A wall that looks at the camera, everywhere.
    fn wall(color: Picture) -> Self {
        Self {
            surface: Picture::flat(color.size, [0.5, 0.5, 0.5, 1.0]),
            normal: Picture::flat(color.size, [0.0, 0.0, 1.0, 1.0]),
            color,
        }
    }

    /// A ball in front of a wall, on a floor.
    fn room(size: [u32; 2]) -> Self {
        let [width, height] = size.map(|side| side as f32);
        let look = |x: u32, y: u32| {
            let (x, y) = ((x as f32 + 0.5) / width, (y as f32 + 0.5) / height);
            let (across, up) = ((x - 0.35) * width / height / 0.25, (0.4 - y) / 0.25);
            let inside = 1.0 - across * across - up * up;
            if inside > 0.0 {
                let normal = [across, up, inside.sqrt()];
                let light = 0.2 + (0.5 * normal[0] + 0.7 * normal[1] + 0.5 * normal[2]).max(0.0);
                ([0.7, 0.2, 0.2], normal, light)
            } else if y > 0.7 {
                ([0.3, 0.4, 0.6], [0.0, 1.0, 0.0], 1.0 - 0.5 * x)
            } else {
                ([0.8, 0.7, 0.6], [0.0, 0.0, 1.0], 0.4 + 0.6 * x)
            }
        };
        Self {
            color: Picture::new(size, |x, y| {
                let (surface, _, light) = look(x, y);
                let [r, g, b] = surface.map(|part| 10.0 * part * light);
                [r, g, b, 1.0]
            }),
            surface: Picture::new(size, |x, y| {
                let [r, g, b] = look(x, y).0;
                [r, g, b, 1.0]
            }),
            normal: Picture::new(size, |x, y| {
                let [r, g, b] = look(x, y).1;
                [r, g, b, 1.0]
            }),
        }
    }

    /// Changes the light of each pixel as if a single path had looked for it: the mean stays,
    /// and single pixels are far from it.
    fn with_noise(mut self) -> Self {
        let mut dice = Dice::new(7);
        for [r, g, b, _] in &mut self.color.pixels {
            let luck = -(1.0 - dice.roll()).ln();
            for part in [r, g, b] {
                *part *= luck;
            }
        }
        self
    }

    fn of(&self, layer: Layer) -> &Picture {
        match layer {
            Layer::Color => &self.color,
            Layer::SurfaceColor => &self.surface,
            Layer::Normal => &self.normal,
            _ => panic!("nobody needs {layer:?} for a picture that stands still"),
        }
    }
}

fn open() -> Still {
    let gpu = test_gpu();
    Still::open(&gpu.device, &gpu.queue, &intel()).unwrap()
}

fn start(still: &mut Still, layers: &Layers, quality: Quality) -> Result<(), Error> {
    still.start(
        layers.color.size,
        quality,
        |layer, encoder, view, format| {
            test_gpu().paint(layers.of(layer), encoder, view, format);
        },
    )
}

/// Starts again when the card has lost something, as every caller should. Other programs can
/// make this happen at any time.
fn clean(still: &mut Still, layers: &Layers, quality: Quality) -> Picture {
    for _ in 0..5 {
        start(still, layers, quality).unwrap();
        match still.wait() {
            Ok(texture) => return test_gpu().read(texture.expect("it was started")),
            Err(Error::LostWork) => {}
            Err(error) => panic!("{error}"),
        }
    }
    panic!("the card loses everything");
}

/// The mean light of a few columns.
fn columns(picture: &Picture, columns: std::ops::Range<u32>) -> f64 {
    let size = [columns.len() as u32, picture.size[1]];
    Picture::new(size, |x, y| picture.at(columns.start + x, y)).mean()
}

#[test]
fn a_flat_picture_stays_what_it_is() {
    let mut still = open();
    for quality in BOTH {
        for (size, light) in [
            ([1, 1], 1.0),
            ([2, 1], 1e6),
            ([3, 5], 1e-6),
            ([33, 17], 1e12),
            ([641, 359], 1e-6),
            ([641, 359], 1.0),
            ([641, 359], 1e12),
        ] {
            let layers = Layers::wall(Picture::flat(size, [light, light, light, 1.0]));
            let clean = clean(&mut still, &layers, quality);
            let mean = clean.mean() / f64::from(light);
            let off = clean.light().map(|part| (part / light - 1.0).abs());
            let most = off.fold(0.0, f32::max);
            // The library calculates with 11 bits, so one step is up to a thousandth.
            let which = format!("{quality:?} {size:?} {light:e}: mean {mean}, most {most}");
            assert!((mean - 1.0).abs() < 0.005 && most < 0.01, "{which}");
        }
    }
}

#[test]
fn a_large_picture_works_too() {
    let mut still = open();
    // Larger than the screens that most people have, and not a round number of anything.
    let size = [3845, 2163];
    let layers = Layers::wall(Picture::flat(size, [2.0, 2.0, 2.0, 1.0])).with_noise();
    for quality in BOTH {
        let clean = clean(&mut still, &layers, quality);
        let mean = clean.mean() / layers.color.mean();
        assert!((mean - 1.0).abs() < 0.01, "{quality:?}: {mean}");
        let right = Picture::flat(size, [2.0, 2.0, 2.0, 1.0]);
        let (before, after) = (layers.color.distance(&right), clean.distance(&right));
        assert!(5.0 * after < before, "{quality:?}: {before} to {after}");
    }
}

#[test]
fn a_noisy_picture_gets_much_closer_to_the_right_one() {
    let mut still = open();
    let right = Layers::room([640, 400]);
    let noisy = right.clone().with_noise();
    let before = noisy.color.distance(&right.color);
    for quality in BOTH {
        let clean = clean(&mut still, &noisy, quality);
        let after = clean.distance(&right.color);
        assert!(5.0 * after < before, "{quality:?}: {before} to {after}");
        let light = clean.mean() / right.color.mean();
        assert!((light - 1.0).abs() < 0.01, "{quality:?}: {light}");
    }
}

#[test]
fn an_edge_that_only_one_guide_shows_stays_sharp() {
    let mut still = open();
    let (size, middle) = ([256, 128], 128);
    let half = |x: u32, left: [f32; 3], right: [f32; 3]| {
        let [r, g, b] = if x < middle { left } else { right };
        [r, g, b, 1.0]
    };
    // The right half is a little brighter, which nobody can see for all the noise.
    let color = Picture::new(size, |x, _| half(x, [1.0; 3], [1.2; 3]));
    let nothing = Layers::wall(color).with_noise();
    let mut surface = nothing.clone();
    surface.surface = Picture::new(size, |x, _| half(x, [0.5; 3], [0.7; 3]));
    // Nothing here is greater than zero, so taken for colors both sides are black.
    let mut normal = nothing.clone();
    normal.normal = Picture::new(size, |x, _| half(x, [-1.0, 0.0, 0.0], [0.0, -1.0, 0.0]));

    for quality in BOTH {
        // How much of the step there is within three pixels from the edge.
        let [nothing, surface, normal] = [&nothing, &surface, &normal].map(|layers| {
            let clean = clean(&mut still, layers, quality);
            let step = columns(&clean, middle..middle + 3) - columns(&clean, middle - 3..middle);
            step / 0.2
        });
        assert!(nothing < 0.5, "{quality:?} without a guide: {nothing}");
        assert!(surface > 0.8, "{quality:?} with the surface: {surface}");
        assert!(normal > 0.8, "{quality:?} with the normals: {normal}");
    }
}

#[test]
fn alpha_comes_out_as_it_went_in() {
    let mut still = open();
    let mut dice = Dice::new(3);
    let mut layers = Layers::room([97, 61]).with_noise();
    for [.., alpha] in &mut layers.color.pixels {
        *alpha = dice.roll();
    }
    for (pixel, alpha) in layers.color.pixels.iter_mut().zip([0.0, 1.0, -2.0, 1e30]) {
        pixel[3] = alpha;
    }
    for quality in BOTH {
        let clean = clean(&mut still, &layers, quality);
        let alphas = |picture: &Picture| -> Vec<f32> {
            picture.pixels.iter().map(|pixel| pixel[3]).collect()
        };
        assert!(alphas(&clean) == alphas(&layers.color), "{quality:?}");
    }
}

#[test]
fn the_picture_is_neither_mirrored_nor_shifted() {
    let mut still = open();
    let size = [120, 75];
    for quality in BOTH {
        for side in 0..4 {
            let is_line = |x, y| [x, y, size[0] - 1 - x, size[1] - 1 - y][side] == 0;
            let color = Picture::new(size, |x, y| [if is_line(x, y) { 5.0 } else { 0.1 }; 4]);
            let clean = clean(&mut still, &Layers::wall(color.clone()), quality);
            let pairs = clean.light().zip(color.light());
            let off = pairs.map(|(got, want)| (got - want).abs());
            let most = off.fold(0.0, f32::max);
            assert!(most < 0.5, "{quality:?}, side {side}: {most}");
        }
    }
}

/// Beyond the last pixel, the library sees the picture go on. One that is smaller than the margin
/// is seen several times.
#[test]
fn the_margin_is_a_mirror() {
    let mut still = open();
    for size in [[40, 24], [5, 3]] {
        let mut layers = Layers::room(size);
        layers.surface = Picture::new(size, |x, y| [x as f32, y as f32, 0.0, 1.0]);
        clean(&mut still, &layers, Quality::Fast);
        let sheet = still.surface.as_ref().unwrap();
        let bytes = sheet.memory.contents().cast::<u8>().as_ptr();
        // SAFETY: the memory is as large as that, and the card is done with it.
        let bytes = unsafe { std::slice::from_raw_parts(bytes, sheet.memory.length()) };
        let pixel = |x: usize, y: usize| &bytes[y * sheet.row + 8 * x..][..8];
        let mirrored = |place: usize, side: u32| {
            let fold = 2 * side as usize;
            let place = (place + 16 * fold - MARGIN) % fold;
            MARGIN + place.min(fold - 1 - place)
        };
        for y in 0..sheet.whole[1] {
            for x in 0..sheet.whole[0] {
                let right = pixel(mirrored(x, size[0]), mirrored(y, size[1]));
                assert!(pixel(x, y) == right, "{size:?}: {x}, {y}");
            }
        }
    }
}

#[test]
fn numbers_that_are_not_finite_stay_where_they_are() {
    let mut still = open();
    let size = [200, 100];
    let mut layers = Layers::wall(Picture::flat(size, [3.0, 3.0, 3.0, 1.0]));
    let broken = [f32::NAN, f32::INFINITY, f32::NEG_INFINITY];
    let places = [[30, 50], [100, 50], [170, 50]];
    for ([x, y], number) in places.into_iter().zip(broken) {
        let place = (y * size[0] + x) as usize;
        layers.color.pixels[place][1] = number;
        layers.surface.pixels[place][1] = number;
        layers.normal.pixels[place][1] = number;
    }
    for quality in BOTH {
        let clean = clean(&mut still, &layers, quality);
        assert!(clean.light().all(f32::is_finite), "{quality:?}");
        let far = |x: u32, y: u32| {
            let near = |[a, b]: [u32; 2]| x.abs_diff(a).max(y.abs_diff(b)) < 16;
            !places.into_iter().any(near)
        };
        for y in 0..size[1] {
            for x in (0..size[0]).filter(|&x| far(x, y)) {
                let [r, g, b, _] = clean.at(x, y);
                let is_right = [r, g, b].iter().all(|part| (part / 3.0 - 1.0).abs() < 0.02);
                assert!(is_right, "{quality:?} at {x}, {y}: {r} {g} {b}");
            }
        }
        assert!(clean.pixels.iter().all(|[.., alpha]| *alpha == 1.0));
    }
}

#[test]
fn what_nobody_paints_is_noticed() {
    let mut still = open();
    let layers = Layers::room([64, 48]);
    // The second time around, the memory still holds the picture before.
    for _ in 0..2 {
        clean(&mut still, &layers, Quality::Fast);
        for left_out in [Layer::Color, Layer::SurfaceColor, Layer::Normal] {
            still
                .start([64, 48], Quality::Fast, |layer, encoder, view, format| {
                    if layer != left_out {
                        test_gpu().paint(layers.of(layer), encoder, view, format);
                    }
                })
                .unwrap();
            let answer = still.wait();
            assert!(matches!(answer, Err(Error::NotPainted)), "{left_out:?}");
        }
    }
}

#[test]
fn work_that_does_not_end_well_makes_the_picture_worthless() {
    let mut still = open();
    let layers = Layers::room([64, 48]);
    let mut paint = || {
        let paint = |layer, encoder: &mut _, view: &_, format| {
            test_gpu().paint(layers.of(layer), encoder, view, format);
        };
        still.paint([64, 48], Quality::Fast, paint).unwrap()
    };
    let metal = metal::device_of(&test_gpu().device).unwrap();
    let mut desk = Desk::set_up(&intel(), &metal).unwrap();
    // The card cannot be made to lose anything, but what never got there is just as lost.
    let queue = metal.newCommandQueue().unwrap();
    let lost = || metal::Handed::new(queue.commandBuffer().unwrap());

    let mut marks = paint();
    marks.marked = lost();
    let mut looks = paint();
    looks.looked = lost();
    for job in [marks, looks] {
        assert!(matches!(desk.remove_noise(&job), Err(Error::LostWork)));
    }
    // Intel's library is not the only one who asks its queue for work here.
    let job = paint();
    let _kept = desk.queue.raw().commandBuffer().unwrap();
    assert!(matches!(desk.remove_noise(&job), Err(Error::LostWork)));
    assert!(
        !desk.intel.is_prepared(),
        "what it prepared may be lost too"
    );

    desk.remove_noise(&paint()).unwrap();
    assert!(desk.intel.is_prepared());
}

#[test]
fn one_picture_after_the_other() {
    let mut still = open();
    assert!(!still.is_busy());
    assert!(
        still.finished().unwrap().is_none(),
        "nobody has started one"
    );
    let flat = |light: f32| Layers::wall(Picture::flat([800, 600], [light, light, light, 1.0]));
    let near = |texture: &wgpu::Texture, light: f64| {
        let mean = test_gpu().read(texture).mean();
        assert!(
            (mean / light - 1.0).abs() < 0.01,
            "{mean} instead of {light}"
        );
    };

    clean(&mut still, &flat(1.0), Quality::Fast);
    start(&mut still, &flat(2.0), Quality::Fast).unwrap();
    assert!(still.is_busy(), "it cannot be that fast");
    let refused = start(&mut still, &flat(3.0), Quality::Fast);
    assert!(matches!(refused, Err(Error::Busy)));
    // The caller can go on showing the last one.
    near(&still.shown.as_ref().unwrap().texture.clone(), 1.0);
    let Some(second) = still.wait().unwrap().cloned() else {
        panic!("it was started");
    };
    near(&second, 2.0);
    assert!(still.finished().unwrap().is_none(), "there is only one");

    // Nobody has to pick up a picture before the next one is started.
    start(&mut still, &flat(4.0), Quality::Fast).unwrap();
    while still.is_busy() {
        std::thread::yield_now();
    }
    near(&second, 2.0);
    let last = clean(&mut still, &flat(5.0), Quality::Fast);
    assert!((last.mean() / 5.0 - 1.0).abs() < 0.01);
}

#[test]
fn sizes_that_no_picture_has_are_refused() {
    let mut still = open();
    for size in [[0, 5], [5, 0], [16385, 5], [5, u32::MAX]] {
        let answer = still.start(size, Quality::Fast, |_, _, _, _| panic!("nothing to paint"));
        assert!(matches!(answer, Err(Error::Size(it)) if it == size));
    }
}

#[test]
fn a_mistake_in_the_painting_is_told() {
    let mut still = open();
    let layers = Layers::room([64, 48]);
    let answer = still.start([64, 48], Quality::Fast, |layer, encoder, view, _| {
        // A pipeline for another format than the one that was asked for.
        let format = wgpu::TextureFormat::Rgba8Unorm;
        test_gpu().paint(layers.of(layer), encoder, view, format);
    });
    assert!(matches!(answer, Err(Error::Device(_))));
    clean(&mut still, &layers, Quality::Fast);
}

#[test]
fn a_device_that_is_gone_is_noticed() {
    let gpu = Gpu::open();
    let mut still = Still::open(&gpu.device, &gpu.queue, &intel()).unwrap();
    gpu.device.destroy();
    let answer = still.start([64, 48], Quality::Fast, |_, _, _, _| {});
    assert!(matches!(answer, Err(Error::DeviceLost)), "{answer:?}");
}

#[test]
fn a_missing_library_says_what_to_run() {
    let gpu = test_gpu();
    let folder = Path::new("/nowhere");
    let Err(error) = Still::open(&gpu.device, &gpu.queue, folder) else {
        panic!("there is nothing");
    };
    assert_eq!(
        error.to_string(),
        "there is no Open Image Denoise in /nowhere; \
         run `python3 engine/denoise/get_intel.py`"
    );
}

#[test]
fn both_sides_name_the_same_library() {
    let script = include_str!("../../get_intel.py");
    let version = Still::FOLDER.rsplit('/').next().unwrap();
    assert!(script.contains(&format!("VERSION = \"{version}\"")));
}
