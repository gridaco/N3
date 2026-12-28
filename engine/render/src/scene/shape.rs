use std::borrow::Cow;

use bytemuck::NoUninit;
use glam::{Vec2, Vec3, Vec4};

use crate::SceneError;
use crate::range::all_fit;

/// A shape made of triangles, in its own space.
#[derive(Debug, Clone, Copy)]
pub struct Shape<'a> {
    pub points: &'a [Vec3],
    /// Three points each. Seen from outside they run counterclockwise.
    pub triangles: &'a [[u32; 3]],
    /// Normals that make flat triangles look like a smooth surface. They need not have
    /// length one.
    pub normals: Option<Values<'a, Vec3>>,
    /// Whatever else materials ask for by its name: colors, places on textures, tangents.
    pub named: &'a [(&'a str, NamedValues<'a>)],
}

/// Round curves in the shape's own space. A ball moves along each line segment
/// with its radius changing linearly. This gives round ends and gap-free joints.
///
/// Use [`Scene::add_curves`](crate::Scene::add_curves) with the ordinary software
/// ray search. The experimental triangle hardware does not accept curves.
#[derive(Debug, Clone, Copy)]
pub struct Curves<'a> {
    /// The centerlines, one after the other.
    pub points: &'a [Vec3],
    /// Radius at each point. A tip can have zero radius.
    pub radii: &'a [f32],
    /// Number of points in each curve, at least two.
    pub counts: &'a [u32],
    /// Constant values and values at points, interpolated along the centerline.
    pub named: &'a [(&'a str, NamedValues<'a>)],
}

impl Curves<'_> {
    pub(super) fn check(&self) -> Result<(), SceneError> {
        if self.counts.is_empty() || self.counts.iter().any(|&n| n < 2) {
            return Err(SceneError::OutOfRange {
                what: "the number of points",
                allowed: "at least two on each of one or more curves",
            });
        }
        let count = self
            .counts
            .iter()
            .try_fold(0usize, |n, &length| n.checked_add(length as usize));
        let count = count
            .filter(|&n| n <= i32::MAX as usize)
            .ok_or(SceneError::TooMany("fewer curve points"))?;
        for (what, found) in [
            ("curve points", self.points.len()),
            ("curve radii", self.radii.len()),
        ] {
            if count != found {
                return Err(SceneError::WrongCount {
                    what: what.into(),
                    expected: count,
                    found,
                });
            }
        }
        check_numbers("the curve points", bytemuck::cast_slice(self.points))?;
        check_numbers("the curve radii", self.radii)?;
        if self.radii.iter().any(|&r| r < 0.0) {
            return Err(SceneError::OutOfRange {
                what: "a curve radius",
                allowed: "zero or more",
            });
        }
        for &(name, values) in self.named {
            let expected = match values.spread() {
                1 => 1,
                3 => count,
                _ => {
                    return Err(SceneError::OutOfRange {
                        what: "a value on curves",
                        allowed: "constant or given at their points",
                    });
                }
            };
            let found = values.numbers().len() / values.width();
            if expected != found {
                return Err(SceneError::WrongCount {
                    what: name.to_owned().into(),
                    expected,
                    found,
                });
            }
            check_numbers(name, values.numbers())?;
        }
        Ok(())
    }
}

/// Values on a shape, and how they are spread over it.
#[derive(Debug, Clone, Copy)]
pub enum Values<'a, T> {
    /// The same everywhere.
    Everywhere(T),
    /// One for each triangle.
    Triangles(&'a [T]),
    /// One for each point, blended in between.
    Points(&'a [T]),
    /// Three for each triangle, blended in between.
    Corners(&'a [T]),
}

impl<'a, T> Values<'a, T> {
    pub(super) fn as_slice(&'a self) -> &'a [T] {
        match self {
            Self::Everywhere(value) => std::slice::from_ref(value),
            Self::Triangles(values) | Self::Points(values) | Self::Corners(values) => values,
        }
    }

    /// The value at a corner of a triangle.
    pub(super) fn at(&self, triangle: usize, corner: usize, triangles: &[[u32; 3]]) -> T
    where
        T: Copy,
    {
        match self {
            Self::Everywhere(value) => *value,
            Self::Triangles(values) => values[triangle],
            Self::Points(values) => values[triangles[triangle][corner] as usize],
            Self::Corners(values) => values[3 * triangle + corner],
        }
    }

    /// How `scene.wgsl` calls the spread.
    pub(super) fn spread(&self) -> u32 {
        match self {
            Self::Everywhere(_) => 1,
            Self::Triangles(_) => 2,
            Self::Points(_) => 3,
            Self::Corners(_) => 4,
        }
    }
}

/// Values that materials ask for by name, with one to four numbers each.
#[derive(Debug, Clone, Copy)]
pub enum NamedValues<'a> {
    One(Values<'a, f32>),
    Two(Values<'a, Vec2>),
    Three(Values<'a, Vec3>),
    Four(Values<'a, Vec4>),
}

impl NamedValues<'_> {
    pub(super) fn numbers(&self) -> &[f32] {
        match self {
            Self::One(values) => values.as_slice(),
            Self::Two(values) => bytemuck::cast_slice(values.as_slice()),
            Self::Three(values) => bytemuck::cast_slice(values.as_slice()),
            Self::Four(values) => bytemuck::cast_slice(values.as_slice()),
        }
    }

    /// How many numbers make one value.
    pub(super) fn width(&self) -> usize {
        match self {
            Self::One(_) => 1,
            Self::Two(_) => 2,
            Self::Three(_) => 3,
            Self::Four(_) => 4,
        }
    }

    pub(super) fn spread(&self) -> u32 {
        match self {
            Self::One(values) => values.spread(),
            Self::Two(values) => values.spread(),
            Self::Three(values) => values.spread(),
            Self::Four(values) => values.spread(),
        }
    }
}

impl Shape<'_> {
    /// The graphics card trusts what it is given, so mistakes have to be found here.
    pub(super) fn check(&self) -> Result<(), SceneError> {
        if self.triangles.is_empty() {
            return Err(SceneError::Empty);
        }
        let points = self.points.len();
        let names_a_missing_point =
            |t: &[u32; 3]| t.iter().any(|&corner| corner as usize >= points);
        if let Some(triangle) = self.triangles.iter().position(names_a_missing_point) {
            return Err(SceneError::NoSuchPoint { triangle });
        }
        check_numbers("the points", bytemuck::cast_slice(self.points))?;
        if let Some(normals) = &self.normals {
            self.check_values("normals", normals)?;
        }
        for (name, values) in self.named {
            let found = values.numbers().len() / values.width();
            self.check_count(name, values.spread(), found)?;
            check_numbers(name, values.numbers())?;
        }
        Ok(())
    }

    pub(super) fn check_values<T: NoUninit>(
        &self,
        what: &str,
        values: &Values<T>,
    ) -> Result<(), SceneError> {
        let found = values.as_slice();
        self.check_count(what, values.spread(), found.len())?;
        check_numbers(what, bytemuck::cast_slice(found))
    }

    fn check_count(&self, what: &str, spread: u32, found: usize) -> Result<(), SceneError> {
        let expected = match spread {
            1 => 1,
            2 => self.triangles.len(),
            3 => self.points.len(),
            _ => 3 * self.triangles.len(),
        };
        if found == expected {
            return Ok(());
        }
        Err(SceneError::WrongCount {
            what: Cow::Owned(what.into()),
            expected,
            found,
        })
    }
}

fn check_numbers(what: &str, numbers: &[f32]) -> Result<(), SceneError> {
    if all_fit(numbers.iter().map(|&number| number.into())) {
        return Ok(());
    }
    let what = Cow::Owned(what.into());
    Err(SceneError::NotFinite { what })
}

#[cfg(test)]
mod tests {
    use super::*;

    const POINTS: [Vec3; 3] = [Vec3::ZERO, Vec3::X, Vec3::Y];

    fn triangle<'a>() -> Shape<'a> {
        Shape {
            points: &POINTS,
            triangles: &[[0, 1, 2]],
            normals: None,
            named: &[],
        }
    }

    #[test]
    fn curve_counts_radii_and_attribute_lengths_are_checked_before_upload() {
        let strand = Curves {
            points: &POINTS,
            counts: &[3],
            radii: &[0.2, 0.1, 0.],
            named: &[],
        };
        assert_eq!(strand.check(), Ok(()));
        for counts in [&[][..], &[1, 2], &[4], &[2], &[u32::MAX]] {
            assert!(Curves { counts, ..strand }.check().is_err());
        }
        for radii in [
            &[0., 0.][..],
            &[0., -1., 1.],
            &[0., f32::NAN, 1.],
            &[1., 1., f32::INFINITY],
        ] {
            assert!(Curves { radii, ..strand }.check().is_err());
        }
        let values = |v| {
            Curves {
                named: &[("color", NamedValues::Three(v))],
                ..strand
            }
            .check()
        };
        assert_eq!(values(Values::Points(&POINTS)), Ok(()));
        assert!(values(Values::Points(&POINTS[..2])).is_err());
        assert!(values(Values::Triangles(&POINTS)).is_err());
        assert!(values(Values::Corners(&POINTS)).is_err());
    }

    #[test]
    fn mistakes_are_named() {
        assert_eq!(triangle().check(), Ok(()));

        let mut shape = triangle();
        shape.triangles = &[];
        assert_eq!(shape.check(), Err(SceneError::Empty));

        shape = triangle();
        shape.triangles = &[[0, 1, 2], [0, 1, 3]];
        assert_eq!(shape.check(), Err(SceneError::NoSuchPoint { triangle: 1 }));

        shape = triangle();
        shape.normals = Some(Values::Corners(&[Vec3::Z; 4]));
        let wrong = SceneError::WrongCount {
            what: "normals".into(),
            expected: 3,
            found: 4,
        };
        assert_eq!(shape.check(), Err(wrong));

        for wrong in [f32::NAN, f32::INFINITY, -1e13] {
            let points = [Vec3::ZERO, Vec3::X, wrong * Vec3::Y];
            shape = triangle();
            shape.points = &points;
            let what = "the points".into();
            assert_eq!(shape.check(), Err(SceneError::NotFinite { what }));

            let place = NamedValues::Two(Values::Everywhere(Vec2::new(0.0, wrong)));
            let named = [("place", place)];
            shape = triangle();
            shape.named = &named;
            let what = "place".into();
            assert_eq!(shape.check(), Err(SceneError::NotFinite { what }));
        }

        let named = [("place", NamedValues::Two(Values::Points(&[Vec2::ONE; 2])))];
        shape = triangle();
        shape.named = &named;
        let wrong = SceneError::WrongCount {
            what: "place".into(),
            expected: 3,
            found: 2,
        };
        assert_eq!(shape.check(), Err(wrong));
    }
}
