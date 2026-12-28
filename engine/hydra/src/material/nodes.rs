//! The nodes that MaterialX only has code for. All others are made of these.

mod blending;
mod hair;
mod images;
mod matrices;
mod patterns;
mod surroundings;
#[cfg(test)]
mod tests;

use glam::{DVec3, Mat3, Vec4, dmat3, dvec3, vec4};
use n3_render::{Binary, Unary};

use super::value::{Kind, Value};
use super::walk::Call;
use super::wiring::{Numbers, Wiring};

pub use surroundings::{PLACES, surrounding};

/// `None` for nodes that this does not know. They may be made of others.
pub fn result(call: &mut Call, output: &str) -> Option<Result<Value, String>> {
    let found = call
        .definition
        .and_then(|definition| definition.output(Some(output)));
    let kind = found.map(|output| output.kind);
    let numbers = match kind {
        // Layers of a surface share the names of a few nodes, such as `mix`.
        Some(Kind::Other | Kind::Surface) => return None,
        Some(Kind::Matrix33 | Kind::Matrix44) => return matrices::result(call).map(Ok),
        Some(Kind::Text | Kind::File) => return text(call).map(Ok),
        _ => numbers(call, kind, output)?,
    };
    Some(numbers.map(Value::Numbers))
}

/// Nodes that only hand on words.
fn text(call: &mut Call) -> Option<Value> {
    match call.node() {
        "constant" => call.value("value"),
        "dot" => call.value("in"),
        _ => None,
    }
}

fn numbers(call: &mut Call, kind: Option<Kind>, output: &str) -> Option<Result<Numbers, String>> {
    let count = kind.and_then(Kind::count).unwrap_or(1);
    if let Some(unary) = unary(call.node()) {
        let a = call.numbers("in");
        return Some(Ok(call.wiring().unary(unary, a)));
    }
    if let Some(binary) = binary(call.node()) {
        let [a, b] = pair(call);
        return Some(Ok(call.wiring().binary(binary, a, b)));
    }
    Some(Ok(match call.node() {
        "constant" => call.numbers("value"),
        "chiang_hair_roughness" => hair::roughness(call, output),
        "chiang_hair_absorption_from_color" => hair::from_color(call),
        "deon_hair_absorption_from_melanin" => hair::from_melanin(call),
        "dot" | "convert" if is_plain(call) => call.numbers("in"),
        "multiply" => {
            let b = call.numbers("in2");
            // Whatever would come in then does not have to be worked out.
            if b.is(0.0) {
                return Some(Ok(Numbers::new(&[0.0; 4][..count])));
            }
            let a = call.numbers("in1");
            call.wiring().multiply(a, b)
        }
        "atan2" => {
            // Before version 1.39 these were `in1` and `in2`.
            let [y, x] = [("iny", "in1"), ("inx", "in2")].map(|(new, old)| {
                let otherwise = call.numbers(new);
                call.numbers_or(old, kind.unwrap_or(Kind::Float), otherwise)
            });
            call.wiring().binary(Binary::ArcTangent, y, x)
        }
        "invert" => {
            let [a, amount] = ["in", "amount"].map(|name| call.numbers(name));
            call.wiring().subtract(amount, a)
        }
        "clamp" => {
            let [a, low, high] = ["in", "low", "high"].map(|name| call.numbers(name));
            clamp(call.wiring(), a, low, high)
        }
        "remap" => {
            let a = call.numbers("in");
            let [inlow, inhigh] = ["inlow", "inhigh"].map(|name| call.numbers(name));
            let [outlow, outhigh] = ["outlow", "outhigh"].map(|name| call.numbers(name));
            let w = call.wiring();
            let (above, range) = (w.subtract(a, inlow), w.subtract(inhigh, inlow));
            let share = w.divide(above, range);
            let range = w.subtract(outhigh, outlow);
            let above = w.multiply(share, range);
            w.add(outlow, above)
        }
        "smoothstep" => {
            let [a, low, high] = ["in", "low", "high"].map(|name| call.numbers(name));
            smoothstep(call.wiring(), a, low, high)
        }
        "normalize" => {
            let a = call.numbers("in");
            call.wiring().normalize(a)
        }
        "magnitude" => {
            let a = call.numbers("in");
            call.wiring().length(a)
        }
        "dotproduct" => {
            let [a, b] = pair(call);
            call.wiring().dot(a, b)
        }
        "crossproduct" => {
            let [a, b] = pair(call);
            call.wiring().cross(a, b)
        }
        "luminance" => {
            let [a, shares] = ["in", "lumacoeffs"].map(|name| call.numbers(name));
            let w = call.wiring();
            let color = w.pick(a, &[0, 1, 2]);
            let gray = w.dot(color, shares);
            if count == 4 {
                let alpha = w.pick(a, &[3]);
                w.with_fourth(gray, alpha)
            } else {
                w.combine(&[gray; 3])
            }
        }
        "rgbtohsv" | "hsvtorgb" => {
            let a = call.numbers("in");
            let there = call.node() == "rgbtohsv";
            call.wiring()
                .unary(if there { Unary::ToHsv } else { Unary::FromHsv }, a)
        }
        "mix" => {
            let share = call.numbers("mix");
            if share.is(0.0) {
                return Some(Ok(call.numbers("bg")));
            }
            if share.is(1.0) {
                return Some(Ok(call.numbers("fg")));
            }
            let [from, to] = ["bg", "fg"].map(|name| call.numbers(name));
            call.wiring().mix(from, to, share)
        }
        "ifgreater" | "ifgreatereq" | "ifequal" => choice(call),
        "and" => {
            let [a, b] = pair(call);
            call.wiring().binary(Binary::Minimum, a, b)
        }
        "or" => {
            let [a, b] = pair(call);
            call.wiring().binary(Binary::Maximum, a, b)
        }
        "not" => {
            let a = call.numbers("in");
            call.wiring().rest(a)
        }
        "combine2" => {
            // Two of any size: a color and its alpha, or two pairs.
            let [a, b] = pair(call);
            call.wiring().append(a, b)
        }
        "combine3" => {
            let single = ["in1", "in2", "in3"].map(|name| call.numbers(name));
            call.wiring().combine(&single)
        }
        "combine4" => {
            let single = ["in1", "in2", "in3", "in4"].map(|name| call.numbers(name));
            call.wiring().combine(&single)
        }
        "extract" if count > 1 => return Some(matrices::numbers(call, count)),
        "extract" => {
            let a = call.numbers("in");
            let Some(index) = call.numbers("index").as_number() else {
                return Some(Err(
                    call.complaint("takes a number from a place that changes.")
                ));
            };
            let index = (index.max(0.0) as usize).min(a.count() - 1);
            call.wiring().pick(a, &[index])
        }
        "swizzle" => return Some(swizzle(call)),
        "rotate2d" => {
            let [a, amount] = ["in", "amount"].map(|name| call.numbers(name));
            rotate_2d(call.wiring(), a, amount)
        }
        "rotate3d" => {
            let [a, amount, axis] = ["in", "amount", "axis"].map(|name| call.numbers(name));
            rotate_3d(call.wiring(), a, amount, axis)
        }
        "UsdTransform2d" => transform_2d(call),
        "transformmatrix" | "determinant" => return Some(matrices::numbers(call, count)),
        "blackbody" => return Some(blackbody(call)),
        node => {
            return blending::result(call, node)
                .map(Ok)
                .or_else(|| patterns::result(call, node, count))
                .or_else(|| surroundings::result(call, node, count))
                .or_else(|| images::result(call, node, count, output));
        }
    }))
}

/// Those that work on each number by itself.
fn unary(node: &str) -> Option<Unary> {
    Some(match node {
        "absval" => Unary::Absolute,
        "sign" => Unary::Sign,
        "floor" => Unary::Floor,
        "ceil" => Unary::Ceiling,
        "round" => Unary::Round,
        "fract" => Unary::Fraction,
        "sqrt" => Unary::SquareRoot,
        "exp" => Unary::Exponential,
        "ln" => Unary::Logarithm,
        "sin" => Unary::Sine,
        "cos" => Unary::Cosine,
        "tan" => Unary::Tangent,
        "asin" => Unary::ArcSine,
        "acos" => Unary::ArcCosine,
        _ => return None,
    })
}

fn binary(node: &str) -> Option<Binary> {
    Some(match node {
        "add" => Binary::Add,
        "subtract" => Binary::Subtract,
        "divide" => Binary::Divide,
        "modulo" => Binary::Modulo,
        "power" => Binary::Power,
        "min" => Binary::Minimum,
        "max" => Binary::Maximum,
        _ => return None,
    })
}

fn pair(call: &mut Call) -> [Numbers; 2] {
    ["in1", "in2"].map(|name| call.numbers(name))
}

/// Whether the library has no graph for this one.
fn is_plain(call: &Call) -> bool {
    call.definition
        .is_some_and(|definition| definition.graph.is_none())
}

fn clamp(w: &mut Wiring, a: Numbers, low: Numbers, high: Numbers) -> Numbers {
    let above = w.binary(Binary::Maximum, a, low);
    w.binary(Binary::Minimum, above, high)
}

fn smoothstep(w: &mut Wiring, a: Numbers, low: Numbers, high: Numbers) -> Numbers {
    let (zero, one) = (Numbers::one(0.0), Numbers::one(1.0));
    let (above, range) = (w.subtract(a, low), w.subtract(high, low));
    let share = w.divide(above, range);
    let share = clamp(w, share, zero, one);
    // 3 s² - 2 s³
    let twice = w.multiply(share, Numbers::one(-2.0));
    let slope = w.add(twice, Numbers::one(3.0));
    let square = w.multiply(share, share);
    let smooth = w.multiply(square, slope);
    if range.as_number().is_some_and(|range| range > 0.0) {
        return smooth;
    }
    // Without a range in between it is a step, also when the two are the wrong way round.
    let below = w.choose(a, low, smooth, zero);
    w.choose(high, a, below, one)
}

/// Takes one of two values, depending on how two numbers compare.
fn choice(call: &mut Call) -> Numbers {
    let [this, that] = ["value1", "value2"].map(|name| call.numbers(name));
    let node = call.node();
    // Those that answer yes or no have no values to choose from.
    let has_values = call
        .definition
        .is_some_and(|definition| definition.input("in1").is_some());
    let values = |call: &mut Call, name: &str, otherwise: f32| {
        if has_values {
            call.numbers(name)
        } else {
            Numbers::one(otherwise)
        }
    };
    if let (Some(this), Some(that)) = (this.as_number(), that.as_number()) {
        let holds = match node {
            "ifgreater" => this > that,
            "ifgreatereq" => this >= that,
            _ => this == that,
        };
        // The other value may need something that cannot be shown.
        return if holds {
            values(call, "in1", 1.0)
        } else {
            values(call, "in2", 0.0)
        };
    }
    let (then, otherwise) = (values(call, "in1", 1.0), values(call, "in2", 0.0));
    let w = call.wiring();
    match node {
        "ifgreater" => w.choose(this, that, then, otherwise),
        "ifgreatereq" => w.choose(that, this, otherwise, then),
        _ => w.choose_equal(this, that, then, otherwise),
    }
}

/// Numbers in another order, by letters. MaterialX had this before version 1.39.
fn swizzle(call: &mut Call) -> Result<Numbers, String> {
    let a = match call.given("in", Kind::Vector4) {
        Some(Value::Numbers(a)) => a,
        _ => Numbers::one(0.0),
    };
    let channels = call.text_or("channels", "");
    let mut single = Vec::new();
    for channel in channels.chars() {
        single.push(match channel {
            '0' => Numbers::one(0.0),
            '1' => Numbers::one(1.0),
            _ => {
                let place = "rgbaxyzw".find(channel);
                let place = place.ok_or_else(|| call.complaint("has an unknown channel."))?;
                call.wiring().pick(a, &[place % 4])
            }
        });
    }
    match single.len() {
        1 => Ok(single[0]),
        2..=4 => Ok(call.wiring().combine(&single)),
        _ => Err(call.complaint("has no channels.")),
    }
}

/// Turns clockwise by an angle in degrees, as MaterialX does.
fn rotate_2d(w: &mut Wiring, a: Numbers, amount: Numbers) -> Numbers {
    if let Some(amount) = amount.as_number() {
        let (sine, cosine) = amount.to_radians().sin_cos();
        let rows = [
            vec4(cosine, sine, 0.0, 0.0),
            vec4(-sine, cosine, 0.0, 0.0),
            Vec4::Z,
        ];
        return w.transform(a, rows);
    }
    let [sine, cosine] = turn(w, amount);
    let less = w.multiply(sine, Numbers::one(-1.0));
    let [x, y] = [0, 1].map(|i| w.pick(a, &[i]));
    let ways = [w.combine(&[cosine, less]), w.combine(&[sine, cosine])];
    let [along, across] = [w.multiply(ways[0], x), w.multiply(ways[1], y)];
    w.add(along, across)
}

/// The sine and cosine of an angle in degrees.
fn turn(w: &mut Wiring, amount: Numbers) -> [Numbers; 2] {
    let radians = w.multiply(amount, Numbers::one(1f32.to_radians()));
    [Unary::Sine, Unary::Cosine].map(|unary| w.unary(unary, radians))
}

/// Turns clockwise around an axis that points to the viewer.
pub fn rotate_3d(w: &mut Wiring, a: Numbers, amount: Numbers, axis: Numbers) -> Numbers {
    if axis.is(0.0) {
        return a;
    }
    let axis = w.normalize(axis);
    if let (Some(amount), Some(axis)) = (amount.as_number(), axis.as_known()) {
        let turn = Mat3::from_axis_angle(axis.truncate(), -amount.to_radians());
        let columns = turn.transpose();
        return w.transform(a, [0, 1, 2].map(|i| columns.col(i).extend(0.0)));
    }
    // By Rodrigues: v cos + (v × axis) sin + axis (axis · v) (1 - cos)
    let [sine, cosine] = turn(w, amount);
    let straight = w.multiply(a, cosine);
    let across = w.cross(a, axis);
    let across = w.multiply(across, sine);
    let (along, rest) = (w.dot(axis, a), w.rest(cosine));
    let along = w.multiply(along, rest);
    let along = w.multiply(axis, along);
    let sum = w.add(straight, across);
    w.add(sum, along)
}

/// USD moves places on a picture: scales them, turns them counterclockwise, and shifts them.
fn transform_2d(call: &mut Call) -> Numbers {
    let zero = Numbers::new(&[0.0, 0.0]);
    let a = call.numbers_or("in", Kind::Vector2, zero);
    let scale = call.numbers_or("scale", Kind::Vector2, Numbers::new(&[1.0, 1.0]));
    let rotation = call.numbers_or("rotation", Kind::Float, Numbers::one(0.0));
    let translation = call.numbers_or("translation", Kind::Vector2, zero);
    let w = call.wiring();
    let known = (
        scale.as_known(),
        rotation.as_number(),
        translation.as_known(),
    );
    if let (Some(scale), Some(rotation), Some(shift)) = known {
        let (sine, cosine) = rotation.to_radians().sin_cos();
        let rows = [
            vec4(cosine * scale.x, -sine * scale.y, 0.0, shift.x),
            vec4(sine * scale.x, cosine * scale.y, 0.0, shift.y),
            Vec4::Z,
        ];
        return w.transform(a, rows);
    }
    let scaled = w.multiply(a, scale);
    let back = w.multiply(rotation, Numbers::one(-1.0));
    let turned = rotate_2d(w, scaled, back);
    w.add(turned, translation)
}

/// The color of something that glows, by the same fit to Planck's law as in MaterialX. The
/// colors are Rec. 709 with a luminance of one.
fn blackbody(call: &mut Call) -> Result<Numbers, String> {
    let Some(kelvin) = call.numbers("temperature").as_number() else {
        return Err(call.complaint("has a temperature that changes."));
    };
    let t = f64::from(kelvin.clamp(800.0, 25000.0));
    let by_powers = |[a, b, c, d]: [f64; 4], x: f64| ((a * x + b) * x + c) * x + d;
    let x = by_powers(
        if t < 4000.0 {
            [-0.2661239e9, -0.2343580e6, 0.8776956e3, 0.179910]
        } else {
            [-3.0258469e9, 2.1070379e6, 0.2226347e3, 0.240390]
        },
        1.0 / t,
    );
    let y = by_powers(
        if t < 2222.0 {
            [-1.1063814, -1.34811020, 2.18555832, -0.20219683]
        } else if t < 4000.0 {
            [-0.9549476, -1.37418593, 2.09137015, -0.16748867]
        } else {
            [3.0817580, -5.87338670, 3.75112997, -0.37001483]
        },
        x,
    );
    let xyz = dvec3(x / y, 1.0, (1.0 - x - y) / y);
    let to_rgb = dmat3(
        dvec3(3.2406, -0.9689, 0.0557),
        dvec3(-1.5372, 1.8758, -0.2040),
        dvec3(-0.4986, 0.0415, 1.0570),
    );
    Ok(Numbers::three((to_rgb * xyz).max(DVec3::ZERO).as_vec3()))
}
