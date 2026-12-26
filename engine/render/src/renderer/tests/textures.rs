//! What textures look like on a surface, against the same reading in Rust.

use glam::{DVec2, DVec4, UVec2, Vec4, dvec4, vec4};
use wgpu::{AstcBlock, AstcChannel, TextureFormat};

use super::looks::{Place, looks, showing, tiles};
use super::*;
use crate::{Beyond, SceneError, Step, Texture, TextureId};

const SIZE: UVec2 = uvec2(3, 5);

/// Different numbers in each pixel, from the top left.
fn pixels() -> Vec<Vec4> {
    let pixel = |i: u32| {
        let i = i as f32;
        vec4(i, 100.0 - 3.0 * i, (i * i) % 7.0, 0.5 * i)
    };
    (0..SIZE.element_product()).map(pixel).collect()
}

const OTHERWISE: Vec4 = vec4(-1.0, -2.0, -3.0, -4.0);

/// The pixel of a row that stands for one that may lie beyond its ends.
fn back_inside(at: i64, count: i64, beyond: Beyond) -> Option<i64> {
    match beyond {
        Beyond::Repeat => Some(at.rem_euclid(count)),
        Beyond::Mirror => {
            let at = at.rem_euclid(2 * count);
            Some(if at < count { at } else { 2 * count - 1 - at })
        }
        Beyond::Clamp => Some(at.clamp(0, count - 1)),
        Beyond::Nothing => (0..count).contains(&at).then_some(at),
    }
}

fn read(pixels: &[Vec4], place: DVec2, beyond: [Beyond; 2]) -> DVec4 {
    let at = DVec2::new(place.x, 1.0 - place.y) * SIZE.as_dvec2() - 0.5;
    let (low, share) = (at.floor(), at - at.floor());
    let pixel = |right: i64, down: i64| {
        let x = back_inside(low.x as i64 + right, SIZE.x.into(), beyond[0]);
        let y = back_inside(low.y as i64 + down, SIZE.y.into(), beyond[1]);
        let found = x
            .zip(y)
            .map(|(x, y)| pixels[(y * i64::from(SIZE.x) + x) as usize]);
        found.unwrap_or(OTHERWISE).as_dvec4()
    };
    let row = |down| pixel(0, down).lerp(pixel(1, down), share.x);
    row(0).lerp(row(1), share.y)
}

/// Shows a texture on tiles, at the place that each tile says.
struct Wall {
    renderer: Renderer,
    scene: Scene,
    shape: crate::ShapeId,
    tiles: usize,
}

impl Wall {
    fn new(places: &[Vec2]) -> Self {
        let renderer = renderer(RaySearch::Software);
        let mut scene = renderer.new_scene().unwrap();
        let (points, triangles) = tiles(places.len());
        let shape = Shape {
            points: &points,
            triangles: &triangles,
            normals: None,
            named: &[("st", NamedValues::Two(Values::Triangles(places)))],
        };
        Self {
            shape: scene.add_shape(&shape).unwrap(),
            renderer,
            scene,
            tiles: places.len(),
        }
    }

    fn material(&mut self, texture: TextureId, beyond: [Beyond; 2]) -> crate::MaterialId {
        let material = showing(|network| {
            let place = network.add(Step::Named {
                name: "st".into(),
                otherwise: Vec4::ZERO,
            });
            network.add(Step::Texture {
                texture,
                place,
                beyond,
                otherwise: OTHERWISE,
            })
        });
        self.scene.add_material(material).unwrap()
    }

    /// What is on each tile.
    fn show(&mut self, material: crate::MaterialId) -> Vec<Vec4> {
        let object = Object {
            shape: self.shape,
            material,
            to_world: DAffine3::IDENTITY,
        };
        let object = self.scene.add_object(object).unwrap();
        let places: Vec<Place> = (0..self.tiles)
            .map(|tile| Place::new(object, tile, vec2(0.2, 0.5)))
            .collect();
        let looks = looks(&self.renderer, &mut self.scene, DVec3::ZERO, &places);
        self.scene.remove_object(object).unwrap();
        looks.iter().map(super::looks::Look::base).collect()
    }
}

#[test]
fn textures_are_blended_and_go_on_beyond_their_edges() {
    let steps = 41;
    let along = |i: usize| -2.3 + 5.6 * i as f32 / (steps - 1) as f32;
    let places: Vec<Vec2> = (0..steps * steps)
        .map(|i| vec2(along(i % steps), along(i / steps)))
        .collect();
    let mut wall = Wall::new(&places);
    let pixels = pixels();
    let texture = Texture {
        size: SIZE,
        format: TextureFormat::Rgba32Float,
        bytes: bytemuck::cast_slice(&pixels),
    };
    let texture = wall.scene.add_texture(&texture).unwrap();
    let all = [
        Beyond::Repeat,
        Beyond::Mirror,
        Beyond::Clamp,
        Beyond::Nothing,
    ];
    for beyond in all.map(|sides| all.map(|ends| [sides, ends])).concat() {
        let material = wall.material(texture, beyond);
        for (ours, place) in wall.show(material).iter().zip(&places) {
            let right = read(&pixels, place.as_dvec2(), beyond);
            let off = (ours.as_dvec4() - right).abs().max_element();
            assert!(off < 3e-4, "{beyond:?} at {place}: {ours}, not {right}");
        }
    }
}

/// The first pixel is in the upper left corner.
#[test]
fn a_texture_stands_upright() {
    let mut wall = Wall::new(&[vec2(0.01, 0.99), vec2(0.99, 0.01)]);
    let pixels = pixels();
    let texture = Texture {
        size: SIZE,
        format: TextureFormat::Rgba32Float,
        bytes: bytemuck::cast_slice(&pixels),
    };
    let texture = wall.scene.add_texture(&texture).unwrap();
    let material = wall.material(texture, [Beyond::Clamp; 2]);
    assert_eq!(
        wall.show(material),
        [pixels[0], pixels[SIZE.element_product() as usize - 1]]
    );
}

/// The numbers in files of all common kinds, and what they stand for.
#[test]
fn textures_of_many_formats() {
    let linear = |byte: u8| {
        let c = f64::from(byte) / 255.0;
        if c <= 0.04045 {
            c / 12.92
        } else {
            ((c + 0.055) / 1.055).powf(2.4)
        }
    };
    let part = |byte: u8| f64::from(byte) / 255.0;
    let floats = [0.25_f32, -8.0, 3000.0, 0.75];
    // The same numbers in half precision.
    let halves = [0x3400_u16, 0xc800, 0x69dc, 0x3a00];
    let bytes = [200_u8, 100, 7, 51];
    let [r, g, b, a] = bytes;
    let cases: [(TextureFormat, &[u8], DVec4); 8] = [
        (
            TextureFormat::Rgba8Unorm,
            &bytes,
            dvec4(part(r), part(g), part(b), part(a)),
        ),
        // The fourth number is no color.
        (
            TextureFormat::Rgba8UnormSrgb,
            &bytes,
            dvec4(linear(r), linear(g), linear(b), part(a)),
        ),
        (
            TextureFormat::Bgra8UnormSrgb,
            &bytes,
            dvec4(linear(b), linear(g), linear(r), part(a)),
        ),
        (TextureFormat::R8Unorm, &[r], dvec4(part(r), 0.0, 0.0, 1.0)),
        (
            TextureFormat::Rg8Unorm,
            &[r, g],
            dvec4(part(r), part(g), 0.0, 1.0),
        ),
        (
            TextureFormat::R32Float,
            bytemuck::bytes_of(&floats[2]),
            dvec4(3000.0, 0.0, 0.0, 1.0),
        ),
        (
            TextureFormat::Rgba16Float,
            bytemuck::bytes_of(&halves),
            dvec4(0.25, -8.0, 3000.0, 0.75),
        ),
        (
            TextureFormat::Rgba32Float,
            bytemuck::bytes_of(&floats),
            dvec4(0.25, -8.0, 3000.0, 0.75),
        ),
    ];
    let mut wall = Wall::new(&[vec2(0.5, 0.5)]);
    for (format, bytes, right) in cases {
        let texture = Texture {
            size: UVec2::ONE,
            format,
            bytes,
        };
        let texture = wall.scene.add_texture(&texture).unwrap();
        let material = wall.material(texture, [Beyond::Clamp; 2]);
        let ours = wall.show(material)[0].as_dvec4();
        // The card decodes sRGB with a little less than 16 bits.
        assert!(
            ours.abs_diff_eq(right, 1e-4),
            "{format:?}: {ours}, not {right}"
        );
    }
}

#[test]
fn a_changed_texture_shows_at_once() {
    let mut wall = Wall::new(&[vec2(0.5, 0.5)]);
    let one = |color: &'static [u8; 4]| Texture {
        size: UVec2::ONE,
        format: TextureFormat::Rgba8Unorm,
        bytes: color,
    };
    let texture = wall.scene.add_texture(&one(&[255, 0, 0, 255])).unwrap();
    let other = wall.scene.add_texture(&one(&[0, 0, 255, 255])).unwrap();
    let material = wall.material(texture, [Beyond::Clamp; 2]);
    assert_eq!(wall.show(material), [vec4(1.0, 0.0, 0.0, 1.0)]);

    // Nobody sees this yet, so pictures need not start over.
    let before = wall.scene.version();
    wall.scene
        .set_texture(texture, &one(&[0, 255, 0, 255]))
        .unwrap();
    assert_eq!(wall.scene.version(), before);
    assert_eq!(wall.show(material), [vec4(0.0, 1.0, 0.0, 1.0)]);

    let object = Object {
        shape: wall.shape,
        material,
        to_world: DAffine3::IDENTITY,
    };
    wall.scene.add_object(object).unwrap();
    let before = wall.scene.version();
    wall.scene
        .set_texture(other, &one(&[0, 255, 0, 255]))
        .unwrap();
    assert_eq!(wall.scene.version(), before);
    // A larger one fits as well.
    let larger = Texture {
        size: uvec2(2, 1),
        format: TextureFormat::R8Unorm,
        bytes: &[255, 255],
    };
    wall.scene.set_texture(texture, &larger).unwrap();
    assert_ne!(wall.scene.version(), before);
    assert_eq!(wall.show(material), [vec4(1.0, 0.0, 0.0, 1.0)]);
}

#[test]
fn textures_with_mistakes_are_refused() {
    let renderer = renderer(RaySearch::Software);
    let mut scene = renderer.new_scene().unwrap();
    let mut refusal = |size, format, bytes: &[u8]| match scene.add_texture(&Texture {
        size,
        format,
        bytes,
    }) {
        Err(Error::Scene(why)) => why,
        other => panic!("{other:?}"),
    };
    let format = TextureFormat::Rgba8Unorm;
    let wrong_size = |expected, found| SceneError::WrongSize { expected, found };
    assert_eq!(refusal(uvec2(2, 1), format, &[0; 7]), wrong_size(8, 7));
    assert_eq!(refusal(uvec2(2, 1), format, &[0; 9]), wrong_size(8, 9));
    assert_eq!(refusal(uvec2(0, 1), format, &[]), wrong_size(0, 0));
    for format in [TextureFormat::Rgba8Uint, TextureFormat::Depth32Float] {
        assert_eq!(
            refusal(UVec2::ONE, format, &[0; 4]),
            SceneError::Format(format)
        );
    }
    let blocks = TextureFormat::Bc7RgbaUnorm;
    assert_eq!(refusal(uvec2(8, 4), blocks, &[0; 16]), wrong_size(32, 16));
    assert_eq!(
        refusal(uvec2(8, 6), blocks, &[0; 32]),
        SceneError::WrongTexture("its sides are not whole blocks")
    );
    let not_there = TextureFormat::Astc {
        block: AstcBlock::B4x4,
        channel: AstcChannel::Unorm,
    };
    assert!(scene.takes(blocks) && scene.takes(format) && !scene.takes(not_there));
}

/// A block of a compressed texture, written down bit by bit: from (1, 127, 201) to (255, 3, 201),
/// and the pixels go through all 16 steps.
#[test]
fn compressed_textures_have_the_right_colors() {
    let mut block = 1_u128 << 6;
    let ends = [0, 127, 63, 1, 100, 100, 127, 127];
    for (place, end) in ends.into_iter().enumerate() {
        block |= end << (7 + 7 * place);
    }
    block |= 0b11 << 63;
    for pixel in 1..16 {
        block |= pixel << (64 + 4 * pixel);
    }
    let corner = |pixel: u32| (vec2(pixel as f32 % 4.0, (pixel / 4) as f32) + 0.5) / 4.0;
    let places: Vec<Vec2> = (0..16).map(corner).collect();
    let mut wall = Wall::new(
        &places
            .iter()
            .map(|p| vec2(p.x, 1.0 - p.y))
            .collect::<Vec<_>>(),
    );
    let texture = Texture {
        size: UVec2::splat(4),
        format: TextureFormat::Bc7RgbaUnorm,
        bytes: &block.to_le_bytes(),
    };
    let texture = wall.scene.add_texture(&texture).unwrap();
    let material = wall.material(texture, [Beyond::Clamp; 2]);
    for (step, color) in wall.show(material).into_iter().enumerate() {
        // The format has 64ths of the way, and rounds.
        let share = (step as f32 * 64.0 / 15.0).round() / 64.0;
        let right = vec3(1.0, 127.0, 201.0).lerp(vec3(255.0, 3.0, 201.0), share) / 255.0;
        let off = (color.truncate() - right).abs().max_element();
        assert!(
            off < 0.6 / 255.0 && color.w == 1.0,
            "step {step}: {color}, not {right}"
        );
    }
}

#[test]
fn textures_and_materials_in_use_stay() {
    let mut wall = Wall::new(&[vec2(0.5, 0.5)]);
    let texture = Texture {
        size: UVec2::ONE,
        format: TextureFormat::R8Unorm,
        bytes: &[255],
    };
    let first = wall.scene.add_texture(&texture).unwrap();
    let second = wall.scene.add_texture(&texture).unwrap();
    let material = wall.material(first, [Beyond::Clamp; 2]);
    let scene = &mut wall.scene;
    let in_use = Err(SceneError::InUse("texture"));
    assert_eq!(scene.remove_texture(first), in_use);

    // Now it uses the other one.
    let other = showing(|network| {
        let place = network.add(Step::value(0.5));
        network.add(Step::Texture {
            texture: second,
            place,
            beyond: [Beyond::Clamp; 2],
            otherwise: Vec4::ZERO,
        })
    });
    scene.set_material(material, other.clone()).unwrap();
    scene.remove_texture(first).unwrap();
    assert_eq!(scene.remove_texture(second), in_use);
    let unknown = SceneError::Unknown("texture");
    assert_eq!(scene.remove_texture(first), Err(unknown.clone()));
    assert!(matches!(scene.set_texture(first, &texture), Err(Error::Scene(why)) if why == unknown));

    scene.remove_material(material).unwrap();
    scene.remove_texture(second).unwrap();
    // What once was a texture cannot be used any more.
    assert!(matches!(scene.add_material(other), Err(Error::Scene(why)) if why == unknown));
}
