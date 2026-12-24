use glam::Vec3;

use crate::SceneError;

/// A shape made of triangles, in its own space.
#[derive(Debug, Clone, Copy)]
pub struct Shape<'a> {
    pub points: &'a [Vec3],
    /// Three points each. Seen from outside they run counterclockwise.
    pub triangles: &'a [[u32; 3]],
    /// Normals that make flat triangles look like a smooth surface. They need not have
    /// length one.
    pub normals: Option<Values<'a>>,
    /// The shape's own color, for materials that ask for it.
    pub colors: Option<Values<'a>>,
}

/// Values on a shape, and how they are spread over it.
#[derive(Debug, Clone, Copy)]
pub enum Values<'a> {
    /// The same everywhere.
    Everywhere(Vec3),
    /// One for each triangle.
    Triangles(&'a [Vec3]),
    /// One for each point, blended in between.
    Points(&'a [Vec3]),
    /// Three for each triangle, blended in between.
    Corners(&'a [Vec3]),
}

impl<'a> Values<'a> {
    pub(super) fn as_slice(&'a self) -> &'a [Vec3] {
        match self {
            Self::Everywhere(value) => std::slice::from_ref(value),
            Self::Triangles(values) | Self::Points(values) | Self::Corners(values) => values,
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
        check_finite("the points", self.points)?;
        for (what, values) in [("normals", self.normals), ("colors", self.colors)] {
            let Some(values) = values else { continue };
            let expected = match values {
                Values::Everywhere(_) => 1,
                Values::Triangles(_) => self.triangles.len(),
                Values::Points(_) => points,
                Values::Corners(_) => 3 * self.triangles.len(),
            };
            let found = values.as_slice().len();
            if found != expected {
                return Err(SceneError::WrongCount {
                    what,
                    expected,
                    found,
                });
            }
            check_finite(what, values.as_slice())?;
        }
        Ok(())
    }
}

fn check_finite(what: &'static str, values: &[Vec3]) -> Result<(), SceneError> {
    if values.iter().all(|v| v.is_finite()) {
        Ok(())
    } else {
        Err(SceneError::NotANumber { what })
    }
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
            colors: None,
        }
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
            what: "normals",
            expected: 3,
            found: 4,
        };
        assert_eq!(shape.check(), Err(wrong));

        shape = triangle();
        shape.colors = Some(Values::Everywhere(Vec3::NAN));
        assert_eq!(
            shape.check(),
            Err(SceneError::NotANumber { what: "colors" })
        );
    }
}
