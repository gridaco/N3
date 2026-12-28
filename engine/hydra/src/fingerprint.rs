//! Tells whether two things are the same without keeping both.

use crate::bridge;
use crate::scene::{NamedValues, Shape, Values};

/// Two numbers that only equal things share. By chance, others would do so once in more
/// things than all computers can hold.
pub type Print = [u64; 2];

/// The fingerprint of everything that was added, in this order.
pub struct Fingerprint(Print);

impl Fingerprint {
    pub fn new() -> Self {
        Self([0, 1])
    }

    /// The `kind` tells apart what has the same bytes but means something else.
    pub fn add(&mut self, kind: u64, bytes: &[u8]) {
        let head = [kind, bytes.len() as u64];
        self.0 = bridge::fingerprint(bytemuck::bytes_of(&head), self.0);
        self.0 = bridge::fingerprint(bytes, self.0);
    }

    pub fn add_list<T: bytemuck::NoUninit>(&mut self, list: &[T]) {
        self.add(0, bytemuck::cast_slice(list));
    }

    pub fn finish(self) -> Print {
        self.0
    }

    fn add_values<T: bytemuck::NoUninit>(&mut self, values: &Values<T>) {
        match values {
            Values::Everywhere(value) => self.add(1, bytemuck::bytes_of(value)),
            Values::Triangles(values) => self.add(2, bytemuck::cast_slice(values)),
            Values::Points(values) => self.add(3, bytemuck::cast_slice(values)),
            Values::Corners(values) => self.add(4, bytemuck::cast_slice(values.as_flattened())),
        }
    }
}

pub fn of_shape(shape: &Shape) -> Print {
    let mut print = Fingerprint::new();
    print.add_list(&shape.points);
    print.add_list(&shape.triangles);
    if let Some(curves) = &shape.curves {
        print.add_list(&curves.counts);
        print.add_list(&curves.radii);
    }
    match &shape.normals {
        None => print.add(0, &[]),
        Some(normals) => print.add_values(normals),
    }
    for (name, values) in &shape.named {
        print.add(0, name.as_bytes());
        match values {
            NamedValues::One(values) => print.add_values(values),
            NamedValues::Two(values) => print.add_values(values),
            NamedValues::Three(values) => print.add_values(values),
            NamedValues::Four(values) => print.add_values(values),
        }
    }
    print.finish()
}

/// Checks that these are all different, in each of their two numbers.
#[cfg(test)]
pub fn assert_different(prints: &[Print]) {
    for half in [0, 1] {
        let mut halves: Vec<_> = prints.iter().map(|print| print[half]).collect();
        halves.sort_unstable();
        assert!(halves.windows(2).all(|pair| pair[0] != pair[1]));
    }
}

#[cfg(test)]
mod tests {
    use glam::{Vec3, Vec4};

    use super::*;

    #[test]
    fn different_shapes_have_different_fingerprints() {
        let shape = Shape {
            curves: None,
            points: vec![Vec3::ZERO, Vec3::X, Vec3::Y],
            triangles: vec![[0, 1, 2]],
            normals: None,
            named: Vec::new(),
        };
        let with = |change: &dyn Fn(&mut Shape)| {
            let mut shape = shape.clone();
            change(&mut shape);
            of_shape(&shape)
        };
        let named = |name: &str, values: NamedValues| {
            with(&|shape| shape.named.push((name.into(), values.clone())))
        };
        assert_eq!(of_shape(&shape), with(&|_| ()));
        let each = || vec![Vec3::Z; 3];
        assert_different(&[
            of_shape(&shape),
            with(&|shape| shape.points[1].x = 2.0),
            with(&|shape| shape.points.push(Vec3::Z)),
            with(&|shape| shape.triangles[0] = [0, 2, 1]),
            with(&|shape| shape.normals = Some(Values::Points(each()))),
            named("a", NamedValues::Three(Values::Points(each()))),
            named("b", NamedValues::Three(Values::Points(each()))),
            named("a", NamedValues::Three(Values::Triangles(each()))),
            named("a", NamedValues::Three(Values::Corners(vec![[Vec3::Z; 3]]))),
            named("a", NamedValues::Three(Values::Everywhere(Vec3::Z))),
            named("a", NamedValues::Four(Values::Everywhere(Vec4::Z))),
        ]);
    }
}
