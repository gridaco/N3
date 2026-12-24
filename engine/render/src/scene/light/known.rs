//! What a light gives to a point, worked out in double precision and without any shader.
//!
//! A light that is equally bright all over is known by its outline. Then sums over all the
//! directions it covers become sums over the edges, which have closed forms.

use glam::DVec3;

use crate::LightForm;

/// The light of radiance one that a surface at `point` receives from what it can see of
/// the light. That is the part above the plane through the point.
pub(crate) fn received(form: &LightForm, point: DVec3, normal: DVec3) -> f64 {
    arriving(&above(&outline(form, point), normal)).dot(normal)
}

/// The light of radiance one that arrives from inside an outline: each direction, summed up.
/// Its share along a normal is what a matte surface receives.
///
/// Lambert's formula for polygons (1760): every edge adds half the angle it covers, along
/// the normal of the plane through the edge and the point.
pub(super) fn arriving(outline: &[DVec3]) -> DVec3 {
    edges(outline)
        .map(|(a, b)| 0.5 * a.angle_between(b) * a.cross(b).normalize_or_zero())
        .sum()
}

/// How much of the sphere of directions lies inside an outline, triangle by triangle. After
/// Van Oosterom and Strackee, "The Solid Angle of a Plane Triangle" (1983).
pub(super) fn solid_angle(outline: &[DVec3]) -> f64 {
    let Some(first) = outline.first().map(|corner| corner.normalize()) else {
        return 0.0;
    };
    edges(outline)
        .map(|(b, c)| {
            let (b, c) = (b.normalize(), c.normalize());
            let volume = first.dot(b.cross(c));
            2.0 * volume.atan2(1.0 + first.dot(b) + b.dot(c) + c.dot(first))
        })
        .sum()
}

/// The corners of a light as seen from a point, counted from there and against the clock.
/// None where it does not shine.
pub(super) fn outline(form: &LightForm, point: DVec3) -> Vec<DVec3> {
    match *form {
        LightForm::Rectangle { center, right, up } => {
            let to_center = center - point;
            let (right, up) = (0.5 * right.as_dvec3(), 0.5 * up.as_dvec3());
            if to_center.dot(up.cross(right)) >= 0.0 {
                return Vec::new();
            }
            [-right - up, right - up, right + up, up - right]
                .map(|corner| to_center + corner)
                .to_vec()
        }
    }
}

/// The part of an outline on the side of `normal`.
fn above(outline: &[DVec3], normal: DVec3) -> Vec<DVec3> {
    let mut kept = Vec::new();
    for (a, b) in edges(outline) {
        let (height_a, height_b) = (a.dot(normal), b.dot(normal));
        if height_a >= 0.0 {
            kept.push(a);
        }
        if (height_a >= 0.0) != (height_b >= 0.0) {
            kept.push(a.lerp(b, height_a / (height_a - height_b)));
        }
    }
    kept
}

fn edges(outline: &[DVec3]) -> impl Iterator<Item = (DVec3, DVec3)> {
    let next = outline.iter().cycle().skip(1);
    outline.iter().copied().zip(next.copied())
}
