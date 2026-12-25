//! How pictures of bumps lie on shapes.

use glam::{Vec2, Vec3, Vec4, Vec4Swizzles};
use n3_render as render;

use crate::fill;
use crate::scene::{NamedValues, Shape, Values};

/// What a shape's tangents are called that belong to these places on pictures. No name in a
/// USD file has a space.
pub fn name(places: &str) -> String {
    format!("tangents of {places}")
}

/// Works them out for a whole shape. Nothing when the shape has no such places, or when the
/// renderer would refuse it anyway.
pub fn of(shape: &Shape, places: &str) -> Option<NamedValues> {
    let work_out = |places: &Values<Vec2>| {
        let places = fill::borrowed(places);
        let tangents = fill::with_borrowed(shape, |shape| render::tangents(shape, places)).ok()?;
        let corners: &[[Vec4; 3]] = tangents.as_chunks().0;
        Some(NamedValues::Four(Values::Corners(corners.to_vec())))
    };
    match shape.named(places)? {
        NamedValues::One(_) => None,
        NamedValues::Two(places) => work_out(places),
        // Pictures are flat, so more numbers mean nothing.
        NamedValues::Three(places) => work_out(&places.map(Vec3::truncate)),
        NamedValues::Four(places) => work_out(&places.map(Vec4::xy)),
    }
}

#[cfg(test)]
mod tests {
    use glam::{vec2, vec4};

    use super::*;

    /// A triangle that faces us, with these places on a picture.
    fn tangents(places: [Vec2; 3]) -> Option<NamedValues> {
        let of_shape_with = |places| {
            let shape = Shape {
                points: vec![Vec3::ZERO, Vec3::X, Vec3::Y],
                triangles: vec![[0, 1, 2]],
                normals: None,
                named: vec![("st".into(), places)],
            };
            assert_eq!(of(&shape, "uv"), None, "it has no such places");
            of(&shape, "st")
        };
        let places = Values::Points(places.to_vec());
        let tangents = of_shape_with(NamedValues::Two(places.clone()));
        // Some files give them more numbers.
        let three = places.map(|place| place.extend(0.5));
        let four = three.map(|place| place.extend(2.0));
        for more in [NamedValues::Three(three), NamedValues::Four(four)] {
            assert_eq!(of_shape_with(more), tangents);
        }
        tangents
    }

    /// They point where the picture goes to the right, and say on which side of that its top
    /// is, seen with the normal pointing up.
    #[test]
    fn tangents_follow_the_picture() {
        let all = |tangent| Some(NamedValues::Four(Values::Corners(vec![[tangent; 3]])));
        let upright = [vec2(0.0, 0.0), vec2(1.0, 0.0), vec2(0.0, 1.0)];
        assert_eq!(tangents(upright), all(vec4(1.0, 0.0, 0.0, 1.0)));
        // A quarter turn: the picture goes to the right where we go down.
        let turned = [vec2(1.0, 0.0), vec2(1.0, 1.0), vec2(0.0, 0.0)];
        assert_eq!(tangents(turned), all(vec4(0.0, -1.0, 0.0, 1.0)));
        let mirrored = [vec2(1.0, 0.0), vec2(0.0, 0.0), vec2(1.0, 1.0)];
        assert_eq!(tangents(mirrored), all(vec4(-1.0, 0.0, 0.0, -1.0)));
    }
}
