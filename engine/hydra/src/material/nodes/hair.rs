//! Artist controls from the MaterialX PBR specification. The fits for
//! scattering color and the two pigments follow its pbrlib reference.

use super::{Binary, Call, Numbers, Unary, Wiring, clamp};
use Numbers as N;

pub(super) fn roughness(call: &mut Call, output: &str) -> Numbers {
    let along = call.numbers("longitudinal");
    let across = call.numbers("azimuthal");
    let scale = match output {
        "roughness_TT" => call.numbers("scale_TT"),
        "roughness_TRT" => call.numbers("scale_TRT"),
        _ => N::one(1.),
    };
    let w = call.wiring();
    let along = spread(w, along, 0.726, 0.812, 3.7, 20.);
    let tilted = w.multiply(along, scale);
    let variance = w.multiply(tilted, tilted);
    let azimuth = spread(w, across, 0.265, 1.194, 5.372, 22.);
    w.append(variance, azimuth)
}

fn spread(
    w: &mut Wiring,
    input: Numbers,
    linear: f32,
    square: f32,
    factor: f32,
    exponent: f32,
) -> Numbers {
    let x = clamp(w, input, N::one(0.001), N::one(1.));
    let q = w.multiply(x, N::one(square));
    let q = w.add(q, N::one(linear));
    let q = w.multiply(x, q);
    let power = w.binary(Binary::Power, x, N::one(exponent));
    let high = w.multiply(power, N::one(factor));
    w.add(q, high)
}

pub(super) fn from_color(call: &mut Call) -> Numbers {
    let color = call.numbers("color");
    let across = call.numbers("azimuthal_roughness");
    let w = call.wiring();
    let x = clamp(w, across, N::one(0.), N::one(1.));
    let mut factor = N::one(0.245);
    for c in [5.574, -10.73, 2.532, -0.215, 5.969] {
        let term = w.multiply(factor, x);
        factor = w.add(term, N::one(c));
    }
    let color = clamp(w, color, N::one(0.001), N::one(1.));
    let log = w.unary(Unary::Logarithm, color);
    let root = w.divide(log, factor);
    w.multiply(root, root)
}

pub(super) fn from_melanin(call: &mut Call) -> Numbers {
    let amount = call.numbers("melanin_concentration");
    let redness = call.numbers("melanin_redness");
    let brown = call.numbers("eumelanin_color");
    let red = call.numbers("pheomelanin_color");
    let w = call.wiring();
    let mut log = |x| {
        let x = w.binary(Binary::Maximum, x, N::one(0.0001));
        w.unary(Unary::Logarithm, x)
    };
    let (brown, red) = (log(brown), log(red));
    let tint = w.mix(brown, red, redness);
    let left = w.rest(amount);
    let left = w.binary(Binary::Maximum, left, N::one(0.0001));
    let strength = w.unary(Unary::Logarithm, left);
    let total = w.multiply(tint, strength);
    w.binary(Binary::Maximum, total, N::one(0.))
}
