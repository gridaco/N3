//! What a surface is like at the place that is looked at: where it is, which way it faces,
//! and what its shape says under a name.

use glam::Vec4;
use n3_render::Space;

use crate::material::library::Surrounding;
use crate::material::steps::Act;
use crate::material::value::Kind;
use crate::material::walk::{Call, Walk};
use crate::material::wiring::Numbers;

/// What USD calls the places on pictures where nobody gives them another name.
pub const PLACES: &str = "st";

pub fn result(call: &mut Call, node: &str, count: usize) -> Option<Result<Numbers, String>> {
    Some(Ok(match node {
        "position" | "normal" | "tangent" | "bitangent" => {
            let space = call.text("space");
            let index = call.numbers("index").as_number().unwrap_or(0.0) as usize;
            about_surface(call.walk, node, &space, index)?
        }
        "viewdirection" => {
            let space = call.text("space");
            straight_ahead(call, &space)
        }
        "texcoord" => {
            let index = call.numbers("index").as_number().unwrap_or(0.0) as usize;
            named(
                call.walk,
                &places(index),
                Numbers::new(&[0.0; 4][..count]),
                count,
            )
        }
        "geomcolor" => {
            // Shapes have only one of them in USD, whatever the index.
            let black = Numbers::new(&[0.0, 0.0, 0.0, 1.0][..count]);
            named(call.walk, "displayColor", black, count)
        }
        "geompropvalue" => {
            let (name, otherwise) = (call.text("geomprop"), call.numbers("default"));
            named(call.walk, &name, otherwise, count)
        }
        "UsdPrimvarReader" => return primvar(call),
        "normalmap" => normal_map(call),
        "transformpoint" | "transformvector" | "transformnormal" => {
            let [from, to] = ["fromspace", "tospace"].map(|name| call.text(name));
            let value = call.numbers("in");
            // The space of a model and of an object differ where something bends the shape.
            // Hydra has bent it already.
            match (&*from, &*to) {
                ("model" | "object", "world") => match node {
                    "transformpoint" => place_to_world(call.walk, value),
                    "transformvector" => direction_to_world(call.walk, value),
                    _ => normal_to_world(call.walk, value),
                },
                ("world", "model" | "object") => {
                    return Some(Err(call.complaint(
                        "goes from the world to the space of the shape, which is not supported.",
                    )));
                }
                _ => value,
            }
        }
        _ => return None,
    }))
}

/// What the library means with a name such as `Nworld`, for a node that wants it.
pub fn surrounding(call: &mut Call, surrounding: &Surrounding) -> Option<Numbers> {
    let Surrounding {
        node, space, index, ..
    } = surrounding;
    match &node[..] {
        "texcoord" => Some(named(
            call.walk,
            &places(*index),
            Numbers::new(&[0.0, 0.0]),
            2,
        )),
        "viewdirection" => Some(straight_ahead(call, space)),
        _ => about_surface(call.walk, node, space, *index),
    }
}

/// The way to look. The renderer works out what a surface is like before it asks from where
/// it is seen, because light comes to it from everywhere.
fn straight_ahead(call: &mut Call, space: &str) -> Numbers {
    call.walk.misses(call.complaint(
        "does not know from where it is seen. It looks everywhere as from straight ahead.",
    ));
    let normal = about_surface(call.walk, "normal", space, 0).expect("every surface has one");
    call.wiring().multiply(normal, Numbers::one(-1.0))
}

/// Further sets of places are counted in their names.
fn places(index: usize) -> String {
    if index == 0 {
        PLACES.into()
    } else {
        format!("{PLACES}{index}")
    }
}

fn named(walk: &mut Walk, name: &str, otherwise: Numbers, count: usize) -> Numbers {
    if name.is_empty() {
        return otherwise;
    }
    let Some(known) = otherwise.as_known() else {
        // Nobody can tell beforehand whether the shape has it.
        walk.misses(format!(
            "What to take where a shape has no `{name}` changes from place to place. It is 0 there."
        ));
        return named(walk, name, Numbers::new(&[0.0; 4][..count]), count);
    };
    let act = Act::Named {
        name: name.into(),
        count,
        otherwise: known,
    };
    walk.wiring.read(act, &[], count)
}

fn about_surface(walk: &mut Walk, node: &str, space: &str, index: usize) -> Option<Numbers> {
    let is_world = space == "world";
    let ours = if is_world { Space::World } else { Space::Shape };
    let w = &mut walk.wiring;
    Some(match node {
        "position" => {
            let place = w.read(Act::Position(ours), &[], 3);
            if is_world {
                w.transform(place, walk.axes.place)
            } else {
                place
            }
        }
        "normal" => {
            let normal = w.read(Act::Normal(ours), &[], 3);
            if is_world {
                w.transform(normal, walk.axes.direction)
            } else {
                normal
            }
        }
        "tangent" | "bitangent" => {
            let tangent = w.read(Act::Tangent(places(index).into()), &[], 4);
            let way = if node == "tangent" {
                w.pick(tangent, &[0, 1, 2])
            } else {
                let normal = w.read(Act::Normal(Space::Shape), &[], 3);
                let (across, side) = (w.cross(normal, tangent), w.pick(tangent, &[3]));
                w.multiply(across, side)
            };
            if is_world {
                let way = direction_to_world(walk, way);
                walk.wiring.normalize(way)
            } else {
                way
            }
        }
        _ => return None,
    })
}

/// Takes a direction from the shape's space to the world of the file.
fn direction_to_world(walk: &mut Walk, way: Numbers) -> Numbers {
    let way = walk.wiring.read(Act::ToWorld, &[way], 3);
    // It has the file's unit there, but no origin.
    let turned = walk.axes.place.map(|row| row.with_w(0.0));
    walk.wiring.transform(way, turned)
}

/// The same for a point. One point is known in both spaces, the one that is looked at, and
/// from there it is a direction.
fn place_to_world(walk: &mut Walk, place: Numbers) -> Numbers {
    let w = &mut walk.wiring;
    let [here, there] =
        [Space::Shape, Space::World].map(|space| w.read(Act::Position(space), &[], 3));
    let way = w.subtract(place, here);
    let way = w.read(Act::ToWorld, &[way], 3);
    let place = w.add(there, way);
    w.transform(place, walk.axes.place)
}

/// The same for what stands upright on something, also when the shape is stretched. A bump
/// that leans all the way over to the tangent faces where the tangent goes, so the normal
/// takes the tangent's place.
fn normal_to_world(walk: &mut Walk, normal: Numbers) -> Numbers {
    let all_the_way = Numbers::new(&[1.0, 0.0, 0.0]);
    let normal = walk.wiring.read(Act::Bend, &[all_the_way, normal], 3);
    walk.wiring.transform(normal, walk.axes.direction)
}

/// USD's own way to ask a shape for a value.
fn primvar(call: &mut Call) -> Option<Result<Numbers, String>> {
    let name = call.text_or("varname", "");
    // The node's name ends with the type.
    let identifier = call.identifier();
    let kind = match identifier.rsplit('_').next()? {
        "float" | "int" | "integer" | "boolean" => Kind::Float,
        "float2" | "vector2" => Kind::Vector2,
        "float3" | "vector3" | "normal" | "point" | "vector" => Kind::Vector3,
        "float4" | "vector4" => Kind::Vector4,
        _ => {
            return Some(Err(
                call.complaint("reads something that is not made of numbers.")
            ));
        }
    };
    let count = kind.count()?;
    let otherwise = call.numbers_or("fallback", kind, Numbers::new(&[0.0; 4][..count]));
    Some(Ok(named(call.walk, &name, otherwise, count)))
}

/// A normal that a picture gives relative to the surface.
fn normal_map(call: &mut Call) -> Numbers {
    let [map, scale] = ["in", "scale"].map(|name| call.numbers(name));
    if &*call.text_or("space", "") == "object" {
        // Before version 1.39 a picture could also have the normals themselves.
        let way = call
            .wiring()
            .scale(map, Vec4::splat(2.0), Vec4::splat(-1.0));
        return normal_to_world(call.walk, way);
    }
    let axes = ["tangent", "bitangent", "normal"];
    let is_usual = !axes.iter().any(|name| call.is_given(name));
    let w = &mut call.walk.wiring;
    let scale = match scale.count() {
        1 => w.combine(&[scale, scale, Numbers::one(1.0)]),
        _ => w.append(scale, Numbers::one(1.0)),
    };
    let way = if map.is(0.0) {
        // Nothing at all is no map.
        Numbers::new(&[0.0, 0.0, 1.0])
    } else if let Some(scale) = scale.as_known() {
        w.scale(map, 2.0 * scale, -scale)
    } else {
        let way = w.scale(map, Vec4::splat(2.0), Vec4::splat(-1.0));
        w.multiply(way, scale)
    };
    if is_usual {
        let places = w.places_behind(map).unwrap_or(PLACES.into());
        let tangent = w.read(Act::Tangent(places), &[], 4);
        let bent = w.read(Act::Bend, &[way, tangent], 3);
        return w.transform(bent, call.walk.axes.direction);
    }
    let axes = axes.map(|name| call.numbers(name));
    let w = &mut call.walk.wiring;
    let mut sum = Numbers::new(&[0.0; 3]);
    for (i, axis) in axes.into_iter().enumerate() {
        let share = w.pick(way, &[i]);
        let part = w.multiply(axis, share);
        sum = w.add(sum, part);
    }
    w.normalize(sum)
}
