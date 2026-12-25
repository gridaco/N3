//! Runs networks on the processor, to compare them with known numbers.

use glam::{Affine3A, DAffine3, UVec2, Vec3, Vec4};
use n3_render::{OpenPbr, Setting, Space, Unary};

pub use super::library::library;
use super::network::{Given, Link, Network, Node};
use super::pictures::{Colors, Picture, Pictures, Tiles};
use super::steps::{Act, Step};
use super::surface::Look;
pub use super::value::Kind;
use super::value::{File, Value};
use super::walk::{Axes, Walk};
use super::wiring::Numbers;

/// What the steps find at one place of a surface.
#[derive(Debug, Clone, Default)]
pub struct World {
    pub named: Vec<(String, Vec4)>,
    pub position: Vec3,
    pub normal: Vec3,
    /// With the side of the bitangent.
    pub tangent: Vec4,
    /// Where the shape is, with the position, the normal and the tangent that it has here.
    pub to_world: Affine3A,
    /// What pictures show, at any place.
    pub pixel: Vec4,
}

impl World {
    /// Where something that faces this way in the shape's space does in the world.
    fn facing(&self, normal: Vec3) -> Vec4 {
        let turn = self.to_world.matrix3.inverse().transpose();
        (turn * normal).normalize().extend(1.0)
    }
}

/// What each of the steps makes.
pub fn make(steps: &[Step], world: &World) -> Vec<Vec4> {
    let mut made: Vec<Vec4> = Vec::new();
    for step in steps {
        let inputs: Vec<Vec4> = step
            .inputs
            .iter()
            .map(|wire| made[wire.0 as usize])
            .collect();
        let result = match (&step.act, &inputs[..]) {
            (
                Act::Named {
                    name, otherwise, ..
                },
                _,
            ) => {
                let mut known = world.named.iter();
                let found = known.find(|(known, _)| **known == **name);
                found.map_or(*otherwise, |(_, value)| *value)
            }
            (Act::Position(Space::Shape), _) => world.position.extend(1.0),
            (Act::Position(Space::World), _) => {
                let place = world.to_world.transform_point3(world.position);
                place.extend(1.0)
            }
            (Act::Normal(Space::Shape), _) => world.normal.extend(1.0),
            (Act::Normal(Space::World), _) => world.facing(world.normal),
            (Act::Tangent(_), _) => world.tangent,
            (Act::Picture { .. }, _) => world.pixel,
            (Act::Bend, &[way, tangent]) => {
                let along = tangent.truncate();
                let across = tangent.w * world.normal.cross(along);
                let bent = way.x * along + way.y * across + way.z * world.normal;
                world.facing(bent)
            }
            (Act::ToWorld, &[way]) => {
                let way = world.to_world.transform_vector3(way.truncate());
                way.extend(1.0)
            }
            // Far from the real one, but it depends on the same things.
            (Act::Noise { octaves }, &[place, lacunarity, diminish]) => {
                let sum = place.x + 2.0 * place.y + 3.0 * place.z;
                Vec4::splat(sum + 0.1 * *octaves as f32 + 0.01 * lacunarity.x + 0.001 * diminish.x)
            }
            (act, inputs) => act
                .result(inputs)
                .unwrap_or_else(|| panic!("{act:?} got {inputs:?}")),
        };
        made.push(result);
    }
    made
}

/// Pictures by the name of their file: `gray`, `gray alpha`, `color`, `color alpha`, `tiles`.
/// Everything else is missing.
#[derive(Debug, Default)]
pub struct Album {
    pub asked: Vec<Colors>,
}

impl Pictures for Album {
    fn find(&mut self, file: &File, colors: Colors, room: usize) -> Result<Picture, String> {
        let names = ["gray", "gray alpha", "color", "color alpha", "tiles"];
        let place = names.iter().position(|name| **name == *file.path);
        let place = place.ok_or_else(|| format!("Its picture {} is missing.", file.path))?;
        self.asked.push(colors);
        let channels = (place + 1).min(4);
        let more = if channels < room { 2 } else { 0 };
        Ok(Picture {
            number: place as u32,
            size: UVec2::new(8, 4),
            channels: channels + more,
            tiles: (place == 4).then_some(Tiles {
                first: UVec2::new(1, 2),
                count: UVec2::new(3, 2),
            }),
        })
    }
}

/// What came out of a node.
#[derive(Debug)]
pub struct Found {
    /// `None` when it is no numbers.
    pub numbers: Option<Vec<f32>>,
    pub is_known: bool,
    pub steps: Vec<Step>,
    pub missing: Vec<String>,
}

/// Follows a network from one of its nodes.
pub fn follow(network: &Network, node: usize, output: &str, world: &World) -> Found {
    follow_in(network, node, output, world, DAffine3::IDENTITY)
}

pub fn follow_in(
    network: &Network,
    node: usize,
    output: &str,
    world: &World,
    to_ours: DAffine3,
) -> Found {
    let mut album = Album::default();
    let mut walk = Walk::new(network, library(), &mut album, Axes::new(to_ours));
    let value = walk.call(node).result(output);
    let Some(Value::Numbers(numbers)) = value else {
        return Found {
            numbers: None,
            is_known: false,
            steps: Vec::new(),
            missing: walk.missing,
        };
    };
    let wire = walk.wiring.wire(numbers);
    let (steps, wires) = walk.wiring.finish(&[wire]);
    let result = make(&steps, world)[wires[0].0 as usize];
    Found {
        numbers: Some(result.to_array()[..numbers.count()].to_vec()),
        is_known: numbers.as_known().is_some(),
        steps,
        missing: walk.missing,
    }
}

/// A surface that glows with numbers that come out of the first node, so that pictures can
/// show them. They are pressed in between 0 and 1.
pub fn glow(network: &Network, output: &str, places: &[usize]) -> Look {
    let mut album = Album::default();
    let axes = Axes::new(DAffine3::IDENTITY);
    let mut walk = Walk::new(network, library(), &mut album, axes);
    let Some(Value::Numbers(numbers)) = walk.call(0).result(output) else {
        panic!("{network:?} makes no numbers");
    };
    let w = &mut walk.wiring;
    let (half, one) = (Numbers::one(0.5), Numbers::one(1.0));
    let numbers = w.pick(numbers, places);
    let size = w.unary(Unary::Absolute, numbers);
    let more = w.add(size, one);
    let share = w.divide(numbers, more);
    let share = w.multiply(share, half);
    let share = w.add(share, half);
    let share = if places.len() == 2 {
        w.flat(share)
    } else {
        share
    };
    let wire = w.wire(share);
    let (steps, wires) = walk.wiring.finish(&[wire]);
    Look {
        settings: OpenPbr {
            base_weight: 0.0,
            specular_weight: 0.0,
            emission_luminance: 1.0,
            ..Default::default()
        },
        steps,
        made: vec![(Setting::EmissionColor, wires[0])],
        ..Default::default()
    }
}

pub fn node(identifier: &str, inputs: &[(&str, Given)]) -> Node {
    Node {
        identifier: identifier.into(),
        inputs: inputs
            .iter()
            .map(|(name, given)| ((*name).into(), given.clone()))
            .collect(),
    }
}

pub fn numbers(numbers: &[f32]) -> Given {
    Given::Numbers(numbers.to_vec())
}

pub fn text(text: &str) -> Given {
    Given::Text(text.into())
}

pub fn file(path: &str, color_space: &str) -> Given {
    Given::File(File {
        path: path.into(),
        is_found: true,
        color_space: color_space.into(),
    })
}

pub fn link(node: usize, output: &str) -> Given {
    Given::Link(Link {
        node,
        output: output.into(),
    })
}
