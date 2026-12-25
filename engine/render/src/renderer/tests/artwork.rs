//! Drawings among things that are lit, and the two layers of a picture.

use glam::{Vec4, Vec4Swizzles, vec4};

use super::holes::{glowing, sheet};
use super::lights::{seen, unseen};
use super::materials::{add, made_of};
use super::*;
use crate::{
    Beyond, Binary, Layer, LightForm, ObjectId, OpenPbr, Rays, Role, Setting, Step, Texture,
    TextureId,
};

/// The way hosts show drawings: they light nothing.
const DRAWING: Role = Role {
    seen_by: Rays::all().difference(Rays::MATTE),
    order: 0,
    layer: Layer::Artwork,
};

/// Shows four by four meters, straight from the front. A [`sheet`] covers the middle.
pub(super) fn camera() -> Camera {
    let to_world = DAffine3::from_translation(2.0 * DVec3::Z);
    Camera::centered(to_world, Projection::Parallel, 2.0, 1.0)
}

fn at(z: f64) -> DAffine3 {
    DAffine3::from_translation(z * DVec3::Z)
}

/// A drawing of one color.
fn draw_on(scene: &mut Scene, color: Vec3, opacity: f32, to_world: DAffine3) -> ObjectId {
    let id = add(scene, &sheet(), glowing(color, opacity), to_world);
    scene.set_role(id, DRAWING).unwrap();
    id
}

/// A drawing from a texture.
fn hang_up(scene: &mut Scene, texture: TextureId, to_world: DAffine3) -> ObjectId {
    let mut material = Material::unlit(Vec3::ZERO);
    let place = material.network.add(Step::Named {
        name: "st".into(),
        otherwise: Vec4::ZERO,
    });
    let color = material.network.add(Step::Texture {
        texture,
        place,
        beyond: [Beyond::Clamp; 2],
        otherwise: Vec4::ZERO,
    });
    material.network.set(Setting::EmissionColor, color);
    let (points, triangles) = sheet();
    let places: Vec<Vec2> = points.iter().map(|p| p.truncate() / 2.0 + 0.5).collect();
    let shape = Shape {
        points: &points,
        triangles: &triangles,
        normals: None,
        named: &[("st", NamedValues::Two(Values::Points(&places)))],
    };
    let object = Object {
        shape: scene.add_shape(&shape).unwrap(),
        material: scene.add_material(material).unwrap(),
        to_world,
    };
    let id = scene.add_object(object).unwrap();
    scene.set_role(id, DRAWING).unwrap();
    id
}

/// So bright that anything of it would show.
fn dazzle(scene: &mut Scene) {
    scene.set_sky(Sky::even(Vec3::splat(1e3))).unwrap();
    let sun = LightForm::Sun {
        direction: vec3(0.3, -0.5, -1.0),
        angle: 0.01,
    };
    scene.add_light(unseen(sun, Vec3::splat(1e6))).unwrap();
}

/// What a screen shows for so much light, from 0 to 255.
fn on_screen(light: f32) -> f32 {
    255.0
        * if light <= 0.0031308 {
            12.92 * light
        } else {
            1.055 * light.powf(1.0 / 2.4) - 0.055
        }
}

/// Every one of the 256 steps comes out as it went in, whatever light falls on it.
#[test]
fn the_colors_of_a_drawing_arrive_as_they_are() {
    let steps: Vec<[u8; 4]> = (0..=255).map(|i| [i, 255 - i, i ^ 0x55, 255]).collect();
    let picture = Texture {
        size: uvec2(256, 1),
        format: wgpu::TextureFormat::Rgba8UnormSrgb,
        bytes: bytemuck::cast_slice(&steps),
    };
    // Just the drawing, one step in each column.
    let camera = Camera::centered(at(2.0), Projection::Parallel, 1.0, 1.0);
    let mut renderer = renderer(RaySearch::Software);
    let mut scene = renderer.new_scene().unwrap();
    dazzle(&mut scene);
    let texture = scene.add_texture(&picture).unwrap();
    hang_up(&mut scene, texture, DAffine3::IDENTITY);
    let size = uvec2(256, 8);
    let mut picture = renderer.new_picture(size, camera).unwrap();
    picture.keep_layers(true).unwrap();
    // The card decodes sRGB with only 12 bits, so dark steps are off by up to 0.4 before anything
    // happens to them.
    let through_the_middle = (Some(Vec2::ZERO), 1, 0, 3, 0.41);
    // As usual, everywhere in the pixels and a little around them. So those at the edges see less
    // of the drawing. The last channel has jumps, and is not right when it is blurred.
    let as_usual = (None, 256, 3, 2, 0.5);
    for (place, samples, edge, channels, allowed) in [through_the_middle, as_usual] {
        picture.set_place_in_pixel(place);
        renderer.finish(&mut scene, &mut picture, samples).unwrap();
        let drawn = picture.read_layer(Layer::Artwork).unwrap();
        let rest = picture.read_layer(Layer::Scene).unwrap();
        for (i, (color, rest)) in drawn.iter().zip(&rest).enumerate() {
            let pixel = uvec2(i as u32 % size.x, i as u32 / size.x);
            if pixel.min(size - 1 - pixel).min_element() < edge {
                continue;
            }
            assert_eq!((color.w, *rest), (1.0, Vec4::ZERO));
            for channel in 0..channels {
                let right = f32::from(steps[pixel.x as usize][channel]);
                let off = (on_screen(color[channel]) - right).abs();
                assert!(off < allowed, "{place:?}, {pixel}: {color}, off by {off}");
            }
        }
    }
}

/// Black stays black in the brightest light. And drawings do not light what is around them, but
/// they throw shadows.
#[test]
fn light_does_not_touch_a_drawing_or_come_from_it() {
    for search in searches() {
        let mut renderer = renderer(search);
        let mut show = |color: Option<Vec3>| {
            let mut scene = renderer.new_scene().unwrap();
            dazzle(&mut scene);
            let wall = DAffine3::from_scale(dvec3(5.0, 5.0, 1.0)) * at(-0.5);
            add(&mut scene, &sheet(), Material::matte(Vec3::ONE), wall);
            if let Some(color) = color {
                draw_on(&mut scene, color, 1.0, DAffine3::IDENTITY);
            }
            let mut picture = renderer.new_picture(uvec2(32, 32), camera()).unwrap();
            renderer.finish(&mut scene, &mut picture, 16).unwrap();
            picture.read_color().unwrap()
        };
        let is_drawing = |i: usize| {
            let from_middle = (uvec2(i as u32 % 32, i as u32 / 32).as_vec2() - 15.5).abs();
            from_middle.max_element() < 6.0
        };
        let is_wall = |i: usize| {
            let from_middle = (uvec2(i as u32 % 32, i as u32 / 32).as_vec2() - 15.5).abs();
            from_middle.max_element() > 10.0
        };
        let black = show(Some(Vec3::ZERO));
        let bare = show(None);
        for color in [Vec3::ZERO, vec3(1.0, 0.5, 0.25), Vec3::splat(1e5)] {
            for (i, seen) in show(Some(color)).into_iter().enumerate() {
                if is_drawing(i) {
                    assert_eq!(seen, color, "{search:?}, pixel {i}");
                } else if is_wall(i) {
                    assert_eq!(seen, black[i], "{search:?}, pixel {i} next to {color}");
                }
            }
        }
        let sum = |colors: &[Vec3]| {
            (0..colors.len())
                .filter(|i| is_wall(*i))
                .map(|i| colors[i].x)
                .sum::<f32>()
        };
        assert!(sum(&black) < 0.95 * sum(&bare), "there is no shadow");
    }
}

/// The light of what is seen first goes to its layer, together with its share of the pixel. What
/// is seen in the drawing's place, because that is only partly there, goes to its own.
#[test]
fn each_layer_has_its_own_light() {
    let shiny = made_of(OpenPbr {
        base_metalness: 1.0,
        base_color: Vec3::ONE,
        specular_roughness: 0.0,
        ..Default::default()
    });
    let pane = made_of(OpenPbr {
        transmission_weight: 1.0,
        specular_roughness: 0.0,
        geometry_thin_walled: true,
        ..Default::default()
    });
    let mut veil = Material::matte(Vec3::ONE);
    veil.settings.geometry_opacity = 0.25;
    // Without a shadow, so that everything else is as bright as the sky.
    let role = Role {
        seen_by: DRAWING.seen_by - Rays::SHADOW,
        ..DRAWING
    };
    // Behind the camera.
    let mirrored = DAffine3::from_scale(dvec3(9.0, 9.0, 1.0)) * at(3.0);
    for search in searches() {
        let mut renderer = renderer(search);
        // In front of the drawing and behind it, and how much of the picture is whose.
        let cases = [
            ("alone", None, None, at(0.0), 1.0, 0.0, 1.0),
            ("a veil", None, None, at(0.0), 0.25, 0.0, 0.25),
            (
                "a veil before a wall",
                None,
                Some(Material::matte(Vec3::ONE)),
                at(0.0),
                0.25,
                0.75,
                0.25,
            ),
            (
                "behind a veil",
                Some(veil.clone()),
                None,
                at(0.0),
                1.0,
                0.25,
                0.75,
            ),
            (
                "behind a pane",
                Some(pane.clone()),
                None,
                at(0.0),
                1.0,
                1.0,
                0.0,
            ),
            (
                "in a mirror",
                Some(shiny.clone()),
                None,
                mirrored,
                1.0,
                1.0,
                0.0,
            ),
        ];
        for (name, before, behind, place, there, of_scene, of_drawing) in cases {
            let mut scene = renderer.new_scene().unwrap();
            let sky = Sky {
                light: Vec3::splat(0.5),
                backdrop: None,
            };
            scene.set_sky(sky).unwrap();
            for (material, z) in [(before, 0.5), (behind, -0.5)] {
                if let Some(material) = material {
                    add(&mut scene, &sheet(), material, at(z));
                }
            }
            let drawing = draw_on(&mut scene, Vec3::X, there, place);
            scene.set_role(drawing, role).unwrap();
            let mut picture = renderer.new_picture(uvec2(32, 32), camera()).unwrap();
            picture.keep_layers(true).unwrap();
            renderer.finish(&mut scene, &mut picture, 1024).unwrap();
            assert_eq!(picture.broken_samples(), 0);
            let ours = picture.read_layer(Layer::Scene).unwrap();
            let drawn = picture.read_layer(Layer::Artwork).unwrap();
            let mut sums = [0.0; 2];
            for (i, (ours, drawn)) in ours.iter().zip(&drawn).enumerate() {
                assert_eq!(
                    drawn.xyz(),
                    drawn.w * Vec3::X,
                    "{search:?}, {name}, pixel {i}"
                );
                if of_drawing > 0.0 {
                    // The rest is matte and white, and all of its light comes from the sky.
                    let off = (ours.xyz() - 0.5 * ours.w).abs().max_element();
                    assert!(off < 1e-5, "{search:?}, {name}, pixel {i}: {ours}");
                } else {
                    // The drawing shows, but not as one.
                    assert!(
                        ours.w == 0.0 || ours.x > ours.y + 0.1 * ours.w,
                        "{name}, {i}: {ours}"
                    );
                }
                let from_middle = (uvec2(i as u32 % 32, i as u32 / 32).as_vec2() - 15.5).abs();
                if from_middle.max_element() < 6.0 {
                    sums[0] += ours.w / 144.0;
                    sums[1] += drawn.w / 144.0;
                }
            }
            for (sum, right) in sums.into_iter().zip([of_scene, of_drawing]) {
                assert!((sum - right).abs() < 0.005, "{search:?}, {name}: {sums:?}");
            }

            // Nothing of it is left when the camera looks elsewhere.
            let mut elsewhere = camera();
            elsewhere.to_world.translation.x = 50.0;
            picture.set_camera(elsewhere);
            renderer.finish(&mut scene, &mut picture, 1).unwrap();
            for layer in [Layer::Scene, Layer::Artwork] {
                let layer = picture.read_layer(layer).unwrap();
                assert!(layer.iter().all(|color| *color == Vec4::ZERO), "{name}");
            }
        }
    }
}

/// Things of all sorts, before and behind each other, and nothing behind them.
fn mixture(renderer: &Renderer) -> Scene {
    let mut scene = renderer.new_scene().unwrap();
    let sky = Sky {
        light: vec3(0.1, 0.2, 0.3),
        backdrop: None,
    };
    scene.set_sky(sky).unwrap();
    let place = |x, y, z| {
        DAffine3::from_translation(dvec3(x, y, z)) * DAffine3::from_scale(DVec3::splat(0.6))
    };
    let glass = made_of(OpenPbr {
        transmission_weight: 1.0,
        specular_roughness: 0.0,
        ..Default::default()
    });
    add(
        &mut scene,
        &ball(24),
        Material::default(),
        place(-0.8, 0.8, 0.0),
    );
    add(&mut scene, &ball(24), glass, place(0.8, 0.8, 0.0));
    draw_on(&mut scene, vec3(1.0, 0.3, 0.7), 0.35, place(-0.7, 0.4, 0.9));
    draw_on(&mut scene, vec3(0.2, 0.9, 0.4), 1.0, place(0.5, 0.4, -0.9));
    draw_on(&mut scene, vec3(0.3, 0.1, 5.0), 0.8, place(-0.2, -0.9, 0.0));
    // Its own light is that of a drawing, but what comes out from below its skin belongs to the scene.
    let wax = made_of(OpenPbr {
        subsurface_weight: 1.0,
        emission_luminance: 1.0,
        emission_color: vec3(0.2, 0.1, 0.0),
        ..Default::default()
    });
    let wax = add(&mut scene, &ball(24), wax, place(-1.3, -0.4, 0.0));
    scene.set_role(wax, DRAWING).unwrap();
    let lamp = LightForm::Rectangle {
        center: dvec3(1.4, -1.4, 0.2),
        right: Vec3::NEG_X,
        up: Vec3::Y,
    };
    scene.add_light(seen(lamp, vec3(3.0, 2.0, 1.0))).unwrap();
    scene
}

#[test]
fn both_layers_together_are_the_whole_picture() {
    let mut renderer = renderer(RaySearch::Software);
    let mut scene = mixture(&renderer);
    let mut picture = renderer.new_picture(uvec2(48, 48), camera()).unwrap();
    let mut whole = [Vec::new(), Vec::new()];
    for (keeps, whole) in [false, true].into_iter().zip(&mut whole) {
        picture.keep_layers(keeps).unwrap();
        assert_eq!(picture.keeps_layers(), keeps);
        // Not a power of two, so that the last bits are not right by chance.
        renderer.finish(&mut scene, &mut picture, 13).unwrap();
        assert_eq!(picture.broken_samples(), 0);
        let alphas = picture.read_alpha().unwrap();
        let colors = picture.read_color().unwrap().into_iter().zip(alphas);
        *whole = colors.map(|(color, alpha)| color.extend(alpha)).collect();
    }
    let [ordinary, whole] = whole;
    let scene_only = picture.read_layer(Layer::Scene).unwrap();
    let drawn = picture.read_layer(Layer::Artwork).unwrap();
    let mut mixed = 0;
    for (i, whole) in whole.iter().enumerate() {
        let sum = scene_only[i] + drawn[i];
        assert_eq!(sum.xyz(), whole.xyz(), "pixel {i}");
        // Seven and six thirteenths are one only up to rounding.
        assert!((sum.w - whole.w).abs() < 1e-6, "pixel {i}");
        // Whether the picture keeps them apart does not change what it shows.
        let allowed = 1e-6 * ordinary[i].abs().max(Vec4::ONE);
        let off = (whole - ordinary[i]).abs();
        assert!(
            off.cmple(allowed).all(),
            "pixel {i}: {whole}, not {}",
            ordinary[i]
        );
        mixed += u32::from(scene_only[i].w > 0.0 && drawn[i].w > 0.0);
    }
    assert!(mixed > 100, "only {mixed} pixels show both");
}

/// A sample is left out of both films or of none.
#[test]
fn a_drawing_that_is_too_bright_does_not_count() {
    let mut renderer = renderer(RaySearch::Software);
    let mut scene = renderer.new_scene().unwrap();
    // The largest numbers that a material can have, multiplied.
    let mut material = glowing(Vec3::ONE, 0.5);
    let large = material.network.add(Step::value(1e12));
    let larger = Step::Binary(Binary::Multiply, large, large);
    let larger = material.network.add(larger);
    material.network.set(Setting::EmissionColor, larger);
    material.settings.emission_luminance = 1e12;
    let wide = DAffine3::from_scale(dvec3(9.0, 9.0, 1.0));
    let drawing = add(&mut scene, &sheet(), material, wide);
    scene.set_role(drawing, DRAWING).unwrap();
    let mut picture = renderer.new_picture(uvec2(32, 32), camera()).unwrap();
    picture.keep_layers(true).unwrap();
    renderer.finish(&mut scene, &mut picture, 64).unwrap();
    let broken = picture.broken_samples() as f32 / (64.0 * 1024.0);
    assert!((broken - 0.5).abs() < 0.02, "{broken}");
    // What is left has gone through the holes, and has seen the black sky.
    let right = vec4(0.0, 0.0, 0.0, 1.0);
    let rest = picture.read_layer(Layer::Scene).unwrap();
    assert!(rest.iter().all(|color| *color == right));
    let drawn = picture.read_layer(Layer::Artwork).unwrap();
    assert!(drawn.iter().all(|color| *color == Vec4::ZERO));
}
