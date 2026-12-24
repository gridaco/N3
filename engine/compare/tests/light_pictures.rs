//! Pictures of lights that others made, drawn again with our Cycles scenes.
//!
//! They come from Anders Langlands' light comparison and check what no picture of our own
//! can: that size, power, temperature, cone and focus mean what USD says.

use std::path::{Path, PathBuf};

use n3_compare::{Cycles, Filter, How, Look, Picture, Request};

/// How far the light of a whole picture may be off.
const TOTAL: f64 = 0.0025;
/// How far the usual part of a picture may be off. Noise alone reaches 0.9% at the samples below.
const USUAL: f64 = 0.01;

/// Both pictures are averaged to this many cells across, so their sizes need not match.
const CELLS: usize = 32;

#[test]
#[ignore = "draws with Blender, about a minute"]
fn the_same_light_as_in_the_pictures_of_others() {
    let cycles = Cycles::pinned().unwrap();
    let mut wrong = Vec::new();
    for (light, frame) in [
        ("cylinder", 18),
        ("cylinder", 28),
        ("disk", 18),
        ("disk", 28),
        ("distant", 2),
        ("distant", 14),
        ("rect", 4),
        ("rect", 9),
        ("rect", 17),
        ("rect", 19),
        ("rect", 28),
        ("sphere", 28),
    ] {
        let folder = fixtures().join("light-comparison/luxtest");
        let request = Request {
            camera: Some("/cameras/camera1".into()),
            size: Some([128, 128]),
            frame: Some(f64::from(frame)),
            // A tube is a glowing mesh for Cycles. Its light is found by chance and needs more
            // samples: with 144 the total still moves by 0.2% from one drawing to the next.
            samples: if light == "cylinder" { 1024 } else { 144 },
            // The others show only light that arrives directly, from lights nobody sees.
            bounces: 0,
            ..Request::new(folder.join(format!("{light}.usda")))
        };
        let how = How {
            filter: Filter::Box,
            lights_in_view: false,
            ..How::new(Look::Fair, 0)
        };
        let ours = cycles.draw(&cycles.open(&request).unwrap(), how).unwrap();
        let file = folder.join(format!("embree/{light}-embree.{frame:04}.exr"));
        let ours = cells(&ours.picture, 1.0);
        let theirs = cells(&Picture::read(&file).unwrap(), 1.0 / rounding(light, frame));

        let sum = |cells: &[[f64; 3]]| cells.iter().flatten().sum::<f64>();
        let total = sum(&ours) / sum(&theirs) - 1.0;
        let usual = usual_difference(&ours, &theirs);
        println!(
            "{light:8} {frame:2}: total {:+.3}%, usual {:.2}%",
            100.0 * total,
            100.0 * usual
        );
        if total.abs() > TOTAL || usual > USUAL {
            wrong.push(format!("{light} {frame}"));
        }
    }
    assert!(wrong.is_empty(), "too far off: {wrong:?}");
}

/// What the other renderer's arithmetic did to its picture.
///
/// The size of a distant light is 1 - cos(half its angle). For a light as narrow as the sun
/// single precision keeps only the first two or three digits, and the light comes out 0.249%
/// too dark. Their picture is darker than ours by just this, while ours has the exact value.
fn rounding(light: &str, frame: u32) -> f64 {
    if (light, frame) != ("distant", 14) {
        return 1.0;
    }
    let half = (0.53f64 / 2.0).to_radians();
    f64::from(1.0 - half.cos() as f32) / (1.0 - half.cos())
}

fn cells(picture: &Picture, factor: f64) -> Vec<[f64; 3]> {
    let width = picture.size()[0] as usize;
    let side = width / CELLS;
    let mut cells = vec![[0.0; 3]; CELLS * CELLS];
    for (i, pixel) in picture.pixels().iter().enumerate() {
        let cell = &mut cells[i / width / side * CELLS + i % width / side];
        for (sum, value) in cell.iter_mut().zip(pixel) {
            *sum += f64::from(*value) * factor / (side * side) as f64;
        }
    }
    cells
}

/// Of all cells that are not almost black, half are closer than this.
fn usual_difference(ours: &[[f64; 3]], theirs: &[[f64; 3]]) -> f64 {
    let strongest = |cell: &[f64; 3]| cell.iter().copied().fold(0.0, f64::max);
    let brightest = theirs.iter().map(strongest).fold(0.0, f64::max);
    let mut differences: Vec<f64> = ours
        .iter()
        .zip(theirs)
        .filter(|(_, theirs)| strongest(theirs) > 0.03 * brightest)
        .map(|(ours, theirs)| {
            let off: f64 = ours.iter().zip(theirs).map(|(a, b)| (a - b).abs()).sum();
            off / theirs.iter().sum::<f64>()
        })
        .collect();
    differences.sort_by(f64::total_cmp);
    differences[differences.len() / 2]
}

fn fixtures() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/usd")
}

#[test]
fn the_correction_is_as_large_as_the_text_says() {
    assert!((rounding("distant", 14) - (1.0 - 0.002_49)).abs() < 1e-6);
}
