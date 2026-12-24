//! Turns a mesh as USD describes it, with faces of any size, into triangles.

use bytemuck::Pod;
use glam::{Vec2, Vec3, Vec4};

use crate::bridge;
use crate::polygon;
use crate::scene::{NamedValues, Values};

/// The faces of a mesh, cut into triangles.
#[derive(Debug, PartialEq)]
pub struct Cut {
    /// Three points each, counter-clockwise when seen from outside.
    pub triangles: Vec<[u32; 3]>,
    /// For each triangle, the places of its corners in the mesh's list of corners.
    corners: Vec<[u32; 3]>,
    /// For each triangle, the face it was cut from.
    pub faces: Vec<u32>,
    mesh_points: usize,
    mesh_corners: usize,
    mesh_faces: usize,
}

impl Cut {
    /// Cuts every face that is not a hole. Says what is wrong when the mesh contradicts
    /// itself.
    pub fn new(mesh: &bridge::Mesh, points: &[Vec3]) -> Result<Self, String> {
        let mut cut = Self {
            triangles: Vec::new(),
            corners: Vec::new(),
            faces: Vec::new(),
            mesh_points: points.len(),
            mesh_corners: mesh.corners.len(),
            mesh_faces: mesh.counts.len(),
        };
        let corners: i64 = mesh.counts.iter().map(|&count| i64::from(count)).sum();
        if corners != mesh.corners.len() as i64 || mesh.counts.iter().any(|&count| count < 0) {
            return Err(format!(
                "Its faces need {corners} corners, but it has {}.",
                cut.mesh_corners
            ));
        }
        if let Some(corner) = mesh
            .corners
            .iter()
            .find(|&&corner| points.get(corner as usize).is_none())
        {
            return Err(format!(
                "It uses the point {corner}, but has only {}.",
                cut.mesh_points
            ));
        }
        if points.iter().any(|point| !point.is_finite()) {
            return Err("Some of its points are not numbers.".to_owned());
        }
        let mut is_hole = vec![false; mesh.counts.len()];
        for &hole in &mesh.holes {
            match is_hole.get_mut(hole as usize) {
                Some(face) => *face = true,
                None => {
                    return Err(format!(
                        "Its face {hole} is a hole, but it has only {}.",
                        cut.mesh_faces
                    ));
                }
            }
        }

        let most = mesh
            .counts
            .iter()
            .map(|&count| (count as usize).saturating_sub(2))
            .sum();
        cut.triangles.reserve(most);
        cut.corners.reserve(most);
        cut.faces.reserve(most);
        let (mut polygon, mut pieces) = (Vec::new(), Vec::new());
        let mut first = 0;
        for (face, &count) in mesh.counts.iter().enumerate() {
            let corners = &mesh.corners[first..first + count as usize];
            // Two corners make a line, which has no surface.
            if count >= 3 && !is_hole[face] {
                polygon.clear();
                polygon.extend(corners.iter().map(|&corner| points[corner as usize]));
                polygon::cut(&polygon, &mut pieces);
                for &[a, b, c] in &pieces {
                    let triangle = if mesh.left_handed {
                        [a, c, b]
                    } else {
                        [a, b, c]
                    };
                    cut.triangles
                        .push(triangle.map(|corner| corners[corner] as u32));
                    cut.corners
                        .push(triangle.map(|corner| (first + corner) as u32));
                    cut.faces.push(face as u32);
                }
            }
            first += corners.len();
        }
        Ok(cut)
    }

    /// Hands on to the triangles what the file gives to faces, points or corners. `None`
    /// when it gives nothing. `name` is what the values are, for the message when they do
    /// not fit.
    pub fn spread(
        &self,
        name: &str,
        given: &bridge::Values,
    ) -> Result<Option<NamedValues>, String> {
        if given.spread.is_empty() {
            return Ok(None);
        }
        Ok(Some(match given.width {
            1 => NamedValues::One(self.spread_as::<f32>(name, given)?),
            2 => NamedValues::Two(self.spread_as::<Vec2>(name, given)?),
            3 => NamedValues::Three(self.spread_as::<Vec3>(name, given)?),
            _ => {
                // These want to lie in memory in a way that numbers in a list need not.
                let numbers = given.numbers.as_chunks().0.iter().copied();
                let numbers: Vec<_> = numbers.map(Vec4::from_array).collect();
                NamedValues::Four(self.spread_values(name, &numbers, given)?)
            }
        }))
    }

    fn spread_as<T: Pod>(&self, name: &str, given: &bridge::Values) -> Result<Values<T>, String> {
        self.spread_values(name, bytemuck::cast_slice(&given.numbers), given)
    }

    fn spread_values<T: Copy>(
        &self,
        name: &str,
        values: &[T],
        given: &bridge::Values,
    ) -> Result<Values<T>, String> {
        let expected = match given.spread.as_str() {
            "constant" => 1,
            "uniform" => self.mesh_faces,
            // These two only differ on smoothed surfaces.
            "varying" | "vertex" => self.mesh_points,
            "faceVarying" => self.mesh_corners,
            other => {
                return Err(format!(
                    "Its {name} are spread in an unknown way, `{other}`. They are not used."
                ));
            }
        };
        if values.len() != expected {
            return Err(format!(
                "It has {} {name}, but needs {expected}. They are not used.",
                values.len()
            ));
        }
        let value = |index: u32| values[index as usize];
        Ok(match given.spread.as_str() {
            "constant" => Values::Everywhere(values[0]),
            "uniform" => Values::Triangles(self.faces.iter().map(|&face| value(face)).collect()),
            "faceVarying" => Values::Corners(
                self.corners
                    .iter()
                    .map(|corners| corners.map(value))
                    .collect(),
            ),
            _ => Values::Points(values.to_vec()),
        })
    }
}

#[cfg(test)]
mod tests {
    use glam::{vec2, vec3, vec4};

    use super::*;

    const POINTS: [Vec3; 5] = [
        Vec3::ZERO,
        Vec3::X,
        vec3(1.0, 1.0, 0.0),
        Vec3::Y,
        vec3(2.0, 0.5, 0.0),
    ];

    /// A square and, on its right, a triangle.
    fn mesh() -> bridge::Mesh {
        bridge::Mesh {
            counts: vec![4, 3],
            corners: vec![0, 1, 2, 3, 1, 4, 2],
            ..Default::default()
        }
    }

    fn left_handed() -> bridge::Mesh {
        bridge::Mesh {
            left_handed: true,
            ..mesh()
        }
    }

    fn cut(mesh: &bridge::Mesh) -> Cut {
        Cut::new(mesh, &POINTS).unwrap()
    }

    /// Told apart by their first number.
    fn v(number: f32) -> Vec3 {
        vec3(number, 0.0, 0.0)
    }

    fn given(width: usize, spread: &str, numbers: Vec<f32>) -> bridge::Values {
        bridge::Values {
            numbers,
            width,
            spread: spread.into(),
            color_space: String::new(),
        }
    }

    fn spread(cut: &Cut, spread: &str, values: &[f32]) -> Result<Option<Values<Vec3>>, String> {
        let numbers = values.iter().flat_map(|&value| v(value).to_array());
        let found = cut.spread("colors", &given(3, spread, numbers.collect()))?;
        Ok(found.map(|found| match found {
            NamedValues::Three(values) => values,
            other => panic!("three numbers went in, but {other:?} came out"),
        }))
    }

    #[test]
    fn triangles_keep_the_winding() {
        assert_eq!(cut(&mesh()).triangles, [[0, 1, 2], [0, 2, 3], [1, 4, 2]]);
        assert_eq!(
            cut(&left_handed()).triangles,
            [[0, 2, 1], [0, 3, 2], [1, 2, 4]]
        );
    }

    #[test]
    fn values_follow_their_face_point_or_corner() {
        let cut_mesh = cut(&mesh());
        let check = |word, given: &[f32], expected| {
            assert_eq!(spread(&cut_mesh, word, given), Ok(expected), "{word}")
        };
        check("", &[], None);
        check("constant", &[7.0], Some(Values::Everywhere(v(7.0))));
        check(
            "uniform",
            &[7.0, 8.0],
            Some(Values::Triangles(vec![v(7.0), v(7.0), v(8.0)])),
        );
        let points = [0.0, 1.0, 2.0, 3.0, 4.0];
        check(
            "varying",
            &points,
            Some(Values::Points(points.map(v).to_vec())),
        );
        check(
            "vertex",
            &points,
            Some(Values::Points(points.map(v).to_vec())),
        );
        let corners = [10.0, 11.0, 12.0, 13.0, 20.0, 21.0, 22.0];
        let expected = [[10.0, 11.0, 12.0], [10.0, 12.0, 13.0], [20.0, 21.0, 22.0]];
        check(
            "faceVarying",
            &corners,
            Some(Values::Corners(expected.map(|t| t.map(v)).to_vec())),
        );

        // A triangle that is turned around takes the values at its corners along.
        let expected = [[10.0, 12.0, 11.0], [10.0, 13.0, 12.0], [20.0, 22.0, 21.0]];
        let turned = spread(&cut(&left_handed()), "faceVarying", &corners);
        assert_eq!(
            turned,
            Ok(Some(Values::Corners(expected.map(|t| t.map(v)).to_vec())))
        );
    }

    #[test]
    fn values_have_any_width() {
        let cut = cut(&mesh());
        let spread = |width, numbers: &[f32]| {
            let given = given(width, "uniform", numbers.to_vec());
            cut.spread("values", &given).unwrap().unwrap()
        };
        assert_eq!(
            spread(1, &[7.0, 8.0]),
            NamedValues::One(Values::Triangles(vec![7.0, 7.0, 8.0]))
        );
        let [a, b] = [vec2(1.0, 2.0), vec2(3.0, 4.0)];
        assert_eq!(
            spread(2, &[1.0, 2.0, 3.0, 4.0]),
            NamedValues::Two(Values::Triangles(vec![a, a, b]))
        );
        let [a, b] = [vec4(1.0, 2.0, 3.0, 4.0), vec4(5.0, 6.0, 7.0, 8.0)];
        assert_eq!(
            spread(4, &[1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0, 8.0]),
            NamedValues::Four(Values::Triangles(vec![a, a, b]))
        );
    }

    #[test]
    fn values_that_do_not_fit_are_named() {
        let cut = cut(&mesh());
        let wrong = |word, values: &[f32]| spread(&cut, word, values).unwrap_err();
        assert_eq!(
            wrong("vertex", &[1.0, 2.0]),
            "It has 2 colors, but needs 5. They are not used."
        );
        assert_eq!(
            wrong("sideways", &[1.0]),
            "Its colors are spread in an unknown way, `sideways`. They are not used."
        );
    }

    #[test]
    fn holes_and_lines_are_left_out() {
        let mut mesh = mesh();
        mesh.holes = vec![0];
        assert_eq!(cut(&mesh).triangles, [[1, 4, 2]]);
        assert_eq!(
            spread(&cut(&mesh), "uniform", &[7.0, 8.0]),
            Ok(Some(Values::Triangles(vec![v(8.0)])))
        );
        let line = bridge::Mesh {
            counts: vec![2, 3],
            corners: vec![0, 1, 1, 4, 2],
            ..Default::default()
        };
        assert_eq!(cut(&line).triangles, [[1, 4, 2]]);
    }

    #[test]
    fn meshes_that_contradict_themselves_are_refused() {
        let broken = |change: fn(&mut bridge::Mesh)| {
            let mut mesh = mesh();
            change(&mut mesh);
            Cut::new(&mesh, &POINTS).unwrap_err()
        };
        assert_eq!(
            broken(|mesh| mesh.counts[0] = 5),
            "Its faces need 8 corners, but it has 7."
        );
        assert_eq!(
            broken(|mesh| mesh.corners[0] = 5),
            "It uses the point 5, but has only 5."
        );
        assert_eq!(
            broken(|mesh| mesh.corners[0] = -1),
            "It uses the point -1, but has only 5."
        );
        assert_eq!(
            broken(|mesh| mesh.holes = vec![2]),
            "Its face 2 is a hole, but it has only 2."
        );
    }
}
