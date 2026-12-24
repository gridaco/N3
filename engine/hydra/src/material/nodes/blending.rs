//! Puts one picture on top of another. The formulas are those in MaterialX' specification,
//! under "Compositing Nodes".

use n3_render::{Binary, Unary};

use crate::material::walk::Call;
use crate::material::wiring::{Numbers, Wiring};

/// What MaterialX takes for zero where it would divide by it.
const ALMOST_NOTHING: f32 = 1e-8;

pub fn result(call: &mut Call, node: &str) -> Option<Numbers> {
    let one = Numbers::one(1.0);
    Some(match node {
        "plus" => blend(call, |w, fg, bg| w.add(bg, fg)),
        "minus" => blend(call, |w, fg, bg| w.subtract(bg, fg)),
        "difference" => blend(call, |w, fg, bg| {
            let difference = w.subtract(bg, fg);
            w.unary(Unary::Absolute, difference)
        }),
        "screen" => blend(call, |w, fg, bg| {
            let (fg, bg) = (w.rest(fg), w.rest(bg));
            let dark = w.multiply(fg, bg);
            w.rest(dark)
        }),
        "burn" => {
            let burnt = blend(call, |w, fg, bg| {
                let dark = w.rest(bg);
                let dark = w.divide(dark, fg);
                w.rest(dark)
            });
            let fg = call.numbers("fg");
            only_where(call.wiring(), fg, burnt)
        }
        "dodge" => {
            let dodged = blend(call, |w, fg, bg| {
                let dark = w.rest(fg);
                w.divide(bg, dark)
            });
            let fg = call.numbers("fg");
            let dark = call.wiring().rest(fg);
            only_where(call.wiring(), dark, dodged)
        }
        "over" => blend(call, |w, fg, bg| {
            let seen = seen_through(w, fg);
            let behind = w.multiply(bg, seen);
            w.add(fg, behind)
        }),
        "in" => blend(call, |w, fg, bg| {
            let alpha = w.pick(bg, &[3]);
            w.multiply(fg, alpha)
        }),
        "mask" => blend(call, |w, fg, bg| {
            let alpha = w.pick(fg, &[3]);
            w.multiply(bg, alpha)
        }),
        "out" => blend(call, |w, fg, bg| {
            let seen = seen_through(w, bg);
            w.multiply(fg, seen)
        }),
        "matte" => blend(call, |w, fg, bg| {
            let alpha = w.pick(fg, &[3]);
            let shares = w.with_fourth(alpha, one);
            let (front, seen) = (w.multiply(fg, shares), w.rest(alpha));
            let behind = w.multiply(bg, seen);
            w.add(front, behind)
        }),
        "disjointover" => blend(call, |w, fg, bg| {
            let [front, back] = [fg, bg].map(|color| w.pick(color, &[3]));
            let sum = w.add(front, back);
            // What the front leaves over, as a share of what the back has.
            let left = w.rest(front);
            let left = w.divide(left, back);
            let share = w.choose(sum, one, left, one);
            let behind = w.multiply(bg, share);
            let color = w.add(fg, behind);
            let alpha = w.binary(Binary::Minimum, sum, one);
            w.with_fourth(color, alpha)
        }),
        "inside" => {
            let [a, mask] = ["in", "mask"].map(|name| call.numbers(name));
            call.wiring().multiply(a, mask)
        }
        "outside" => {
            let [a, mask] = ["in", "mask"].map(|name| call.numbers(name));
            let w = call.wiring();
            let rest = w.rest(mask);
            w.multiply(a, rest)
        }
        "premult" | "unpremult" => {
            let a = call.numbers("in");
            let is_there = node == "unpremult";
            let w = call.wiring();
            let alpha = w.pick(a, &[3]);
            let shares = w.with_fourth(alpha, one);
            let binary = if is_there {
                Binary::Divide
            } else {
                Binary::Multiply
            };
            w.binary(binary, a, shares)
        }
        _ => return None,
    })
}

/// The share `mix` of what the node does, and the rest of what was there before.
fn blend(call: &mut Call, result: impl Fn(&mut Wiring, Numbers, Numbers) -> Numbers) -> Numbers {
    let share = call.numbers("mix");
    let bg = call.numbers("bg");
    if share.is(0.0) {
        return bg;
    }
    let fg = call.numbers("fg");
    let w = call.wiring();
    let result = result(w, fg, bg);
    w.mix(bg, result, share)
}

fn seen_through(w: &mut Wiring, color: Numbers) -> Numbers {
    let alpha = w.pick(color, &[3]);
    w.rest(alpha)
}

/// Zero where something was divided by almost nothing.
fn only_where(w: &mut Wiring, divisor: Numbers, result: Numbers) -> Numbers {
    let size = w.unary(Unary::Absolute, divisor);
    w.choose(
        size,
        Numbers::one(ALMOST_NOTHING),
        result,
        Numbers::one(0.0),
    )
}
