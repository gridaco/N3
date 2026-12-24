//! What becomes of a picture when the graphics card is restarted.

use super::*;
use crate::scene::known::KnownDome;
use crate::{OpenPbr, Texture};

/// A shiny ball under a sky with a picture. The card has not heard of anything yet, not even
/// of the tables that the renderer always needs.
fn open() -> (Renderer, Scene, Picture) {
    let renderer = renderer(RaySearch::Software);
    let mut scene = renderer.new_scene().unwrap();
    let (points, triangles) = &ball(16);
    let shape = Shape {
        points,
        triangles,
        normals: None,
        named: &[],
    };
    let shiny = Material {
        settings: OpenPbr {
            base_color: vec3(0.8, 0.3, 0.1),
            specular_roughness: 0.2,
            ..Default::default()
        },
        ..Default::default()
    };
    let ball = Object {
        shape: scene.add_shape(&shape).unwrap(),
        material: scene.add_material(shiny).unwrap(),
        to_world: DAffine3::IDENTITY,
    };
    scene.add_object(ball).unwrap();
    let sky = KnownDome::colorful(uvec2(8, 4)).light(&mut scene);
    scene.add_light(sky).unwrap();
    let place = DAffine3::from_translation(dvec3(0.0, 0.0, 3.0));
    let camera = Camera::centered(place, Projection::Perspective, 1.0, 1.0);
    let picture = renderer.new_picture(uvec2(16, 16), camera).unwrap();
    (renderer, scene, picture)
}

#[test]
fn nothing_is_missing_after_a_restart() {
    let [right, again] = [false, true].map(|is_restarted| {
        let (mut renderer, mut scene, mut picture) = open();
        if is_restarted {
            renderer.gpu.lose_uploads();
        }
        renderer.finish(&mut scene, &mut picture, 4).unwrap();
        assert_eq!(renderer.gpu.losses(), u32::from(is_restarted));
        picture.read_color().unwrap()
    });
    assert!(right.iter().all(|color| color.min_element() > 0.0));
    assert!(again == right);
}

/// Nobody knows which pictures were drawn without what was lost. So all start over.
#[test]
fn a_restart_changes_the_scene() {
    let (mut renderer, mut scene, mut picture) = open();
    renderer.finish(&mut scene, &mut picture, 4).unwrap();
    let version = scene.version();
    // Nothing shows it, so this alone changes nothing.
    let texture = Texture {
        size: uvec2(1, 1),
        format: wgpu::TextureFormat::Rgba8Unorm,
        bytes: &[0; 4],
    };
    scene.add_texture(&texture).unwrap();
    renderer.finish(&mut scene, &mut picture, 4).unwrap();
    assert_eq!(scene.version(), version);

    scene.add_texture(&texture).unwrap();
    renderer.gpu.lose_uploads();
    let everything = wgpu::PollType::wait_indefinitely();
    renderer.gpu.device.poll(everything).unwrap();
    renderer.finish(&mut scene, &mut picture, 4).unwrap();
    assert_ne!(scene.version(), version);
}

/// Even when nobody draws any further.
#[test]
fn a_picture_that_misses_something_is_not_handed_out() {
    let (mut renderer, mut scene, mut picture) = open();
    renderer.finish(&mut scene, &mut picture, 4).unwrap();
    picture.lose_a_slice();
    assert!(matches!(picture.read_color(), Err(Error::LostWork)));
    assert!(matches!(picture.read_first_hits(), Err(Error::LostWork)));
    let corner = picture.read_first_hit(UVec2::ZERO);
    assert!(matches!(corner, Err(Error::LostWork)));
    // It is noticed when drawing goes on, too. After that, all is well.
    let lost = renderer.finish(&mut scene, &mut picture, 4);
    assert!(matches!(lost, Err(Error::LostWork)));
    renderer.finish(&mut scene, &mut picture, 4).unwrap();
    assert!(picture.read_color().is_ok());
}
