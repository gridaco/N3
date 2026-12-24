use bevy_mikktspace::{Geometry, TangentSpace, generate_tangents};
use glam::{Vec2, Vec3, Vec4};

use super::shape::{Shape, Values};
use crate::SceneError;

/// Works out how a normal map lies on a shape. `places` are those where the shape reads the
/// map. Returns a tangent for each corner of each triangle, for [`Step::Bend`].
///
/// This follows the rules of [MikkTSpace], like most programs that make such maps. Any other
/// tangents would show the edges of the triangles.
///
/// [`Step::Bend`]: crate::Step::Bend
/// [MikkTSpace]: http://www.mikktspace.com
pub fn tangents(shape: &Shape, places: Values<Vec2>) -> Result<Vec<Vec4>, SceneError> {
    shape.check()?;
    shape.check_values("places on the map", &places)?;
    let mut mesh = Mesh {
        shape,
        places,
        tangents: vec![Vec4::ZERO; 3 * shape.triangles.len()],
    };
    generate_tangents(&mut mesh).expect("this library has no errors so far");
    Ok(mesh.tangents)
}

struct Mesh<'a> {
    shape: &'a Shape<'a>,
    places: Values<'a, Vec2>,
    tangents: Vec<Vec4>,
}

impl Mesh<'_> {
    fn point(&self, triangle: usize, corner: usize) -> Vec3 {
        self.shape.points[self.shape.triangles[triangle][corner] as usize]
    }
}

impl Geometry for Mesh<'_> {
    fn num_faces(&self) -> usize {
        self.shape.triangles.len()
    }

    fn num_vertices_of_face(&self, _: usize) -> usize {
        3
    }

    fn position(&self, triangle: usize, corner: usize) -> [f32; 3] {
        self.point(triangle, corner).to_array()
    }

    fn normal(&self, triangle: usize, corner: usize) -> [f32; 3] {
        let normal = match &self.shape.normals {
            Some(normals) => normals.at(triangle, corner, self.shape.triangles),
            None => {
                let [a, b, c] = [0, 1, 2].map(|corner| self.point(triangle, corner));
                (b - a).cross(c - a)
            }
        };
        normal.normalize_or_zero().to_array()
    }

    fn tex_coord(&self, triangle: usize, corner: usize) -> [f32; 2] {
        let place = self.places.at(triangle, corner, self.shape.triangles);
        place.to_array()
    }

    fn set_tangent(&mut self, found: Option<TangentSpace>, triangle: usize, corner: usize) {
        // Where the map has no direction, any will do.
        let tangent = found.unwrap_or_default().tangent_encoded();
        self.tangents[3 * triangle + corner] = Vec4::from_array(tangent);
    }
}

#[cfg(test)]
mod tests {
    use glam::{vec2, vec3};

    use super::*;

    /// A square on the ground, with a map that is turned by `turn` and mirrored if asked.
    fn square(turn: f32, mirrored: bool) -> Vec<Vec4> {
        let points = [
            vec2(0.0, 0.0),
            vec2(1.0, 0.0),
            vec2(1.0, 1.0),
            vec2(0.0, 1.0),
        ];
        let places = points.map(|p| {
            let p = Vec2::from_angle(turn).rotate(p);
            if mirrored { vec2(-p.x, p.y) } else { p }
        });
        let shape = Shape {
            points: &points.map(|p| vec3(p.x, 0.0, -p.y)),
            triangles: &[[0, 1, 2], [0, 2, 3]],
            normals: None,
            named: &[],
        };
        tangents(&shape, Values::Points(&places)).unwrap()
    }

    #[test]
    fn they_run_along_the_map() {
        for turn in [0.0, 0.7, 2.0, 4.0] {
            // The map was turned to the left, so its x axis runs to the right of ours.
            let right = Vec2::from_angle(-turn);
            let right = vec3(right.x, 0.0, -right.y);
            for tangent in square(turn, false) {
                assert!(
                    tangent.abs_diff_eq(right.extend(1.0), 1e-6),
                    "{tangent}, not {right}"
                );
            }
            for tangent in square(turn, true) {
                assert!(
                    tangent.abs_diff_eq((-right).extend(-1.0), 1e-6),
                    "{tangent}"
                );
            }
        }
    }

    /// Around a ball, tangents follow the circles of latitude and stand upright on the
    /// smooth normals, also where neighbors have their own copies of a point.
    #[test]
    fn they_are_smooth_on_a_ball() {
        let (around, rings) = (24, 12);
        let point = |right: usize, up: usize| {
            let place = vec2(right as f32 / around as f32, up as f32 / rings as f32);
            let (turn, height) = (
                std::f32::consts::TAU * place.x,
                std::f32::consts::PI * place.y,
            );
            let across = height.sin();
            let normal = vec3(across * turn.cos(), -height.cos(), -across * turn.sin());
            (normal, place, vec3(-turn.sin(), 0.0, -turn.cos()))
        };
        let mut corners = Vec::new();
        for up in 1..rings - 1 {
            for right in 0..around {
                let [a, b] = [point(right, up), point(right + 1, up)];
                let [d, c] = [point(right, up + 1), point(right + 1, up + 1)];
                corners.extend([a, b, c, a, c, d]);
            }
        }
        let points: Vec<Vec3> = corners.iter().map(|corner| corner.0).collect();
        let places: Vec<Vec2> = corners.iter().map(|corner| corner.1).collect();
        let triangles: Vec<[u32; 3]> = (0..points.len() as u32 / 3)
            .map(|i| [3 * i, 3 * i + 1, 3 * i + 2])
            .collect();
        let shape = Shape {
            points: &points,
            triangles: &triangles,
            normals: Some(Values::Points(&points)),
            named: &[],
        };
        let tangents = tangents(&shape, Values::Corners(&places)).unwrap();
        for ((normal, place, right), tangent) in corners.iter().zip(tangents) {
            let along = tangent.truncate();
            assert!(along.dot(*normal).abs() < 1e-5, "{along} on {normal}");
            // Next to the seam of the map, only triangles of one side count.
            let allowed = if place.x == 0.0 || place.x == 1.0 {
                0.14
            } else {
                0.01
            };
            assert!(
                along.abs_diff_eq(*right, allowed),
                "{place}: {along}, not {right}"
            );
            assert_eq!(tangent.w, 1.0);
        }
    }

    #[test]
    fn a_map_without_directions_is_no_problem() {
        let points = [Vec3::ZERO, Vec3::X, Vec3::Y];
        let shape = Shape {
            points: &points,
            triangles: &[[0, 1, 2], [0, 0, 1]],
            normals: None,
            named: &[],
        };
        for tangent in tangents(&shape, Values::Everywhere(Vec2::ONE)).unwrap() {
            assert!(tangent.truncate().is_normalized() && tangent.w.abs() == 1.0);
        }
        let wrong = SceneError::WrongCount {
            what: "places on the map".into(),
            expected: 3,
            found: 1,
        };
        assert_eq!(tangents(&shape, Values::Points(&[Vec2::ONE])), Err(wrong));
    }
}
