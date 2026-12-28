//! What the graphics card makes of materials, next to what the processor does.

use glam::{DAffine3, DVec3, UVec2, Vec3, Vec4, dvec3, uvec2, vec2, vec3};
use n3_render::{Camera, Object, Projection};

use crate::material::testing::{Kind, World, glow, library, link, make, node, text};
use crate::material::{Act, Look, Network};
use crate::scene::{NamedValues, Shape, Values};
use crate::target::{Material, Target};
use crate::testing::{Random, patiently, renderer};

/// Each node gets so many different inputs.
const TRIES: usize = 48;
/// So many nodes are in one picture.
const NODES: usize = 40;
/// How many pixels there are for one try of one node, in each direction. The color of a
/// pixel comes from a bit more than the pixel itself.
const PIXELS: u32 = 6;
/// So many values of each kind the shape has.
const VALUES: usize = 12;

/// Every node with nothing but numbers from the shape, and once with each of its outputs.
fn networks() -> Vec<(String, Network, String, usize)> {
    let mut all = Vec::new();
    for definition in library().definitions() {
        // These throw away all but the last digits of a sine, and no two machines agree there.
        if ["cellnoise", "random"]
            .iter()
            .any(|chance| definition.node.starts_with(chance))
        {
            continue;
        }
        let mut nodes = vec![Default::default()];
        let mut inputs = Vec::new();
        for (place, input) in definition.inputs.iter().enumerate() {
            // These cannot change along a surface.
            if matches!(&input.name[..], "index" | "octaves") {
                continue;
            }
            let (reader, of) = match input.kind {
                Kind::Boolean => ("boolean", "yes"),
                Kind::Integer => ("integer", "whole"),
                Kind::Float => ("float", "any"),
                Kind::Vector2 => ("vector2", "any"),
                Kind::Vector3 | Kind::Color3 => ("vector3", "any"),
                Kind::Vector4 | Kind::Color4 => ("vector4", "any"),
                _ => continue,
            };
            let name = format!("{of}{}", place % VALUES);
            inputs.push((&input.name[..], link(nodes.len(), "out")));
            let reader = format!("ND_geompropvalue_{reader}");
            nodes.push(node(&reader, &[("geomprop", text(&name))]));
        }
        nodes[0] = node(&definition.name, &inputs);
        let network = Network {
            nodes,
            ..Default::default()
        };
        for output in &definition.outputs {
            if let Some(count) = output.kind.count() {
                let name = format!("{} {}", definition.name, output.name);
                all.push((name, network.clone(), output.name.clone(), count));
            }
        }
    }
    all.sort_by(|a, b| a.0.cmp(&b.0));
    all
}

/// What the shape has, for each of the tries.
fn values(random: &mut Random) -> Vec<(String, Vec<Vec4>)> {
    let special = [0.0, 1.0, -1.0, 0.5, 2.0, -0.5, 0.25, -3.0, 50.0];
    let any = |random: &mut Random| match random.below(4) {
        0 => *random.one_of(&special),
        _ => random.below(4001) as f32 / 1000.0 - 2.0,
    };
    let whole = |random: &mut Random| random.below(9) as f32 - 2.0;
    let yes = |random: &mut Random| random.below(2) as f32;
    let mut all = Vec::new();
    let mut add = |kind: &str, one: &dyn Fn(&mut Random) -> f32| {
        for place in 0..VALUES {
            let mut four = |_| Vec4::from_array([(); 4].map(|()| one(random)));
            let values = (0..TRIES).map(&mut four).collect();
            all.push((format!("{kind}{place}"), values));
        }
    };
    add("any", &any);
    add("whole", &whole);
    add("yes", &yes);
    all
}

/// One square for each try, side by side.
fn row(values: &[(String, Vec<Vec4>)]) -> Shape {
    let points = (0..=TRIES).flat_map(|x| [vec3(x as f32, 0.0, 0.0), vec3(x as f32, 1.0, 0.0)]);
    let triangles = (0..TRIES as u32).flat_map(|try_| {
        let first = 2 * try_;
        [[first, first + 2, first + 3], [first, first + 3, first + 1]]
    });
    let twice = |values: &[Vec4]| values.iter().flat_map(|&value| [value; 2]).collect();
    Shape {
        curves: None,
        points: points.collect(),
        triangles: triangles.collect(),
        normals: None,
        named: values
            .iter()
            .map(|(name, values)| {
                let values = NamedValues::Four(Values::Triangles(twice(values)));
                (name[..].into(), values)
            })
            .collect(),
    }
}

/// Whether the processor of a test can work it out as well.
fn is_plain(look: &Look) -> bool {
    look.steps.iter().all(|step| {
        !matches!(
            step.act,
            Act::Noise { .. }
                | Act::Picture { .. }
                | Act::Position(_)
                | Act::Normal(_)
                | Act::Tangent(_)
                | Act::Bend
                | Act::ToWorld
        )
    })
}

/// What is worked out beforehand has to be what the card would have made of it.
#[test]
fn every_node_does_the_same_on_the_card() {
    let mut random = Random(5);
    let values = values(&mut random);
    let worlds: Vec<World> = (0..TRIES)
        .map(|try_| World {
            named: values
                .iter()
                .map(|(name, values)| (name.clone(), values[try_]))
                .collect(),
            ..Default::default()
        })
        .collect();
    let mut looks: Vec<(String, Look)> = Vec::new();
    for (name, network, output, count) in networks() {
        let places: &[&[usize]] = match count {
            1 => &[&[0]],
            2 => &[&[0, 1]],
            3 => &[&[0, 1, 2]],
            _ => &[&[0, 1, 2], &[3]],
        };
        for places in places {
            let look = glow(&network, &output, places);
            if is_plain(&look) {
                looks.push((format!("{name} {places:?}"), look));
            }
        }
    }
    assert!(looks.len() > 500, "{}", looks.len());

    let mut renderer = renderer();
    let mut scene = renderer.new_scene().unwrap();
    let shape = Target::add_shape(&mut scene, row(&values)).unwrap();
    let size = uvec2(TRIES as u32, NODES as u32) * PIXELS;
    let camera = Camera {
        to_world: DAffine3::from_translation(DVec3::Z),
        projection: Projection::Parallel,
        window_low: vec2(0.0, 0.0),
        window_high: vec2(TRIES as f32, NODES as f32),
        near: 0.0,
        far: 10.0,
        lens: None,
    };
    let mut wrong = Vec::new();
    for looks in looks.chunks(NODES) {
        let mut made = Vec::new();
        for (place, (name, look)) in looks.iter().enumerate() {
            let material = Material::Look {
                look,
                pictures: &[],
            };
            let material = Target::add_material(&mut scene, material);
            let material = material.unwrap_or_else(|error| panic!("{name}: {error}"));
            let object = scene.add_object(Object {
                shape,
                material,
                to_world: DAffine3::from_translation(dvec3(0.0, place as f64, 0.0)),
            });
            made.push((object.unwrap(), material));
        }
        let mut picture = renderer.new_picture(size, camera).unwrap();
        // Together, because a picture whose work is lost starts over.
        let colors = patiently(|| {
            renderer.finish(&mut scene, &mut picture, 1)?;
            picture.read_color()
        });
        for (place, (name, look)) in looks.iter().enumerate() {
            for (try_, world) in worlds.iter().enumerate() {
                let middle = |cell: usize| cell as u32 * PIXELS + PIXELS / 2;
                let pixel = UVec2::new(middle(try_), middle(NODES - 1 - place));
                let found = colors[(pixel.y * size.x + pixel.x) as usize];
                let expected = make(&look.steps, world)[look.made[0].1.0 as usize].truncate();
                if !(found - expected).abs().cmplt(Vec3::splat(1e-4)).all() {
                    wrong.push(format!("{name}, try {try_}: {found}, not {expected}"));
                }
            }
        }
        for (object, material) in made {
            scene.remove_object(object).unwrap();
            scene.remove_material(material).unwrap();
        }
    }
    assert!(wrong.is_empty(), "{}:\n{}", wrong.len(), wrong.join("\n"));
}
