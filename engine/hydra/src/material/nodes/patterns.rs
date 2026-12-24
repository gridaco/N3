//! Ramps, splits and noise.

use glam::Vec4;
use n3_render::{Binary, Unary};

use crate::material::steps::Act;
use crate::material::walk::Call;
use crate::material::wiring::{Numbers, Wiring};

/// The renderer refuses more, and nobody could see them.
const MOST_OCTAVES: f32 = 16.0;

/// In a flat cut through noise in space there is less of it than in noise that was made
/// for the plane. This makes up for it: the slopes of MaterialX' two kinds of noise are
/// `0.6616 * sqrt(5 / 2)` and `0.982 * sqrt(2 / 3)` on average.
const FLAT_NOISE: f32 = 1.305;

/// So far apart lie the places for several numbers from the same noise. It is no multiple
/// of anything that a scene would have.
const NEXT_NOISE: Vec4 = Vec4::new(37.19, 71.43, 19.87, 0.0);

pub fn result(call: &mut Call, node: &str, count: usize) -> Option<Result<Numbers, String>> {
    Some(Ok(match node {
        "ramplr" | "ramptb" => {
            // From top to bottom, but places on pictures start at the bottom.
            let is_across = node == "ramplr";
            let names = if is_across {
                ["valuel", "valuer"]
            } else {
                ["valueb", "valuet"]
            };
            let place = call.numbers("texcoord");
            let [from, to] = names.map(|name| call.numbers(name));
            let w = call.wiring();
            let share = w.pick(place, &[usize::from(!is_across)]);
            let share = super::clamp(w, share, Numbers::one(0.0), Numbers::one(1.0));
            w.mix(from, to, share)
        }
        "splitlr" | "splittb" => {
            let is_across = node == "splitlr";
            let names = if is_across {
                ["valuel", "valuer"]
            } else {
                ["valueb", "valuet"]
            };
            let [place, center] = ["texcoord", "center"].map(|name| call.numbers(name));
            let [before, behind] = names.map(|name| call.numbers(name));
            let w = call.wiring();
            let place = w.pick(place, &[usize::from(!is_across)]);
            w.choose(center, place, before, behind)
        }
        "noise2d" | "noise3d" | "fractal2d" | "fractal3d" => return Some(noise(call, node, count)),
        "cellnoise2d" | "cellnoise3d" => {
            let is_flat = node == "cellnoise2d";
            let place = call.numbers(if is_flat { "texcoord" } else { "position" });
            call.walk.misses(call.complaint(NOT_THE_SAME));
            cells(call.wiring(), place)
        }
        _ => return None,
    }))
}

const NOT_THE_SAME: &str = "makes a pattern of the right kind here, but not the same one.";

fn noise(call: &mut Call, node: &str, count: usize) -> Result<Numbers, String> {
    let is_flat = node.ends_with("2d");
    let place = call.numbers(if is_flat { "texcoord" } else { "position" });
    let amplitude = call.numbers("amplitude");
    let mut octaves = Numbers::one(1.0);
    let mut others = [Numbers::one(2.0), Numbers::one(0.5)];
    if node.starts_with("fractal") {
        octaves = call.numbers("octaves");
        others = ["lacunarity", "diminish"].map(|name| call.numbers(name));
    }
    let Some(octaves) = octaves.as_number() else {
        return Err(call.complaint("changes how many octaves it has."));
    };
    let pivot = if node.starts_with("noise") {
        call.numbers("pivot")
    } else {
        Numbers::one(0.0)
    };
    if is_flat || count > 1 {
        call.walk.misses(call.complaint(NOT_THE_SAME));
    }
    let act = Act::Noise {
        octaves: octaves.clamp(0.0, MOST_OCTAVES) as u32,
    };
    let w = call.wiring();
    let place = if is_flat { w.flat(place) } else { place };
    let single: Vec<Numbers> = (0..count)
        .map(|i| {
            let place = w.scale(place, Vec4::ONE, i as f32 * NEXT_NOISE);
            w.read(act.clone(), &[place, others[0], others[1]], 1)
        })
        .collect();
    let mut value = if count > 1 {
        w.combine(&single)
    } else {
        single[0]
    };
    if is_flat {
        value = w.multiply(value, Numbers::one(FLAT_NOISE));
    }
    let value = w.multiply(value, amplitude);
    Ok(w.add(value, pivot))
}

/// A number by chance for each cell of a grid, from 0 to 1.
fn cells(w: &mut Wiring, place: Numbers) -> Numbers {
    let cell = w.unary(Unary::Floor, place);
    let ways = [12.9898, 78.233, 37.719];
    let along = w.dot(cell, Numbers::new(&ways[..place.count()]));
    let turned = w.unary(Unary::Sine, along);
    let large = w.binary(Binary::Multiply, turned, Numbers::one(43758.547));
    w.unary(Unary::Fraction, large)
}
