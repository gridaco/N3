use glam::{DAffine3, Vec3, uvec2, vec3, vec4};
use n3_render::{Camera, Material, Object, Projection, RaySearch, Shape, Sky};

use super::*;
use crate::drawing::open_card;

fn from_half([low, high]: [u8; 2]) -> f32 {
    let bits = u32::from(u16::from_le_bytes([low, high]));
    let (power, digits) = (bits >> 10 & 0x1f, bits & 0x3ff);
    assert!(bits >> 15 == 0 && power < 31, "{bits:#x} is not a color");
    match power {
        0 => digits as f32 * 2f32.powi(-24),
        _ => (1024 + digits) as f32 * 2f32.powi(power as i32 - 25),
    }
}

/// Something matte in the upper right corner, over the background of the host. The first row that
/// the host gets is the lowest.
#[test]
fn colors_and_depths_arrive_as_the_host_wants_them() {
    let (device, queue) = open_card().unwrap();
    let mut renderer = Renderer::new(&device, &queue, RaySearch::Software).unwrap();
    let mut scene = renderer.new_scene().unwrap();
    let sky = Sky {
        light: Vec3::ONE,
        backdrop: None,
    };
    scene.set_sky(sky).unwrap();
    let points = [[0.0, 0.0], [9.0, 0.0], [9.0, 9.0], [0.0, 9.0]];
    let shape = Shape {
        points: &points.map(|[x, y]| vec3(x, y, -2.0)),
        triangles: &[[0, 1, 2], [0, 2, 3]],
        normals: None,
        named: &[],
    };
    let color = vec3(0.5, 0.25, 0.125);
    let object = Object {
        shape: scene.add_shape(&shape).unwrap(),
        material: scene.add_material(Material::matte(color)).unwrap(),
        to_world: DAffine3::IDENTITY,
    };
    scene.add_object(object).unwrap();

    // The second one has an odd number of pixels.
    for size in [uvec2(16, 8), uvec2(15, 7)] {
        let camera = Camera::centered(DAffine3::IDENTITY, Projection::Perspective, 1.0, 2.0);
        let live = renderer.new_live_picture(size, camera).unwrap();
        let mut picture = CleanPicture::new(&device, &queue, live, &CleanPicture::intel()).unwrap();
        picture.show_noise(true);
        let mut handover = Handover::new(&device, &queue, size);
        let pixels = size.element_product() as usize;
        let (mut colors, mut depths) = (vec![0; 8 * pixels], vec![0; 4 * pixels]);
        let background = vec4(0.1, 0.2, 0.3, 0.4);
        let terms = [0.3, 0.1, 0.5, 1.0];
        let mut take = |picture: &mut CleanPicture, renderer: &mut Renderer| {
            let is_there = handover.take(renderer, picture, background, 2.0, terms);
            assert_eq!(handover.copy_colors(&mut colors), is_there);
            assert_eq!(handover.copy_depths(&mut depths), is_there);
            assert!(!handover.copy_colors(&mut [0; 8]), "that is too small");
            is_there
        };
        assert!(
            !take(&mut picture, &mut renderer),
            "there is no picture yet"
        );
        let has_enough = |picture: &CleanPicture| {
            let full = picture.live().full();
            full.is_some_and(|full| full.samples() >= 64 && !full.is_provisional())
        };
        while !has_enough(&picture) {
            let budget = picture.live().usual_budget(&scene);
            picture.advance(&mut renderer, &mut scene, budget).unwrap();
            take(&mut picture, &mut renderer);
        }
        assert!(take(&mut picture, &mut renderer), "it is still there");
        assert!(handover.has_arrived());
        // If the card loses the next one, this is what is still there.
        handover.receipt += 1;
        assert!(!handover.has_arrived());

        let halves: Vec<f32> = (colors.as_chunks().0.iter())
            .map(|half| from_half(*half))
            .collect();
        let depths: &[[u8; 4]] = depths.as_chunks().0;
        for (i, (found, depth)) in halves.as_chunks().0.iter().zip(depths).enumerate() {
            let at = uvec2(i as u32 % size.x, i as u32 / size.x);
            let from_middle = at.as_vec2() + 0.5 - 0.5 * size.as_vec2();
            let is_there = from_middle.min_element() > 0.0;
            let to_edge = from_middle.abs().min_element();
            let found = Vec4::from(*found);
            // Pixels also see a little of what is around them.
            let covered = (found.w - background.w) / (1.0 - background.w);
            if to_edge >= 1.5 {
                let right = f32::from(is_there);
                assert!((covered - right).abs() < 1e-3, "{size}, {at}: {found}");
            }
            let right = covered * (2.0 * color).extend(1.0) + (1.0 - covered) * background;
            let off = (found - right).abs().max_element();
            assert!(off < 0.02, "{size}, {at}: {found}, not {right}");
            if to_edge > 0.0 {
                let depth = f32::from_ne_bytes(*depth);
                let right = if is_there { 0.35 } else { 1.0 };
                assert!((depth - right).abs() < 1e-5, "{size}, {at}: {depth}");
            }
        }
    }
}
