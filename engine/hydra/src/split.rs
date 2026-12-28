//! Takes a shape apart, so that each piece can have a material of its own.

use crate::scene::{NamedValues, Shape, Values};

/// Hands out pieces of a shape. What lies on the whole shape, such as its normals, stays as
/// it is, so that no seam shows where the pieces meet.
pub struct Split<'a> {
    shape: &'a Shape,
    /// Where the points of the whole shape are in the piece. Most are nowhere.
    places: Vec<u32>,
}

const NOWHERE: u32 = u32::MAX;

impl<'a> Split<'a> {
    pub fn new(shape: &'a Shape) -> Self {
        Self {
            shape,
            places: vec![NOWHERE; shape.points.len()],
        }
    }

    /// The piece made of these triangles, with only the points that they use and only the
    /// values that it `wants`.
    ///
    /// The points stay in their order. So each of them always has the same number, also when the
    /// shape bends and a face is cut into other triangles.
    pub fn piece(&mut self, triangles: &[u32], wants: impl Fn(&str) -> bool) -> Shape {
        let corners = |&triangle: &u32| self.shape.triangles[triangle as usize];
        let mut points = Vec::new();
        for point in triangles.iter().flat_map(corners) {
            let place = &mut self.places[point as usize];
            if *place == NOWHERE {
                *place = 0;
                points.push(point);
            }
        }
        points.sort_unstable();
        for (place, &point) in (0..).zip(&points) {
            self.places[point as usize] = place;
        }
        let places = |triangle| corners(triangle).map(|point| self.places[point as usize]);
        let piece_triangles = triangles.iter().map(places).collect();
        for &point in &points {
            self.places[point as usize] = NOWHERE;
        }

        let chosen = Chosen {
            points: &points,
            triangles,
        };
        let named = self.shape.named.iter().filter(|(name, _)| wants(name));
        Shape {
            curves: None,
            points: pick(&self.shape.points, &points),
            triangles: piece_triangles,
            normals: self.shape.normals.as_ref().map(|values| chosen.of(values)),
            named: named
                .map(|(name, values)| {
                    let values = match values {
                        NamedValues::One(values) => NamedValues::One(chosen.of(values)),
                        NamedValues::Two(values) => NamedValues::Two(chosen.of(values)),
                        NamedValues::Three(values) => NamedValues::Three(chosen.of(values)),
                        NamedValues::Four(values) => NamedValues::Four(chosen.of(values)),
                    };
                    (name.clone(), values)
                })
                .collect(),
        }
    }
}

/// What a piece takes from the whole.
struct Chosen<'a> {
    points: &'a [u32],
    triangles: &'a [u32],
}

impl Chosen<'_> {
    fn of<T: Copy>(&self, values: &Values<T>) -> Values<T> {
        match values {
            Values::Everywhere(value) => Values::Everywhere(*value),
            Values::Triangles(values) => Values::Triangles(pick(values, self.triangles)),
            Values::Points(values) => Values::Points(pick(values, self.points)),
            Values::Corners(values) => Values::Corners(pick(values, self.triangles)),
        }
    }
}

fn pick<T: Copy>(values: &[T], places: &[u32]) -> Vec<T> {
    places.iter().map(|&place| values[place as usize]).collect()
}

#[cfg(test)]
mod tests {
    use glam::{Vec2, Vec3, vec2, vec3};

    use super::*;

    #[test]
    fn pieces_keep_what_lies_on_them() {
        let points: Vec<Vec3> = (0..5).map(|x| vec3(x as f32, 0.0, 0.0)).collect();
        let places: Vec<Vec2> = (0..5).map(|x| vec2(x as f32, 7.0)).collect();
        let shape = Shape {
            curves: None,
            points: points.clone(),
            triangles: vec![[0, 1, 2], [2, 1, 3], [3, 1, 4]],
            normals: Some(Values::Triangles(vec![Vec3::X, Vec3::Y, Vec3::Z])),
            named: vec![
                (
                    "st".into(),
                    NamedValues::Two(Values::Points(places.clone())),
                ),
                ("dirt".into(), NamedValues::One(Values::Everywhere(0.5))),
                (
                    "wear".into(),
                    NamedValues::One(Values::Corners(vec![[1.0; 3], [2.0; 3], [3.0; 3]])),
                ),
            ],
        };
        let mut split = Split::new(&shape);
        let ends = split.piece(&[0, 2], |name| name != "dirt");
        assert_eq!(
            ends,
            Shape {
                curves: None,
                points: [0, 1, 2, 3, 4].map(|point| points[point]).to_vec(),
                triangles: vec![[0, 1, 2], [3, 1, 4]],
                normals: Some(Values::Triangles(vec![Vec3::X, Vec3::Z])),
                named: vec![
                    (
                        "st".into(),
                        NamedValues::Two(Values::Points(places.clone()))
                    ),
                    (
                        "wear".into(),
                        NamedValues::One(Values::Corners(vec![[1.0; 3], [3.0; 3]])),
                    ),
                ],
            }
        );
        // The points of the piece before are forgotten.
        let middle = split.piece(&[1], |name| name != "wear");
        assert_eq!(
            middle,
            Shape {
                curves: None,
                points: [1, 2, 3].map(|point| points[point]).to_vec(),
                triangles: vec![[1, 0, 2]],
                normals: Some(Values::Triangles(vec![Vec3::Y])),
                named: vec![
                    (
                        "st".into(),
                        NamedValues::Two(Values::Points([1, 2, 3].map(|p| places[p]).to_vec())),
                    ),
                    ("dirt".into(), NamedValues::One(Values::Everywhere(0.5))),
                ],
            }
        );
    }
}
