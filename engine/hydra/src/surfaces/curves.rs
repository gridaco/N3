//! USD basis curves without normals are tubes. Reduce each polynomial span to
//! a few straight spans. The renderer intersects the round surface itself,
//! so a closer view never reveals a polygon around a strand.

use glam::{Vec2, Vec3, Vec4};

use super::making::{Given, Made};
use crate::bridge;
use crate::scene::{Curves, NamedValues, Shape, Values};
use crate::values::{self, DISPLAY_COLOR};

pub(super) fn make(
    topology: &bridge::Curves,
    points: &bridge::Values,
    widths: &bridge::Values,
    oriented: bool,
    given: &Given,
) -> Made {
    let mut made = Made::default();
    let shape = match read(topology, points, widths, oriented, given, &mut made) {
        Ok(shape) => Some(shape),
        Err(why) => {
            made.shape_missing
                .push(format!("Its basis curves are left out: {why}."));
            None
        }
    };
    made.shapes.push(shape);
    made
}

#[derive(Clone, Copy, PartialEq)]
enum Basis {
    Line,
    Bezier,
    Spline,
    CatmullRom,
}

#[derive(Clone, Copy)]
struct Layout {
    basis: Basis,
    closed: bool,
    pinned: bool,
}

impl Layout {
    fn new(topology: &bridge::Curves) -> Result<Self, String> {
        let basis = match (topology.kind.as_str(), topology.basis.as_str()) {
            ("linear", _) => Basis::Line,
            ("cubic", "bezier") => Basis::Bezier,
            ("cubic", "bspline") => Basis::Spline,
            ("cubic", "catmullRom") => Basis::CatmullRom,
            (kind, basis) => {
                return Err(format!(
                    "the basis `{basis}` for `{kind}` curves is not supported"
                ));
            }
        };
        let (closed, pinned) = match topology.wrap.as_str() {
            "periodic" => (true, false),
            "nonperiodic" => (false, false),
            "pinned" if matches!(basis, Basis::Spline | Basis::CatmullRom) => (false, true),
            wrap => return Err(format!("the wrap `{wrap}` is not supported for this basis")),
        };
        Ok(Self {
            basis,
            closed,
            pinned,
        })
    }

    fn spans(self, n: usize) -> Option<usize> {
        let extra = usize::from(!self.closed);
        match self.basis {
            Basis::Line if n >= 2 => Some(n - extra),
            Basis::Bezier if n >= 3 + extra && (n - extra).is_multiple_of(3) => {
                Some((n - extra) / 3)
            }
            Basis::Spline | Basis::CatmullRom if self.pinned && n >= 2 => Some(n - 1),
            Basis::Spline | Basis::CatmullRom if n >= 4 || self.closed && n >= 3 => {
                Some(n - 3 * extra)
            }
            _ => None,
        }
    }

    fn span(self, n: usize, i: usize, first: usize, indices: &[i32]) -> Span {
        let start = if self.basis == Basis::Bezier {
            3 * i
        } else {
            i
        };
        let points = [0, 1, 2, 3].map(|j| {
            let local = if self.pinned {
                (start + j).saturating_sub(1).min(n - 1)
            } else {
                (start + j) % n
            };
            let k = first + local;
            if indices.is_empty() {
                k
            } else {
                indices[k] as usize
            }
        });
        Span {
            basis: self.basis,
            points,
            before: self.pinned && i == 0,
            after: self.pinned && i + 2 == n,
        }
    }
}

struct Span {
    basis: Basis,
    points: [usize; 4],
    before: bool,
    after: bool,
}

impl Span {
    /// Two extrapolated neighbors pin the ends. Express the result in
    /// Bernstein form, also for cubic interpolation of vertex attributes.
    fn controls(&self, at: impl Fn(usize) -> Vec4) -> [Vec4; 4] {
        let [mut a, b, c, mut d] = self.points.map(at);
        if self.before {
            a = 2. * b - c;
        }
        if self.after {
            d = 2. * c - b;
        }
        match self.basis {
            Basis::Line => straight(a, b),
            Basis::Bezier => [a, b, c, d],
            Basis::CatmullRom => [b, b + (c - a) / 6., c + (b - d) / 6., c],
            Basis::Spline => [
                (a + 4. * b + c) / 6.,
                (2. * b + c) / 3.,
                (b + 2. * c) / 3.,
                (b + 4. * c + d) / 6.,
            ],
        }
    }

    fn attribute(&self, values: &bridge::Values, curve: usize, ends: [usize; 2]) -> [Vec4; 4] {
        let at = |i: usize| {
            let mut v = Vec4::ZERO;
            let start = i * values.width;
            v.as_mut()[..values.width]
                .copy_from_slice(&values.numbers[start..start + values.width]);
            v
        };
        match values.spread.as_str() {
            "constant" => [at(0); 4],
            "uniform" => [at(curve); 4],
            "varying" => straight(at(ends[0]), at(ends[1])),
            _ => self.controls(at),
        }
    }
}

fn straight(a: Vec4, b: Vec4) -> [Vec4; 4] {
    [a, a.lerp(b, 1. / 3.), a.lerp(b, 2. / 3.), b]
}

fn sample([a, b, c, d]: [Vec4; 4], t: f32) -> Vec4 {
    let s = 1. - t;
    a * (s * s * s) + b * (3. * s * s * t) + c * (3. * s * t * t) + d * (t * t * t)
}

/// Linear interpolation error is bounded by max |P''| / (8 n²).
/// Bound the second derivative by its two ends, including changes in
/// radius. Spend at most 1/64 of a span on a very fine strand, and cap
/// the work even if an author has put both ends at one point.
fn pieces([a, b, c, d]: [Vec4; 4]) -> usize {
    let bend = (a - 2. * b + c).length().max((b - 2. * c + d).length());
    let step = (d - a).length();
    let tolerance = (0.25 * a.w.max(d.w))
        .clamp(step / 64., step / 32.)
        .max(1e-12);
    (0.75 * bend / tolerance).sqrt().ceil().clamp(1., 32.) as usize
}

struct Sizes {
    curves: usize,
    vertices: usize,
    varying: usize,
}

impl Sizes {
    fn check(&self, values: &bridge::Values, what: &str) -> Result<(), String> {
        if !(1..=4).contains(&values.width) || !values.numbers.len().is_multiple_of(values.width) {
            return Err(format!(
                "its {what} have an unsupported number of components"
            ));
        }
        let expected = match values.spread.as_str() {
            "constant" => 1,
            "uniform" => self.curves,
            "vertex" => self.vertices,
            "varying" => self.varying,
            other => {
                return Err(format!(
                    "its {what} have unsupported interpolation `{other}`"
                ));
            }
        };
        let actual = values.numbers.len() / values.width;
        if actual != expected {
            return Err(format!(
                "it has {actual} {what} with `{}` interpolation, but needs {expected}",
                values.spread
            ));
        }
        Ok(())
    }
}

fn read(
    topology: &bridge::Curves,
    points: &bridge::Values,
    widths: &bridge::Values,
    oriented: bool,
    given: &Given,
    made: &mut Made,
) -> Result<Shape, String> {
    if oriented {
        return Err("normals describe oriented ribbons, which are not supported yet".into());
    }
    if widths.numbers.is_empty() {
        return Err("there are no widths".into());
    }
    if widths.width != 1 || widths.numbers.iter().any(|w| !w.is_finite() || *w < 0.) {
        return Err("widths must be finite nonnegative numbers".into());
    }
    if points.width != 3
        || !points.numbers.len().is_multiple_of(3)
        || points.numbers.iter().any(|p| !p.is_finite())
    {
        return Err("the points must have three finite coordinates".into());
    }
    let points: &[Vec3] = bytemuck::cast_slice(&points.numbers);
    let layout = Layout::new(topology)?;
    let mut total = 0;
    let mut sizes = Sizes {
        curves: topology.counts.len(),
        vertices: points.len(),
        varying: 0,
    };
    let mut spans = Vec::with_capacity(sizes.curves);
    for (i, &n) in topology.counts.iter().enumerate() {
        let count = usize::try_from(n)
            .ok()
            .and_then(|n| layout.spans(n))
            .ok_or_else(|| format!("curve {i} cannot have {n} points with this basis and wrap"))?;
        spans.push(count);
        total += n as usize;
        sizes.varying += count + usize::from(!layout.closed);
    }
    let indices = &topology.indices;
    let size = if indices.is_empty() {
        points.len()
    } else {
        indices.len()
    };
    if total == 0 || total != size {
        return Err(format!(
            "the counts need {total} points and there are {size}"
        ));
    }
    if indices.iter().any(|&i| i as usize >= points.len()) {
        return Err("a point index is out of range".into());
    }
    sizes.check(widths, "widths")?;
    let mut shape = Shape {
        points: Vec::with_capacity(total),
        triangles: vec![],
        curves: None,
        normals: None,
        named: vec![],
    };
    let mut data = Curves {
        counts: Vec::with_capacity(sizes.curves),
        radii: Vec::with_capacity(total),
    };
    let mut attributes = Vec::new();
    for (name, values) in given {
        let missing = if &**name == DISPLAY_COLOR {
            &mut made.color_missing
        } else {
            &mut made.shape_missing
        };
        if values.spread.is_empty() || values.spread == "constant" {
            if let Some(one) = values::everywhere("basisCurves", name, values, missing) {
                shape.named.push((name.clone(), one));
            }
        } else if let Err(reason) = sizes.check(values, &values::called(name)) {
            missing.push(format!("Some values are not used because {reason}."));
        } else {
            attributes.push((name, values, Vec::with_capacity(total)));
        }
    }
    // Even a straight cubic can have color only on its inner controls.
    let minimum = if attributes.iter().any(|(_, v, _)| v.spread == "vertex") {
        4
    } else {
        1
    };
    let (mut first, mut varying) = (0, 0);
    for (curve, (&n, count)) in topology.counts.iter().zip(spans).enumerate() {
        let start = shape.points.len();
        for i in 0..count {
            let span = layout.span(n as usize, i, first, indices);
            let ends = [
                varying + i,
                varying
                    + if layout.closed {
                        (i + 1) % count
                    } else {
                        i + 1
                    },
            ];
            let mut controls = span.controls(|j| points[j].extend(0.));
            let diameters = span.attribute(widths, curve, ends);
            for (p, w) in controls.iter_mut().zip(diameters) {
                p.w = w.x * 0.5;
            }
            if controls.iter().any(|p| !p.is_finite()) {
                return Err(format!(
                    "curve {curve} has a control outside the supported range"
                ));
            }
            let steps = if layout.basis == Basis::Line {
                1
            } else {
                pieces(controls).max(minimum)
            };
            let samples = usize::from(i > 0)..=steps;
            for j in samples.clone() {
                let p = sample(controls, j as f32 / steps as f32);
                shape.points.push(p.truncate());
                data.radii.push(p.w.max(0.));
            }
            for (_, values, out) in &mut attributes {
                let controls = span.attribute(values, curve, ends);
                out.extend(
                    samples
                        .clone()
                        .map(|j| sample(controls, j as f32 / steps as f32)),
                );
            }
        }
        data.counts.push(
            (shape.points.len() - start)
                .try_into()
                .map_err(|_| "a curve is too long")?,
        );
        first += n as usize;
        varying += count + usize::from(!layout.closed);
    }
    for (name, values, out) in attributes {
        let named = match values.width {
            1 => NamedValues::One(Values::Points(out.iter().map(|p: &Vec4| p.x).collect())),
            2 => NamedValues::Two(Values::Points(
                out.iter().map(|p| Vec2::new(p.x, p.y)).collect(),
            )),
            3 => NamedValues::Three(Values::Points(out.iter().map(|p| p.truncate()).collect())),
            _ => NamedValues::Four(Values::Points(out)),
        };
        shape.named.push((name.clone(), named));
    }
    shape.curves = Some(data);
    Ok(shape)
}
