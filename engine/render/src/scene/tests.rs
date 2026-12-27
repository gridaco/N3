//! Changes to a scene, seen in its pictures.

use glam::{UVec2, Vec4, dvec3, uvec2, vec3};

use super::*;
use crate::gpu::testing::{searches, test_gpu};
use crate::{Camera, FirstHit, Guides, Projection, Renderer, Seen};

const SIZE: UVec2 = uvec2(48, 32);

const POINTS: [Vec3; 4] = [
    vec3(-0.5, 0.0, 0.5),
    vec3(0.5, 0.0, 0.5),
    vec3(0.0, 0.0, -0.5),
    vec3(0.0, 1.0, 0.0),
];
const TENT: [[u32; 3]; 4] = [[0, 1, 3], [1, 2, 3], [2, 0, 3], [0, 2, 1]];
const FLOOR: [Vec3; 4] = [
    vec3(-2.0, 0.0, -2.0),
    vec3(2.0, 0.0, -2.0),
    vec3(2.0, 0.0, 2.0),
    vec3(-2.0, 0.0, 2.0),
];

fn tent<'a>(named: &'a [(&'a str, NamedValues<'a>)]) -> Shape<'a> {
    Shape {
        points: &POINTS,
        triangles: &TENT,
        normals: None,
        named,
    }
}

fn floor() -> Shape<'static> {
    Shape {
        points: &FLOOR,
        triangles: &[[0, 2, 1], [0, 3, 2]],
        normals: Some(Values::Everywhere(Vec3::Y)),
        named: &[],
    }
}

fn lamp(at: DVec3, radiance: Vec3) -> Light {
    Light {
        form: LightForm::Rectangle {
            center: at,
            right: Vec3::Z,
            up: Vec3::X,
        },
        radiance,
        beam: None,
        seen_by_camera: true,
    }
}

/// The picture from in front, a little above the floor.
fn draw(renderer: &mut Renderer, scene: &mut Scene) -> (Vec<Vec3>, Vec<FirstHit>) {
    let camera = Camera::centered(
        DAffine3::from_translation(dvec3(0.0, 0.8, 4.0)),
        Projection::Perspective,
        0.6,
        1.5,
    );
    let mut picture = renderer.new_picture(SIZE, camera).unwrap();
    renderer.finish(scene, &mut picture, 4).unwrap();
    assert_eq!(picture.broken_samples(), 0);
    (
        picture.read_color().unwrap(),
        picture.read_first_hits().unwrap(),
    )
}

/// Whatever happened to a scene on the way, it looks like one that was made like this
/// from the start.
#[test]
fn only_the_result_of_changes_counts() {
    let gpu = test_gpu();
    for search in searches() {
        let mut renderer = Renderer::new(&gpu.device, &gpu.queue, search).unwrap();
        let place = |x: f64| DAffine3::from_translation(dvec3(x, 0.0, 0.0));
        let striped = [Vec3::X, Vec3::Y, Vec3::Z, Vec3::ONE];

        // Every kind of change, with a picture after each so that the card has the old state.
        let mut scene = renderer.new_scene().unwrap();
        let gray = scene
            .add_material(Material::matte(Vec3::splat(0.5)))
            .unwrap();
        let wrong = scene.add_material(Material::matte(Vec3::X)).unwrap();
        let ground = scene.add_shape(&tent(&[])).unwrap();
        let object = |shape, material, to_world| Object {
            shape,
            material,
            to_world,
        };
        scene
            .add_object(object(ground, gray, DAffine3::IDENTITY))
            .unwrap();
        let unwanted = scene.add_shape(&floor()).unwrap();
        let guest = scene.add_object(object(unwanted, wrong, place(1.0)));
        let first = scene.add_light(lamp(dvec3(1.0, 1.0, 0.0), Vec3::ONE));
        let second = scene.add_light(lamp(dvec3(0.0, 3.0, 0.0), Vec3::X));
        draw(&mut renderer, &mut scene);
        scene.remove_object(guest.unwrap()).unwrap();
        scene.remove_shape(unwanted).unwrap();
        scene.remove_light(first.unwrap()).unwrap();
        draw(&mut renderer, &mut scene);
        let colors = [("color", NamedValues::Three(Values::Triangles(&striped)))];
        let tent_shape = scene.add_shape(&tent(&colors)).unwrap();
        let moving = scene.add_object(object(tent_shape, wrong, place(-1.0)));
        let moving = moving.unwrap();
        draw(&mut renderer, &mut scene);
        scene.set_shape(ground, &floor()).unwrap();
        draw(&mut renderer, &mut scene);
        let own_color = Material::of_shape("color");
        scene.set_material(wrong, own_color.clone()).unwrap();
        draw(&mut renderer, &mut scene);
        let moved = Object {
            to_world: place(0.5),
            ..*scene.object(moving).unwrap()
        };
        scene.set_object(moving, moved).unwrap();
        draw(&mut renderer, &mut scene);
        let light = lamp(dvec3(0.0, 2.5, 0.5), Vec3::splat(20.0));
        scene.set_light(second.unwrap(), light).unwrap();
        let (seen, hits) = draw(&mut renderer, &mut scene);

        let mut direct = renderer.new_scene().unwrap();
        let gray = direct
            .add_material(Material::matte(Vec3::splat(0.5)))
            .unwrap();
        let own_color = direct.add_material(own_color).unwrap();
        let ground = direct.add_shape(&floor()).unwrap();
        let tent_shape = direct.add_shape(&tent(&colors));
        direct
            .add_object(object(ground, gray, DAffine3::IDENTITY))
            .unwrap();
        let tent_shape = tent_shape.unwrap();
        let there = direct
            .add_object(object(tent_shape, own_color, place(0.5)))
            .unwrap();
        direct.add_light(light).unwrap();
        let (expected, expected_hits) = draw(&mut renderer, &mut direct);

        assert_eq!(seen, expected, "{search:?}");
        for (hit, expected) in hits.iter().zip(&expected_hits) {
            assert_eq!(hit.depth, expected.depth);
            // Each scene has its own names for the same things.
            assert_eq!(
                hit.seen == Some(Seen::Object(moving)),
                expected.seen == Some(Seen::Object(there))
            );
        }
        assert!(
            hits.iter()
                .any(|hit| hit.seen == Some(Seen::Object(moving)))
        );
    }
}

#[test]
fn a_scene_knows_whether_anything_gives_light() {
    let gpu = test_gpu();
    let renderer = Renderer::new(&gpu.device, &gpu.queue, Default::default()).unwrap();
    let mut scene = renderer.new_scene().unwrap();
    assert!(!scene.has_light());
    let white = scene.add_material(Material::matte(Vec3::ONE)).unwrap();
    let object = Object {
        shape: scene.add_shape(&floor()).unwrap(),
        material: white,
        to_world: DAffine3::IDENTITY,
    };
    scene.add_object(object).unwrap();
    // The camera sees it, but nothing gets any light from there.
    let backdrop = Sky {
        light: Vec3::ZERO,
        backdrop: Some(Vec3::ONE),
    };
    scene.set_sky(backdrop).unwrap();
    assert!(!scene.has_light());

    scene.set_sky(Sky::even(Vec3::X)).unwrap();
    assert!(scene.has_light());
    scene.set_sky(Sky::default()).unwrap();
    let lamp = scene.add_light(lamp(DVec3::Y, Vec3::ONE)).unwrap();
    assert!(scene.has_light());
    scene.remove_light(lamp).unwrap();
    assert!(!scene.has_light());
    let mut glow = Material::matte(Vec3::ONE);
    glow.settings.emission_luminance = 1.0;
    scene.set_material(white, glow).unwrap();
    assert!(scene.has_light());
}

#[test]
fn what_is_in_use_stays() {
    let gpu = test_gpu();
    let renderer = Renderer::new(&gpu.device, &gpu.queue, Default::default()).unwrap();
    let mut scene = renderer.new_scene().unwrap();
    let material = scene.add_material(Material::matte(Vec3::ONE)).unwrap();
    let other = scene.add_material(Material::matte(Vec3::X)).unwrap();
    let shape = scene.add_shape(&tent(&[])).unwrap();
    let mut object = Object {
        shape,
        material,
        to_world: DAffine3::IDENTITY,
    };
    let id = scene.add_object(object).unwrap();
    assert_eq!(scene.remove_shape(shape), Err(SceneError::InUse("shape")));
    assert_eq!(
        scene.remove_material(material),
        Err(SceneError::InUse("material"))
    );

    object.material = other;
    scene.set_object(id, object).unwrap();
    assert_eq!(scene.remove_material(material), Ok(()));
    let unknown = Err(SceneError::Unknown("material"));
    assert_eq!(scene.remove_material(material), unknown);
    object.material = material;
    assert_eq!(scene.set_object(id, object), unknown);
    assert_eq!(scene.object(id).unwrap().material, other);

    scene.remove_object(id).unwrap();
    let unknown = Err(SceneError::Unknown("object"));
    assert_eq!(scene.set_object(id, object), unknown);
    assert_eq!(scene.remove_object(id), unknown);
    assert_eq!(scene.remove_shape(shape), Ok(()));
}

/// Paths look at all of them, so there has to be an end.
#[test]
fn a_scene_has_room_for_many_lights() {
    let gpu = test_gpu();
    let renderer = Renderer::new(&gpu.device, &gpu.queue, Default::default()).unwrap();
    let mut scene = renderer.new_scene().unwrap();
    let lamp = lamp(DVec3::Y, Vec3::ONE);
    let first = scene.add_light(lamp).unwrap();
    for _ in 1..16_384 {
        scene.add_light(lamp).unwrap();
    }
    let too_many = Err(SceneError::TooMany("16,384 lights"));
    assert_eq!(scene.add_light(lamp), too_many);
    scene.remove_light(first).unwrap();
    assert!(scene.add_light(lamp).is_ok());
}

/// Pictures go on when nothing they show has changed.
#[test]
fn only_what_can_be_seen_is_a_change() {
    let gpu = test_gpu();
    let renderer = Renderer::new(&gpu.device, &gpu.queue, Default::default()).unwrap();
    let mut scene = renderer.new_scene().unwrap();
    let before = scene.version();
    let shape = scene.add_shape(&tent(&[])).unwrap();
    let material = scene.add_material(Material::matte(Vec3::ONE)).unwrap();
    scene.set_shape(shape, &floor()).unwrap();
    scene
        .set_material(material, Material::matte(Vec3::X))
        .unwrap();
    scene.set_sky(Sky::default()).unwrap();
    assert_eq!(scene.version(), before);

    let object = Object {
        shape,
        material,
        to_world: DAffine3::IDENTITY,
    };
    let id = scene.add_object(object).unwrap();
    let light = lamp(DVec3::Y, Vec3::ONE);
    let light_id = scene.add_light(light).unwrap();
    let before = scene.version();
    scene.set_object(id, object).unwrap();
    scene
        .set_material(material, Material::matte(Vec3::X))
        .unwrap();
    scene.set_light(light_id, light).unwrap();
    assert_eq!(scene.version(), before);

    let changes: [fn(&mut Scene, ObjectId, LightId); 5] = [
        |scene, id, _| {
            let shape = scene.object(id).unwrap().shape;
            scene.set_shape(shape, &tent(&[])).unwrap();
        },
        |scene, id, _| {
            let material = scene.object(id).unwrap().material;
            scene
                .set_material(material, Material::matte(Vec3::Y))
                .unwrap();
        },
        |scene, _, light| scene.remove_light(light).unwrap(),
        |scene, id, _| scene.remove_object(id).unwrap(),
        |scene, _, _| scene.set_sky(Sky::even(Vec3::ONE)).unwrap(),
    ];
    for change in changes {
        let before = scene.version();
        change(&mut scene, id, light_id);
        assert_ne!(scene.version(), before);
    }
}

#[test]
fn the_last_texture_that_fits_shows() {
    let gpu = test_gpu();
    let mut renderer = Renderer::new(&gpu.device, &gpu.queue, Default::default()).unwrap();
    let mut scene = renderer.new_scene().unwrap();
    scene.set_sky(Sky::even(Vec3::ONE)).unwrap();
    let texture = |bytes| Texture {
        size: UVec2::ONE,
        format: wgpu::TextureFormat::Rgba8Unorm,
        bytes,
    };
    let (red, green) = (texture(&[255, 0, 0, 255]), texture(&[0, 255, 0, 255]));
    let first = scene.add_texture(&red).unwrap();
    // The same one many times. That takes as many places, but much less time.
    let view = scene.textures.get(first.0).unwrap().thing.clone();
    for _ in 2..MOST_TEXTURES {
        scene.textures.add(Shared::new(view.clone()));
    }
    let last = scene.add_texture(&green).unwrap();
    let refused = scene.add_texture(&green);
    assert!(
        matches!(refused, Err(Error::Scene(SceneError::TooMany(_)))),
        "{refused:?}"
    );

    let mut material = Material::matte(Vec3::ONE);
    let place = material.network.add(Step::value(0.5));
    let color = material.network.add(Step::Texture {
        texture: last,
        place,
        beyond: [Beyond::Clamp; 2],
        otherwise: Vec4::ZERO,
    });
    material.network.set(Setting::BaseColor, color);
    let object = Object {
        shape: scene.add_shape(&tent(&[])).unwrap(),
        material: scene.add_material(material).unwrap(),
        to_world: DAffine3::IDENTITY,
    };
    scene.add_object(object).unwrap();
    let (colors, _) = draw(&mut renderer, &mut scene);
    assert!(colors.contains(&Vec3::Y), "{colors:?}");
}

/// Pictures on the move still ask for the points before. But not for those of an hour ago.
#[test]
fn what_bends_all_the_time_takes_no_more_room() {
    let gpu = test_gpu();
    let mut renderer = Renderer::new(&gpu.device, &gpu.queue, Default::default()).unwrap();
    // The new points come before the old ones go. And there are those of the picture before.
    for (guides, most) in [(Guides::None, 2), (Guides::Moving, 3)] {
        let mut scene = renderer.new_scene().unwrap();
        let bent = |step: u32| (0..1024).map(move |i| vec3(0.0, (i % 9) as f32, step as f32));
        let mut id = None;
        let camera = Camera::centered(DAffine3::IDENTITY, Projection::Perspective, 1.0, 1.0);
        let mut picture = renderer.new_picture(UVec2::ONE, camera).unwrap();
        picture.set_guides(guides).unwrap();
        let mut room = 0;
        for step in 0..20 {
            let shape = Shape {
                points: &bent(step).collect::<Vec<_>>(),
                triangles: &[[0, 1, 2]],
                normals: None,
                named: &[],
            };
            if let Some(id) = id {
                scene.set_shape(id, &shape).unwrap();
            } else {
                let shape = scene.add_shape(&shape).unwrap();
                let material = scene.add_material(Material::default()).unwrap();
                let to_world = DAffine3::IDENTITY;
                let object = Object {
                    shape,
                    material,
                    to_world,
                };
                scene.add_object(object).unwrap();
                id = Some(shape);
            }
            renderer.finish(&mut scene, &mut picture, 1).unwrap();
            room = room.max(scene.geometry.points.buffer().size() / (1024 * 16));
        }
        // It grows to twice its size, or to four times.
        assert_eq!(room, u64::next_power_of_two(most), "{guides:?}");
    }
}
