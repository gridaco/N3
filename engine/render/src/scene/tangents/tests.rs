use bevy_mikktspace::{Geometry, TangentSpace, generate_tangents};
use glam::{Quat, vec2, vec3};

use super::*;

/// Without knowing anything before.
fn tangents(shape: &Shape, places: Values<Vec2>) -> Result<Vec<Vec4>, SceneError> {
    Tangents::default().of(shape, places)
}

/// What the library makes of a shape that many programs use.
struct Library<'a> {
    triangles: &'a [[Corner; 3]],
    tangents: Vec<[Vec4; 3]>,
}

impl Geometry for Library<'_> {
    fn num_faces(&self) -> usize {
        self.triangles.len()
    }

    fn num_vertices_of_face(&self, _: usize) -> usize {
        3
    }

    fn position(&self, triangle: usize, corner: usize) -> [f32; 3] {
        self.triangles[triangle][corner].point.to_array()
    }

    fn normal(&self, triangle: usize, corner: usize) -> [f32; 3] {
        self.triangles[triangle][corner].normal.to_array()
    }

    fn tex_coord(&self, triangle: usize, corner: usize) -> [f32; 2] {
        self.triangles[triangle][corner].place.to_array()
    }

    fn set_tangent(&mut self, found: Option<TangentSpace>, triangle: usize, corner: usize) {
        let tangent = found.unwrap_or_default().tangent_encoded();
        self.tangents[triangle][corner] = Vec4::from_array(tangent);
    }
}

/// Checks that these are the tangents that the library finds, and says at how many corners.
///
/// It does the same as the program that everybody takes for the rule, apart from two mistakes of that
/// one. We have asked for it without them. They only matter at the very last triangle of a shape, and
/// for points that are not a number.
#[track_caller]
fn compare_with_the_library(shape: &Shape, places: &Values<Vec2>, found: &[Vec4]) -> usize {
    let triangles = corners_of(shape, places);
    let mut library = Library {
        triangles: &triangles,
        tangents: vec![[Vec4::ZERO; 3]; triangles.len()],
    };
    generate_tangents(&mut library).unwrap();
    let mut compared = 0;
    let right = library.tangents.as_flattened();
    for (corner, (ours, right)) in found.iter().zip(right).enumerate() {
        // The library also says something about triangles that nobody can see.
        if side(&triangles[corner / 3]) == Side::Gone {
            continue;
        }
        assert!(
            ours.abs_diff_eq(*right, 2e-4),
            "{corner}: {ours}, not {right}"
        );
        compared += 1;
    }
    compared
}

/// A bent sheet that has everything that can happen to a map: seams, mirrored parts, parts where it stands
/// still, edges that look sharp, triangles without an area, and three sheets that meet in a line.
struct Sheet {
    points: Vec<Vec3>,
    triangles: Vec<[u32; 3]>,
    normals: Vec<Vec3>,
    places: Vec<Vec2>,
}

impl Sheet {
    const SIDE: usize = 24;

    fn new() -> Self {
        let across = Self::SIDE + 1;
        let number =
            |sheet: usize, x: usize, y: usize| (sheet * across * across + y * across + x) as u32;
        let mut new = Self {
            points: vec![Vec3::ZERO; 3 * across * across],
            triangles: Vec::new(),
            normals: Vec::new(),
            places: Vec::new(),
        };
        for sheet in 0..3 {
            for y in 0..Self::SIDE {
                for x in 0..Self::SIDE {
                    // All sheets have their first row of points from the first one.
                    let point = |x: usize, y: usize| number(if y == 0 { 0 } else { sheet }, x, y);
                    let [a, b] = [point(x, y), point(x + 1, y)];
                    let [d, c] = [point(x, y + 1), point(x + 1, y + 1)];
                    new.triangles.extend([[a, b, c], [a, c, d]]);
                    let place = |right: usize, up: usize| {
                        let place = vec2((x + right) as f32, (y + up) as f32) / Self::SIDE as f32;
                        match (x / 8, y / 8) {
                            _ if (x / 2, y / 2) == (3, 3) => vec2(0.5, 0.5),
                            (1, _) => vec2(0.9 - place.x, place.y),
                            (2, 1) => Vec2::from_angle(1.0).rotate(place),
                            _ => place,
                        }
                    };
                    let [p, q, r, s] = [place(0, 0), place(1, 0), place(1, 1), place(0, 1)];
                    new.places.extend([p, q, r, p, r, s]);
                }
            }
        }
        // A triangle that is only a line.
        let [a, b] = [number(1, 3, 5), number(1, 4, 5)];
        new.triangles.push([a, b, a]);
        new.places.extend([Vec2::ZERO, Vec2::X, Vec2::Y]);
        new
    }

    /// Rolls it up, with some space between the sheets. Its normals follow, and there is a sharp edge.
    fn bend(&mut self, turn: f32, apart: f32) {
        let across = Self::SIDE + 1;
        let normal_and_point = |point: usize| {
            let (sheet, rest) = (point / (across * across), point % (across * across));
            let place = vec2((rest % across) as f32, (rest / across) as f32) / Self::SIDE as f32;
            let lift = Quat::from_rotation_x(apart * sheet as f32);
            let roll = Quat::from_rotation_x((0.2 + turn) * place.y + 0.3 * place.x);
            let point = vec3(place.x, 0.2 * (5.0 * place.x).sin(), 0.0);
            (
                lift * roll * Vec3::Y,
                lift * (point + roll * (place.y * Vec3::Z)),
            )
        };
        for (number, point) in self.points.iter_mut().enumerate() {
            *point = normal_and_point(number).1;
        }
        let corner = |corner: usize| {
            let [a, b, c] = self.triangles[corner / 3].map(|point| self.points[point as usize]);
            let is_sharp = (corner / 3 / 2 % Self::SIDE) == 11;
            if is_sharp {
                (b - a).cross(c - a)
            } else {
                normal_and_point(self.triangles[corner / 3][corner % 3] as usize).0
            }
        };
        self.normals = (0..3 * self.triangles.len()).map(corner).collect();
    }

    fn shape(&self) -> Shape<'_> {
        Shape {
            points: &self.points,
            triangles: &self.triangles,
            normals: Some(Values::Corners(&self.normals)),
            named: &[],
        }
    }

    fn places(&self) -> Values<'_, Vec2> {
        Values::Corners(&self.places)
    }
}

/// However it bends, and whatever was there before.
#[test]
fn they_are_the_same_as_in_other_programs() {
    let mut sheet = Sheet::new();
    let mut known = Tangents::default();
    let kept = |known: &Tangents| {
        known
            .known
            .as_ref()
            .map(|(_, groups)| groups.corners.as_ptr())
    };
    let mut before = None;
    for (turn, apart, is_new) in [
        (0.0, 2.0, true),
        (0.1, 2.0, false),
        (1.0, 1.0, false),
        (1.0, 1.0, false),
        // All three sheets are in the same place, and so are their corners.
        (1.0, 0.0, true),
        (2.5, 0.0, false),
        (-1.0, 2.0, true),
    ] {
        sheet.bend(turn, apart);
        let (shape, places) = (sheet.shape(), sheet.places());
        let found = known.of(&shape, sheet.places()).unwrap();
        assert_eq!(found, tangents(&shape, sheet.places()).unwrap());
        let compared = compare_with_the_library(&shape, &places, &found);
        assert_eq!(compared, 3 * (sheet.triangles.len() - 1));
        assert_eq!(kept(&known) != before, is_new, "rolled up by {turn}");
        before = kept(&known);
    }
}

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
