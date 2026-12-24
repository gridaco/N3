//! Pictures of lights that others drew, drawn again from the same USD files.
//!
//! They come from Anders Langlands' light comparison and check what no picture of our own
//! can: that size, power, temperature and cone mean what USD says.
//!
//! They say nothing about soft edges, because none of them has any, and nothing about focus.
//! Some have a focus, but with a white tint, and then USD's formula changes nothing.

use std::path::Path;

use exr::prelude::{ReadChannels, ReadLayers};
use glam::{DVec3, UVec2, Vec3, vec3};
use n3_hydra::{Follower, Stage};
use n3_render::{Light, Needs, RaySearch, Renderer, Seen};

/// How far all light of a picture together may be off. The one that comes closest to this is
/// the narrow cone of `rect` 19, where theirs is 0.12% darker than USD's formula, summed up
/// over the lamp. The others are within 0.1% of ours.
const TOTAL: f64 = 0.0025;
/// How far the usual place in a picture may be off.
const USUAL: f64 = 0.01;

/// Both pictures are averaged to this many cells across, so that single pixels and the way
/// they are filtered do not matter.
const CELLS: usize = 32;

#[test]
fn light_is_as_bright_as_in_the_pictures_of_others() {
    let folder =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/usd/light-comparison/luxtest");
    let mut renderer = renderer();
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
        let mut stage = Stage::open(folder.join(format!("{light}.usda"))).unwrap();
        stage.show_frame(f64::from(frame));
        let ours = cells(&draw(&mut renderer, stage));
        let file = folder.join(format!("embree/{light}-embree.{frame:04}.exr"));
        let theirs = cells(&read(&file)).map(|cell| cell / rounding(light, frame));

        let sum = |cells: &[DVec3]| cells.iter().sum::<DVec3>().element_sum();
        let total = sum(&ours) / sum(&theirs) - 1.0;
        let usual = usual_difference(&ours, &theirs);
        println!(
            "{light:8} {frame:2}: total {:+.3}%, usual {:.2}%",
            100.0 * total,
            100.0 * usual
        );
        if total.abs() > TOTAL || usual > USUAL {
            wrong.push((light, frame, total, usual));
        }
    }
    assert!(wrong.is_empty(), "too far off: {wrong:?}");
}

fn renderer() -> Renderer {
    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
    let adapter = pollster::block_on(instance.request_adapter(&Default::default())).unwrap();
    let needs = Needs::of(&adapter, RaySearch::Software);
    let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
        required_features: needs.features,
        required_limits: needs.limits,
        ..Default::default()
    }))
    .unwrap();
    Renderer::new(&device, &queue, RaySearch::Software).unwrap()
}

fn draw(renderer: &mut Renderer, stage: Stage) -> Vec<Vec3> {
    let mut scene = renderer.new_scene().unwrap();
    let mut follower = Follower::new(stage);
    follower.update(&mut scene).unwrap();
    let [id] = follower.lights("/")[..] else {
        panic!("there is not one light")
    };
    let path = follower.path(Seen::Light(id)).unwrap();
    let missing = follower.missing();
    assert_eq!(missing.iter().find(|missing| missing.path == path), None);
    // The others show only light that arrives directly, from lights that nobody sees.
    let light = *scene.light(id).unwrap();
    let hidden = Light {
        seen_by_camera: false,
        ..light
    };
    scene.set_light(id, hidden).unwrap();

    let mut cameras = follower.cameras().iter();
    let camera = cameras.find(|camera| camera.path == "/cameras/camera1");
    let size = UVec2::splat(256);
    let camera = camera.unwrap().for_renderer().for_picture(size);
    let mut picture = renderer.new_picture(size, camera).unwrap();
    picture.set_bounces(0);
    renderer.finish(&mut scene, &mut picture, 256).unwrap();
    picture.read_color().unwrap()
}

/// The pixels of a square EXR picture, row by row from the top.
fn read(file: &Path) -> Vec<Vec3> {
    let image = exr::prelude::read()
        .no_deep_data()
        .largest_resolution_level()
        .rgb_channels(
            |size, _| (size.width(), vec![Vec3::ZERO; size.area()]),
            |(width, pixels), at, (r, g, b): (f32, f32, f32)| {
                pixels[at.y() * *width + at.x()] = vec3(r, g, b);
            },
        )
        .first_valid_layer()
        .all_attributes()
        .non_parallel()
        .from_file(file)
        .unwrap();
    image.layer_data.channel_data.pixels.1
}

/// What the other renderer's arithmetic did to its picture.
///
/// The size of a distant light is 1 - cos(half its angle). For a light as narrow as the sun
/// single precision keeps only the first two or three digits, and the light comes out 0.249%
/// too dark. Ours has the exact value.
fn rounding(light: &str, frame: u32) -> f64 {
    if (light, frame) != ("distant", 14) {
        return 1.0;
    }
    let half = (0.53f64 / 2.0).to_radians();
    f64::from(1.0 - half.cos() as f32) / (1.0 - half.cos())
}

fn cells(pixels: &[Vec3]) -> [DVec3; CELLS * CELLS] {
    let width = pixels.len().isqrt();
    let side = width / CELLS;
    let mut cells = [DVec3::ZERO; CELLS * CELLS];
    for (i, pixel) in pixels.iter().enumerate() {
        cells[i / width / side * CELLS + i % width / side] += pixel.as_dvec3();
    }
    cells.map(|cell| cell / (side * side) as f64)
}

/// Of all cells that are not almost black, half are closer than this.
fn usual_difference(ours: &[DVec3], theirs: &[DVec3]) -> f64 {
    let brightest = theirs.iter().map(|cell| cell.max_element());
    let brightest = brightest.fold(0.0, f64::max);
    let mut differences: Vec<f64> = ours
        .iter()
        .zip(theirs)
        .filter(|(_, theirs)| theirs.max_element() > 0.03 * brightest)
        .map(|(ours, theirs)| (ours - theirs).abs().element_sum() / theirs.element_sum())
        .collect();
    differences.sort_by(f64::total_cmp);
    differences[differences.len() / 2]
}

#[test]
fn the_correction_is_as_large_as_the_text_says() {
    assert!((rounding("distant", 14) - (1.0 - 0.002_49)).abs() < 1e-6);
}
