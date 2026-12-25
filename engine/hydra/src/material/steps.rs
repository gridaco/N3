//! The steps that a material's network is made of. They are those of the renderer, but
//! pictures only have numbers here, so none of this needs a graphics card.

use std::sync::Arc;

use glam::{Vec3, Vec4, Vec4Swizzles, vec3};
use n3_render::{Beyond, Binary, Space, Unary};

/// What a step makes: four numbers. This is its place in the list of steps.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Wire(pub u32);

#[derive(Debug, Clone, PartialEq)]
pub struct Step {
    pub act: Act,
    /// The steps before it whose results go in. How many depends on what it does.
    pub inputs: Vec<Wire>,
}

/// What a step does. See `n3_render::Step`, which has the same ones.
#[derive(Debug, Clone, PartialEq)]
pub enum Act {
    Value(Vec4),
    /// What the shape says under this name, for something that needs so many numbers.
    Named {
        name: Arc<str>,
        count: usize,
        otherwise: Vec4,
    },
    /// The tangents that belong to places on pictures. This is the name of the places.
    Tangent(Arc<str>),
    Position(Space),
    Normal(Space),
    /// From a place.
    Picture {
        /// Its place in the material's list of pictures.
        picture: u32,
        beyond: [Beyond; 2],
        otherwise: Vec4,
    },
    /// From a normal and a tangent.
    Bend,
    /// From a direction in the shape's own space.
    ToWorld,
    /// From two values and the share of the second.
    Mix,
    /// From two numbers to compare, what to take where the first is larger, and what to take
    /// elsewhere.
    Choose,
    Pick([u8; 4]),
    /// From four values, the first number of each.
    Combine,
    Transform([Vec4; 3]),
    /// From a place, how much finer each octave is, and how much less it counts.
    Noise {
        octaves: u32,
    },
    Unary(Unary),
    Binary(Binary),
}

impl Act {
    /// The result, if that can be known without a graphics card. It is what `network.wgsl`
    /// would make.
    pub fn result(&self, inputs: &[Vec4]) -> Option<Vec4> {
        Some(match (self, inputs) {
            (Self::Value(value), _) => *value,
            (Self::Mix, &[from, to, share]) => from * (Vec4::ONE - share) + to * share,
            (Self::Choose, &[this, that, then, otherwise]) => {
                Vec4::select(this.cmpgt(that), then, otherwise)
            }
            (Self::Pick(places), &[a]) => Vec4::from_array(places.map(|place| a[place as usize])),
            (Self::Combine, &[a, b, c, d]) => Vec4::new(a.x, b.x, c.x, d.x),
            (Self::Transform(rows), &[a]) => {
                let [x, y, z] = rows.map(|row| row.dot(a.xyz().extend(1.0)));
                Vec4::new(x, y, z, a.w)
            }
            (Self::Unary(unary), &[a]) => of_one(*unary, a),
            (Self::Binary(binary), &[a, b]) => of_two(*binary, a, b),
            _ => return None,
        })
    }
}

fn each(a: Vec4, result: impl Fn(f32) -> f32) -> Vec4 {
    Vec4::from_array(a.to_array().map(result))
}

fn each_two(a: Vec4, b: Vec4, result: impl Fn(f32, f32) -> f32) -> Vec4 {
    Vec4::from_array(std::array::from_fn(|i| result(a[i], b[i])))
}

fn of_one(unary: Unary, a: Vec4) -> Vec4 {
    let within_one = a.clamp(Vec4::NEG_ONE, Vec4::ONE);
    match unary {
        Unary::Absolute => a.abs(),
        Unary::Sign => each(a, |a| if a == 0.0 { 0.0 } else { a.signum() }),
        Unary::Floor => a.floor(),
        Unary::Ceiling => a.ceil(),
        Unary::Round => (a + 0.5).floor(),
        Unary::Fraction => a - a.floor(),
        Unary::SquareRoot => each(a, |a| a.max(0.0).sqrt()),
        Unary::Exponential => each(a, f32::exp),
        Unary::Logarithm => each(a, |a| if a > 0.0 { a.ln() } else { 0.0 }),
        Unary::Sine => each(a, f32::sin),
        Unary::Cosine => each(a, f32::cos),
        Unary::Tangent => each(a, f32::tan),
        Unary::ArcSine => each(within_one, f32::asin),
        Unary::ArcCosine => each(within_one, f32::acos),
        Unary::Length => Vec4::splat(a.xyz().length()),
        Unary::Normalize => (a.xyz() / a.xyz().length().max(1e-37)).extend(1.0),
        Unary::ToHsv => hsv_from_rgb(a.xyz()).extend(a.w),
        Unary::FromHsv => rgb_from_hsv(a.xyz()).extend(a.w),
    }
}

fn of_two(binary: Binary, a: Vec4, b: Vec4) -> Vec4 {
    let divided = |a, b| if b == 0.0 { 0.0 } else { a / b };
    match binary {
        Binary::Add => a + b,
        Binary::Subtract => a - b,
        Binary::Multiply => a * b,
        Binary::Divide => each_two(a, b, divided),
        Binary::Modulo => a - b * each_two(a, b, divided).floor(),
        Binary::Power => each_two(a, b, raised),
        Binary::Minimum => a.min(b),
        Binary::Maximum => a.max(b),
        Binary::ArcTangent => each_two(a, b, |y, x| {
            if x == 0.0 && y == 0.0 {
                0.0
            } else {
                y.atan2(x)
            }
        }),
        Binary::Dot => Vec4::splat(a.xyz().dot(b.xyz())),
        Binary::Cross => a.xyz().cross(b.xyz()).extend(1.0),
    }
}

/// Numbers below zero can only be raised to whole numbers. Everything else gives zero.
fn raised(a: f32, b: f32) -> f32 {
    if a > 0.0 {
        return a.powf(b);
    }
    if a == 0.0 {
        return if b == 0.0 { 1.0 } else { 0.0 };
    }
    if b != b.floor() {
        return 0.0;
    }
    let is_odd = (b - 2.0 * (0.5 * b).floor()).abs() == 1.0;
    let size = (-a).powf(b);
    if is_odd { -size } else { size }
}

/// Hue, saturation and value, each from 0 to 1.
fn hsv_from_rgb(c: Vec3) -> Vec3 {
    let most = c.max_element();
    let range = most - c.min_element();
    if most <= 0.0 || range <= 0.0 {
        return vec3(0.0, 0.0, most);
    }
    let hue = if c.x >= most {
        (c.y - c.z) / range
    } else if c.y >= most {
        2.0 + (c.z - c.x) / range
    } else {
        4.0 + (c.x - c.y) / range
    };
    vec3((hue / 6.0).rem_euclid(1.0), range / most, most)
}

fn rgb_from_hsv(c: Vec3) -> Vec3 {
    let place = 6.0 * c.x.rem_euclid(1.0);
    let shares = vec3(
        (place - 3.0).abs() - 1.0,
        2.0 - (place - 2.0).abs(),
        2.0 - (place - 4.0).abs(),
    );
    c.z * Vec3::ONE.lerp(shares.clamp(Vec3::ZERO, Vec3::ONE), c.y)
}

#[cfg(test)]
mod tests {
    use std::f32::consts::{FRAC_PI_2, PI, SQRT_2};

    use glam::vec4;

    use super::*;

    #[track_caller]
    fn check(act: Act, inputs: &[Vec4], expected: Vec4) {
        let found = act.result(inputs).expect("it can be known");
        assert!(found.abs_diff_eq(expected, 1e-5), "{act:?}: {found}");
    }

    #[test]
    fn steps_with_one_input() {
        let a = vec4(-1.5, 0.0, 0.25, 2.5);
        let on = |unary, expected| check(Act::Unary(unary), &[a], expected);
        on(Unary::Absolute, vec4(1.5, 0.0, 0.25, 2.5));
        on(Unary::Sign, vec4(-1.0, 0.0, 1.0, 1.0));
        on(Unary::Floor, vec4(-2.0, 0.0, 0.0, 2.0));
        on(Unary::Ceiling, vec4(-1.0, 0.0, 1.0, 3.0));
        on(Unary::Round, vec4(-1.0, 0.0, 0.0, 3.0));
        on(Unary::Fraction, vec4(0.5, 0.0, 0.25, 0.5));
        on(Unary::SquareRoot, vec4(0.0, 0.0, 0.5, 1.581139));
        on(Unary::Exponential, vec4(0.223130, 1.0, 1.284025, 12.182494));
        on(Unary::Logarithm, vec4(0.0, 0.0, -1.386294, 0.916291));
        on(Unary::Sine, vec4(-0.997495, 0.0, 0.247404, 0.598472));
        on(Unary::Cosine, vec4(0.070737, 1.0, 0.968912, -0.801144));
        on(Unary::Tangent, vec4(-14.101_42, 0.0, 0.255_342, -0.747_022));
        on(Unary::ArcSine, vec4(-FRAC_PI_2, 0.0, 0.252_680, FRAC_PI_2));
        on(Unary::ArcCosine, vec4(PI, FRAC_PI_2, 1.318_116, 0.0));

        let a = vec4(3.0, 4.0, 12.0, 0.5);
        check(Act::Unary(Unary::Length), &[a], Vec4::splat(13.0));
        let unit = vec4(3.0 / 13.0, 4.0 / 13.0, 12.0 / 13.0, 1.0);
        check(Act::Unary(Unary::Normalize), &[a], unit);
        check(Act::Unary(Unary::Normalize), &[Vec4::ZERO], Vec4::W);
    }

    #[test]
    fn steps_with_two_inputs() {
        let a = vec4(-2.0, 7.0, 0.0, 2.0);
        let b = vec4(3.0, -4.0, 0.0, 0.5);
        let on = |binary, expected| check(Act::Binary(binary), &[a, b], expected);
        on(Binary::Add, vec4(1.0, 3.0, 0.0, 2.5));
        on(Binary::Subtract, vec4(-5.0, 11.0, 0.0, 1.5));
        on(Binary::Multiply, vec4(-6.0, -28.0, 0.0, 1.0));
        on(Binary::Divide, vec4(-0.666667, -1.75, 0.0, 4.0));
        on(Binary::Modulo, vec4(1.0, -1.0, 0.0, 0.0));
        on(Binary::Power, vec4(-8.0, 0.000_416, 1.0, SQRT_2));
        on(Binary::Minimum, vec4(-2.0, -4.0, 0.0, 0.5));
        on(Binary::Maximum, vec4(3.0, 7.0, 0.0, 2.0));
        on(Binary::ArcTangent, vec4(-0.588003, 2.089942, 0.0, 1.325818));
        on(Binary::Dot, Vec4::splat(-34.0));
        // (7 * 0 - 0 * -4, 0 * 3 - -2 * 0, -2 * -4 - 7 * 3)
        on(Binary::Cross, vec4(0.0, 0.0, -13.0, 1.0));
    }

    #[test]
    fn powers_of_numbers_below_zero() {
        for (base, exponent, expected) in [
            (-2.0, 2.0, 4.0),
            (-2.0, 3.0, -8.0),
            (-2.0, -1.0, -0.5),
            (-2.0, 0.5, 0.0),
            (-2.0, 0.0, 1.0),
            (0.0, 0.0, 1.0),
            (0.0, 2.0, 0.0),
            (0.0, -1.0, 0.0),
        ] {
            assert_eq!(raised(base, exponent), expected, "{base} ^ {exponent}");
        }
    }

    #[test]
    fn hue_goes_around_and_back() {
        for (rgb, hsv) in [
            (vec3(1.0, 0.0, 0.0), vec3(0.0, 1.0, 1.0)),
            (vec3(0.0, 0.5, 0.0), vec3(1.0 / 3.0, 1.0, 0.5)),
            (vec3(0.5, 0.5, 1.0), vec3(2.0 / 3.0, 0.5, 1.0)),
            (vec3(1.0, 0.0, 0.5), vec3(11.0 / 12.0, 1.0, 1.0)),
            (vec3(0.3, 0.3, 0.3), vec3(0.0, 0.0, 0.3)),
        ] {
            assert!(hsv_from_rgb(rgb).abs_diff_eq(hsv, 1e-6), "{rgb}");
            assert!(rgb_from_hsv(hsv).abs_diff_eq(rgb, 1e-6), "{hsv}");
        }
    }

    #[test]
    fn steps_that_put_numbers_together() {
        let a = vec4(1.0, 2.0, 3.0, 4.0);
        let b = vec4(4.0, 3.0, 2.0, 1.0);
        check(
            Act::Mix,
            &[a, b, Vec4::splat(0.25)],
            vec4(1.75, 2.25, 2.75, 3.25),
        );
        let [then, otherwise] = [Vec4::splat(10.0), Vec4::splat(20.0)];
        // Equal numbers are not larger.
        let of_two = [a, vec4(0.0, 2.0, 4.0, 0.0), then, otherwise];
        check(Act::Choose, &of_two, vec4(10.0, 20.0, 20.0, 10.0));
        check(Act::Pick([2, 1, 0, 0]), &[a], vec4(3.0, 2.0, 1.0, 1.0));
        check(
            Act::Combine,
            &[a, b, then, otherwise],
            vec4(1.0, 4.0, 10.0, 20.0),
        );
        let rows = [vec4(1.0, 0.0, 0.0, 5.0), vec4(0.0, 0.0, 2.0, 0.0), Vec4::W];
        check(Act::Transform(rows), &[a], vec4(6.0, 6.0, 1.0, 4.0));
    }

    #[test]
    fn what_depends_on_the_surface_is_not_known() {
        assert_eq!(Act::Position(Space::Shape).result(&[]), None);
        assert_eq!(Act::Bend.result(&[Vec4::Z, Vec4::X]), None);
        assert_eq!(Act::Noise { octaves: 1 }.result(&[Vec4::ONE; 3]), None);
    }
}
