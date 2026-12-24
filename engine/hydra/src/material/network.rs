//! A material's nodes as a USD file has them.

use std::sync::Arc;

use super::value::{File, Kind, Value};
use super::wiring::Numbers;

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Network {
    pub nodes: Vec<Node>,
    pub surface: Option<Link>,
    /// Moves the surface itself.
    pub displacement: Option<Link>,
    /// What light meets inside.
    pub volume: Option<Link>,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Node {
    /// What says what it does: `UsdPreviewSurface` or `ND_add_float`.
    pub identifier: String,
    pub inputs: Vec<(String, Given)>,
}

/// What a file gives to an input.
#[derive(Debug, Clone, PartialEq)]
pub enum Given {
    Numbers(Vec<f32>),
    Text(Arc<str>),
    File(File),
    /// Whatever comes out of another node.
    Link(Link),
}

/// A node, by its place in the network, and one of its outputs.
#[derive(Debug, Clone, PartialEq)]
pub struct Link {
    pub node: usize,
    pub output: String,
}

impl Node {
    pub fn given(&self, name: &str) -> Option<&Given> {
        let mut inputs = self.inputs.iter();
        inputs
            .find(|(known, _)| known == name)
            .map(|(_, given)| given)
    }
}

/// Numbers from a file as something of this kind. Files are not always strict about types,
/// so whatever is there counts, and the rest is as in a color or a direction.
pub fn value_of(numbers: &[f32], kind: Kind) -> Option<Value> {
    if let Some(exact) = Value::from_numbers(kind, numbers) {
        return Some(exact);
    }
    let count = kind.count()?;
    let numbers = numbers.get(..count).unwrap_or(numbers);
    let made = match numbers {
        [] => return None,
        [one] => vec![*one; count],
        some => {
            let mut four = [0.0, 0.0, 0.0, 1.0];
            four[..some.len()].copy_from_slice(some);
            four[..count].to_vec()
        }
    };
    Some(Value::Numbers(Numbers::new(&made)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_fit_what_they_are_for() {
        let check = |numbers: &[f32], kind, expected: &[f32]| {
            let expected = Value::Numbers(Numbers::new(expected));
            assert_eq!(value_of(numbers, kind), Some(expected));
        };
        check(&[1.0, 2.0, 3.0], Kind::Color3, &[1.0, 2.0, 3.0]);
        check(&[1.0, 2.0, 3.0], Kind::Float, &[1.0]);
        check(&[2.0], Kind::Vector3, &[2.0, 2.0, 2.0]);
        check(&[1.0, 2.0, 3.0], Kind::Color4, &[1.0, 2.0, 3.0, 1.0]);
        check(&[1.0, 2.0], Kind::Vector3, &[1.0, 2.0, 0.0]);
        assert_eq!(value_of(&[], Kind::Float), None);
        assert_eq!(value_of(&[1.0], Kind::Text), None);
    }
}
