//! Textures that the host has made and draws into, and drawings that are only partly there.

use glam::{UVec2, Vec4};
use wgpu::TextureFormat;

use super::artwork::camera;
use super::holes::sheet;
use super::lights::{seen, unseen};
use super::materials::add;
use super::*;
use crate::{Encoding, Error, FirstHit, Layer, LightForm, SceneError, Seen, Texture, TextureId};

/// One that the host can draw into and the scene can read, after `change` went over it.
fn texture_of(
    gpu: &Gpu,
    size: UVec2,
    format: TextureFormat,
    change: impl FnOnce(&mut wgpu::TextureDescriptor),
) -> wgpu::Texture {
    let mut descriptor = wgpu::TextureDescriptor {
        label: Some("the host's own"),
        size: wgpu::Extent3d {
            width: size.x,
            height: size.y,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
        texture_binding_view_dimension: None,
    };
    change(&mut descriptor);
    gpu.device.create_texture(&descriptor)
}

/// The host does this itself, without telling anybody.
fn draw_into(texture: &wgpu::Texture, bytes: &[u8]) {
    let size = texture.size();
    let layout = wgpu::TexelCopyBufferLayout {
        offset: 0,
        bytes_per_row: Some(bytes.len() as u32 / size.height),
        rows_per_image: None,
    };
    let queue = &test_gpu().queue;
    queue.write_texture(texture.as_image_copy(), bytes, layout, size);
    queue.submit([]);
}

/// A card with a drawing that covers four by four meters.
fn hang_up(scene: &mut Scene, texture: TextureId, encoding: Encoding) {
    let (points, triangles) = sheet();
    let places: Vec<Vec2> = points.iter().map(|p| p.truncate() / 2.0 + 0.5).collect();
    let shape = Shape {
        points: &points,
        triangles: &triangles,
        normals: None,
        named: &[("st", NamedValues::Two(Values::Points(&places)))],
    };
    let material = Material::artwork(texture, "st", encoding);
    let object = Object {
        shape: scene.add_shape(&shape).unwrap(),
        material: scene.add_material(material).unwrap(),
        to_world: DAffine3::from_scale(dvec3(2.0, 2.0, 1.0)),
    };
    let id = scene.add_object(object).unwrap();
    let role = crate::Role {
        layer: Layer::Artwork,
        ..Default::default()
    };
    scene.set_role(id, role).unwrap();
}

/// What the drawing covers. If the picture is as large as the texture, each of its pixels shows one
/// of that. The colors are premultiplied.
fn picture_of(renderer: &mut Renderer, scene: &mut Scene, size: UVec2, samples: u32) -> Vec<Vec4> {
    // It shows as much however wide the picture is.
    let mut picture = renderer.new_picture(size, camera()).unwrap();
    picture.set_place_in_pixel(Some(Vec2::ZERO));
    picture.keep_layers(true).unwrap();
    renderer.finish(scene, &mut picture, samples).unwrap();
    assert_eq!(picture.broken_samples(), 0);
    picture.read_layer(Layer::Artwork).unwrap()
}

/// For example the host makes a new one for its window that has another size now, and forgets to tell.
#[test]
fn a_destroyed_texture_is_an_error_until_there_is_another() {
    let gpu = test_gpu();
    let mut renderer = renderer(RaySearch::Software);
    let size = uvec2(4, 2);
    let theirs = || {
        let texture = texture_of(&gpu, size, TextureFormat::R8Unorm, |_| {});
        draw_into(&texture, &[255; 8]);
        texture
    };
    let gone = theirs();
    let mut scene = renderer.new_scene().unwrap();
    let id = scene.add_texture_of(&gone).unwrap();
    hang_up(&mut scene, id, Encoding::Linear);
    let before = picture_of(&mut renderer, &mut scene, size, 1);

    gone.destroy();
    let mut picture = renderer.new_picture(size, camera()).unwrap();
    let mut fails = |scene: &mut Scene, picture: &mut Picture| {
        let error = renderer.finish(scene, picture, 1).unwrap_err();
        let is_known = matches!(&error, Error::Device(what) if what.contains("destroyed"));
        assert!(is_known, "{error}");
    };
    // First the card has everything already, and then there is something new for it.
    fails(&mut scene, &mut picture);
    let lamp = LightForm::Disk {
        center: DVec3::Z,
        right: 3.0 * Vec3::NEG_X,
        up: 3.0 * Vec3::Y,
    };
    let lamp = scene.add_light(seen(lamp, Vec3::ONE)).unwrap();
    fails(&mut scene, &mut picture);

    scene.set_texture_of(id, &theirs()).unwrap();
    renderer.finish(&mut scene, &mut picture, 1).unwrap();
    let hits = picture.read_first_hits().unwrap();
    let is_lamp = |hit: &FirstHit| hit.seen == Some(Seen::Light(lamp));
    assert!(hits.iter().any(is_lamp), "{hits:?}");
    scene.remove_light(lamp).unwrap();
    assert_eq!(picture_of(&mut renderer, &mut scene, size, 1), before);
}

#[test]
fn a_texture_of_the_host_shows_what_is_in_it() {
    let gpu = test_gpu();
    let mut renderer = renderer(RaySearch::Software);
    let size = uvec2(4, 2);
    let format = TextureFormat::Rgba8UnormSrgb;
    let bytes: Vec<u8> = (0..32)
        .map(|i| if i % 4 == 3 { 255 } else { 7 * i })
        .collect();
    let theirs = texture_of(&gpu, size, format, |_| {});
    draw_into(&theirs, &bytes);
    let mut scene = renderer.new_scene().unwrap();
    let id = scene.add_texture_of(&theirs).unwrap();
    let before = scene.version();
    scene.texture_has_changed(id).unwrap();
    assert_eq!(scene.version(), before, "nobody sees it yet");
    hang_up(&mut scene, id, Encoding::Linear);
    let shown = picture_of(&mut renderer, &mut scene, size, 1);

    let mut known = renderer.new_scene().unwrap();
    let copy = |bytes| Texture {
        size,
        format,
        bytes,
    };
    let copied = known.add_texture(&copy(&bytes)).unwrap();
    hang_up(&mut known, copied, Encoding::Linear);
    assert_eq!(shown, picture_of(&mut renderer, &mut known, size, 1));
    let is_there = |color: &Vec4| color.w == 1.0 && color.x < color.y;
    assert!(shown.iter().all(is_there), "{shown:?}");

    // The host draws something else, and the pictures start over when it says so.
    let mut picture = renderer.new_picture(size, camera()).unwrap();
    renderer.finish(&mut scene, &mut picture, 1).unwrap();
    let edition = picture.edition();
    let other: Vec<u8> = bytes.iter().rev().map(|byte| byte | 128).collect();
    draw_into(&theirs, &other);
    renderer.finish(&mut scene, &mut picture, 1).unwrap();
    assert_eq!(picture.edition(), edition);
    scene.texture_has_changed(id).unwrap();
    renderer.finish(&mut scene, &mut picture, 1).unwrap();
    assert_ne!(picture.edition(), edition);
    known.set_texture(copied, &copy(&other)).unwrap();
    let changed = picture_of(&mut renderer, &mut scene, size, 1);
    assert_eq!(changed, picture_of(&mut renderer, &mut known, size, 1));
    assert_ne!(changed, shown);

    // It gets a larger one.
    let larger = texture_of(&gpu, uvec2(8, 4), TextureFormat::R8Unorm, |_| {});
    draw_into(&larger, &[255; 32]);
    let version = scene.version();
    scene.set_texture_of(id, &larger).unwrap();
    assert_ne!(scene.version(), version);
    let red = picture_of(&mut renderer, &mut scene, size, 1);
    assert!(
        red.iter()
            .all(|color| *color == Vec4::new(1.0, 0.0, 0.0, 1.0))
    );
}

/// The scene has to look again where a sky is bright. If it did not, the light would still be
/// right, but found in another way and with much more noise.
#[test]
fn a_sky_of_the_host_may_change() {
    let mut renderer = renderer(RaySearch::Software);
    let size = uvec2(16, 8);
    let format = TextureFormat::Rgba32Float;
    let with_sun_at = |place: usize| {
        let mut pixels = vec![Vec4::splat(0.01); size.element_product() as usize];
        pixels[place] = Vec4::splat(100.0);
        pixels
    };
    let under = |make: &dyn Fn(&mut Scene) -> TextureId| {
        let mut scene = renderer.new_scene().unwrap();
        let wall = DAffine3::from_scale(dvec3(3.0, 3.0, 1.0));
        add(&mut scene, &sheet(), Material::matte(Vec3::ONE), wall);
        let picture = make(&mut scene);
        let to_world = Default::default();
        let sky = LightForm::Dome { picture, to_world };
        scene.add_light(unseen(sky, Vec3::ONE)).unwrap();
        (scene, picture)
    };
    // Both are in front of the wall, but far apart.
    let [first, second] = [3 * 16 + 5, 5 * 16 + 10].map(with_sun_at);
    let theirs = texture_of(&test_gpu(), size, format, |_| {});
    draw_into(&theirs, bytemuck::cast_slice(&first));
    let (mut scene, id) = under(&|scene| scene.add_texture_of(&theirs).unwrap());
    let known = [&first, &second].map(|pixels| {
        let bytes = bytemuck::cast_slice(pixels);
        let texture = Texture {
            size,
            format,
            bytes,
        };
        under(&|scene| scene.add_texture(&texture).unwrap()).0
    });
    let mut show = |scene: &mut Scene| {
        let mut picture = renderer.new_picture(uvec2(16, 16), camera()).unwrap();
        renderer.finish(scene, &mut picture, 4).unwrap();
        picture.read_color().unwrap()
    };
    let [first, second_known] = known.map(|mut scene| show(&mut scene));
    assert_eq!(show(&mut scene), first);
    draw_into(&theirs, bytemuck::cast_slice(&second));
    scene.texture_has_changed(id).unwrap();
    let changed = show(&mut scene);
    assert_eq!(changed, second_known);
    assert!(changed.iter().all(|color| color.x > 0.1) && changed != first);
}

#[test]
fn a_texture_that_cannot_be_used_says_why() {
    let gpu = test_gpu();
    let renderer = renderer(RaySearch::Software);
    let mut scene = renderer.new_scene().unwrap();
    let size = uvec2(4, 4);
    let color = TextureFormat::Rgba8Unorm;
    let theirs = texture_of(&gpu, size, color, |_| {});
    let sound = scene.add_texture_of(&theirs).unwrap();
    let mut refusal = |texture: &wgpu::Texture| {
        let refusals = [
            scene.add_texture_of(texture).map(drop),
            scene.set_texture_of(sound, texture),
        ];
        let [one, other] = refusals.map(|refused| match refused {
            Err(Error::Scene(why)) => why,
            other => panic!("{other:?}"),
        });
        assert_eq!(one, other);
        one
    };
    for format in [TextureFormat::Rgba8Uint, TextureFormat::Depth32Float] {
        let texture = texture_of(&gpu, size, format, |_| {});
        assert_eq!(refusal(&texture), SceneError::Format(format));
    }
    let target = wgpu::TextureUsages::RENDER_ATTACHMENT;
    type Change<'a> = &'a dyn Fn(&mut wgpu::TextureDescriptor);
    let changes: [(&str, Change); 4] = [
        ("flat", &|texture| {
            texture.dimension = wgpu::TextureDimension::D3;
        }),
        ("layer", &|texture| texture.size.depth_or_array_layers = 2),
        ("sample", &|texture| {
            texture.sample_count = 4;
            texture.usage |= target;
        }),
        ("TEXTURE_BINDING", &|texture| texture.usage = target),
    ];
    for (word, change) in changes {
        let why = refusal(&texture_of(&gpu, size, color, change)).to_string();
        assert!(why.contains(word), "{why}");
    }
    let foreign = texture_of(&open_gpu(|limits| limits), size, color, |_| {});
    let gone = texture_of(&gpu, size, color, |_| {});
    gone.destroy();
    for texture in [foreign, gone] {
        let why = refusal(&texture).to_string();
        assert!(why.contains("another device"), "{why}");
    }

    scene.remove_texture(sound).unwrap();
    let unknown = SceneError::Unknown("texture");
    assert_eq!(scene.texture_has_changed(sound), Err(unknown.clone()));
    let set = scene.set_texture_of(sound, &theirs);
    assert!(matches!(set, Err(Error::Scene(why)) if why == unknown));
}

/// From sRGB to light.
fn decoded(color: f64) -> f64 {
    if color <= 0.04045 {
        color / 12.92
    } else {
        ((color + 0.055) / 1.055).powf(2.4)
    }
}

/// All steps of every channel, where a drawing is opaque and where it is only partly there.
#[test]
fn drawings_keep_their_colors_where_they_are_partly_there() {
    let mut renderer = renderer(RaySearch::Software);
    let alphas = [255_u32, 128, 51, 9];
    let size = uvec2(256, alphas.len() as u32);
    // No color is more than alpha, or it would be brighter than white.
    let row = |alpha: u32| {
        (0..256).map(move |i: u32| [i.min(alpha), alpha - i.min(alpha), i % (alpha + 1), alpha])
    };
    let pixels: Vec<[u8; 4]> = alphas
        .into_iter()
        .flat_map(row)
        .map(|pixel| pixel.map(|number| number as u8))
        .collect();
    let drawing = Texture {
        size,
        format: TextureFormat::Rgba8Unorm,
        bytes: bytemuck::cast_slice(&pixels),
    };
    for encoding in [Encoding::Linear, Encoding::Srgb] {
        let mut scene = renderer.new_scene().unwrap();
        // So bright that anything of it would show in the drawing.
        let sky = Sky {
            light: Vec3::splat(1e3),
            backdrop: None,
        };
        scene.set_sky(sky).unwrap();
        let id = scene.add_texture(&drawing).unwrap();
        hang_up(&mut scene, id, encoding);
        let shown = picture_of(&mut renderer, &mut scene, size, 4096);
        for (shown, pixel) in shown.iter().zip(&pixels) {
            let [.., alpha] = *pixel;
            let share = f32::from(alpha) / 255.0;
            assert!((shown.w - share).abs() < 0.03, "{shown} for {pixel:?}");
            for channel in 0..3 {
                let own = f64::from(pixel[channel]) / f64::from(alpha);
                let right = match encoding {
                    Encoding::Linear => own,
                    Encoding::Srgb => decoded(own),
                };
                let found = f64::from(shown[channel] / shown.w);
                let off = (found - right).abs();
                assert!(
                    off < 1e-4 * right + 1e-7,
                    "{encoding:?}, {pixel:?}: {found}, not {right}"
                );
            }
        }
    }
}

/// Between a pixel and an empty one there is less of the same color. If somebody divided by alpha
/// before that is blended, or not at all, it would get darker.
#[test]
fn drawings_have_no_dark_edges() {
    let mut renderer = renderer(RaySearch::Software);
    let orange = [255, 128, 0, 255];
    let drawing = Texture {
        size: uvec2(2, 1),
        format: TextureFormat::Rgba8Unorm,
        bytes: &[orange, [0; 4]].concat(),
    };
    let mut scene = renderer.new_scene().unwrap();
    let id = scene.add_texture(&drawing).unwrap();
    hang_up(&mut scene, id, Encoding::Linear);
    let size = uvec2(16, 2);
    let shown = picture_of(&mut renderer, &mut scene, size, 1024);
    for (i, shown) in shown.iter().enumerate() {
        // From the middle of the first pixel to that of the second.
        let place = ((i % 16) as f32 + 0.5) / 8.0 - 0.5;
        let alpha = 1.0 - place.clamp(0.0, 1.0);
        assert!((shown.w - alpha).abs() < 0.06, "{i}: {shown}, not {alpha}");
        let right = shown.w * vec3(1.0, 128.0 / 255.0, 0.0);
        let off = (shown.truncate() - right).abs().max_element();
        assert!(off < 1e-5, "{i}: {shown}");
    }
}
