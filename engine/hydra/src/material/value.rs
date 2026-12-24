//! What goes from one node of a network to another.

use std::sync::Arc;

use glam::Vec4;

use super::wiring::Numbers;

/// What MaterialX calls a type.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Boolean,
    Integer,
    Float,
    Color3,
    Color4,
    Vector2,
    Vector3,
    Vector4,
    Matrix33,
    Matrix44,
    Text,
    File,
    /// Several results, each with a name and a type of its own.
    Several,
    Surface,
    /// Layers of a surface, lights, and everything else that is no value.
    Other,
}

impl Kind {
    pub fn named(name: &str) -> Self {
        match name {
            "boolean" => Self::Boolean,
            "integer" => Self::Integer,
            "float" => Self::Float,
            "color3" => Self::Color3,
            "color4" => Self::Color4,
            "vector2" => Self::Vector2,
            "vector3" => Self::Vector3,
            "vector4" => Self::Vector4,
            "matrix33" => Self::Matrix33,
            "matrix44" => Self::Matrix44,
            "string" => Self::Text,
            "filename" => Self::File,
            "multioutput" => Self::Several,
            "surfaceshader" => Self::Surface,
            _ => Self::Other,
        }
    }

    /// How many numbers it has, for those that are one to four numbers.
    pub fn count(self) -> Option<usize> {
        match self {
            Self::Boolean | Self::Integer | Self::Float => Some(1),
            Self::Vector2 => Some(2),
            Self::Color3 | Self::Vector3 => Some(3),
            Self::Color4 | Self::Vector4 => Some(4),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    /// Numbers, colors, directions, places, and yes or no as 1 or 0.
    Numbers(Numbers),
    Text(Arc<str>),
    File(File),
    Matrix(Matrix),
}

/// A picture that a file names.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct File {
    /// Where it was found, or what the file says when it was not.
    pub path: Arc<str>,
    pub is_found: bool,
    /// What its numbers mean. Empty when nobody says so.
    pub color_space: Arc<str>,
}

/// Four rows. A vector with a 1 behind it is multiplied from the left, as in USD and
/// MaterialX, so the last row is where the origin goes.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Matrix(pub [Numbers; 4]);

impl Matrix {
    pub fn known(rows: [Vec4; 4]) -> Self {
        Self(rows.map(|row| Numbers::new(&row.to_array())))
    }

    pub fn as_known(&self) -> Option<[Vec4; 4]> {
        let [a, b, c, d] = self.0.map(Numbers::as_known);
        Some([a?, b?, c?, d?])
    }

    /// From nine or sixteen numbers, row by row.
    fn from_numbers(numbers: &[f32]) -> Option<Self> {
        let size = match numbers.len() {
            9 => 3,
            16 => 4,
            _ => return None,
        };
        let mut rows = [Vec4::X, Vec4::Y, Vec4::Z, Vec4::W];
        for (row, numbers) in rows.iter_mut().zip(numbers.chunks(size)) {
            for (i, &number) in numbers.iter().enumerate() {
                row[i] = number;
            }
        }
        Some(Self::known(rows))
    }
}

impl Value {
    pub fn number(number: f32) -> Self {
        Self::Numbers(Numbers::one(number))
    }

    /// From however many numbers a file has for something of this kind. `None` when they
    /// do not fit.
    pub fn from_numbers(kind: Kind, numbers: &[f32]) -> Option<Self> {
        if matches!(kind, Kind::Matrix33 | Kind::Matrix44) {
            return Matrix::from_numbers(numbers).map(Self::Matrix);
        }
        let fits = kind.count()? == numbers.len();
        fits.then(|| Self::Numbers(Numbers::new(numbers)))
    }

    /// From the way MaterialX writes it. `None` when it cannot be read.
    pub fn parse(kind: Kind, text: &str) -> Option<Self> {
        match kind {
            Kind::Text => return Some(Self::Text(text.into())),
            Kind::File => {
                return Some(Self::File(File {
                    path: text.into(),
                    is_found: false,
                    color_space: "".into(),
                }));
            }
            Kind::Boolean => return Some(Self::number(f32::from(text.trim() == "true"))),
            _ => {}
        }
        let numbers: Result<Vec<f32>, _> = text.split(',').map(|n| n.trim().parse()).collect();
        Self::from_numbers(kind, &numbers.ok()?)
    }

    /// What MaterialX has where nothing is given.
    pub fn zero(kind: Kind) -> Option<Self> {
        const ZEROS: [f32; 4] = [0.0; 4];
        match kind {
            Kind::Matrix33 | Kind::Matrix44 => {
                let rows = [Vec4::X, Vec4::Y, Vec4::Z, Vec4::W];
                Some(Self::Matrix(Matrix::known(rows)))
            }
            Kind::Text | Kind::File => Self::parse(kind, ""),
            _ => Self::from_numbers(kind, &ZEROS[..kind.count()?]),
        }
    }
}

#[cfg(test)]
mod tests {
    use glam::vec4;

    use super::*;

    #[test]
    fn values_are_read_as_materialx_writes_them() {
        let numbers = |numbers: &[f32]| Some(Value::Numbers(Numbers::new(numbers)));
        assert_eq!(Value::parse(Kind::Float, "0.5"), numbers(&[0.5]));
        assert_eq!(Value::parse(Kind::Integer, "-3"), numbers(&[-3.0]));
        assert_eq!(Value::parse(Kind::Boolean, "true"), numbers(&[1.0]));
        assert_eq!(Value::parse(Kind::Vector2, "1, 2"), numbers(&[1.0, 2.0]));
        assert_eq!(
            Value::parse(Kind::Color3, "1,.5,1e-3"),
            numbers(&[1.0, 0.5, 1e-3])
        );
        assert_eq!(Value::parse(Kind::Color3, "1, 2"), None);
        assert_eq!(Value::parse(Kind::Float, "red"), None);
        assert_eq!(
            Value::parse(Kind::Text, "uv"),
            Some(Value::Text("uv".into()))
        );
    }

    #[test]
    fn matrices_have_the_origin_in_their_last_row() {
        let Some(Value::Matrix(matrix)) = Value::parse(Kind::Matrix33, "1,2,3, 4,5,6, 7,8,9")
        else {
            panic!("it is a matrix");
        };
        let expected = [
            vec4(1.0, 2.0, 3.0, 0.0),
            vec4(4.0, 5.0, 6.0, 0.0),
            vec4(7.0, 8.0, 9.0, 0.0),
            Vec4::W,
        ];
        assert_eq!(matrix.as_known(), Some(expected));
    }
}
