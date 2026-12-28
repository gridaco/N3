//! Makes shapes out of a mesh, one for each material.

use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;
use std::sync::Arc;

use glam::Vec3;

use crate::bridge;
use crate::fingerprint::{Fingerprint, Print};
use crate::material::Wants;
use crate::mesh::Cut;
use crate::scene::{NamedValues, Shape, Values};
use crate::smooth;
use crate::split::Split;
use crate::tangents::{self, Tangents};
use crate::values::{DISPLAY_COLOR, called};

/// Values that shapes have, by name.
pub type Given = BTreeMap<Arc<str>, bridge::Values>;

/// Everything that decides what the shapes of a mesh are like.
#[derive(Clone, Default)]
pub struct Ingredients {
    pub mesh: bridge::Mesh,
    pub points: Vec<Vec3>,
    /// Smoothing gives a surface its normals. USD ignores all others, so they are only here
    /// for a mesh that is not to be smoothed.
    pub normals: bridge::Values,
    pub given: Given,
    /// For each of these values, which one in the file it is. Smoothing asks for that.
    pub indices: BTreeMap<Arc<str>, Vec<i32>>,
    /// For each face, the piece that it belongs to. Empty when there is only one.
    pub piece_of: Vec<u32>,
    /// What the material of each piece wants to know. Nothing when only the color counts.
    pub wants: Vec<Option<Rc<Wants>>>,
    /// The colors change along the surface, so they are a part of its shapes.
    pub has_colors: bool,
}

/// The shapes of a mesh.
#[derive(Default)]
pub struct Made {
    /// One for each piece, or none where there is nothing to see.
    pub shapes: Vec<Option<Shape>>,
    /// What is not as the file wants it.
    pub shape_missing: Vec<String>,
    pub color_missing: Vec<String>,
}

/// What smoothing gives that no mesh in a file has.
struct Smoothed {
    normals: Vec<Vec3>,
    /// For each face, the one of the cage that it is a part of.
    faces: Vec<u32>,
}

impl Ingredients {
    pub fn fingerprint(&self) -> Print {
        // All of them have a name here, so that nobody can forget a new one.
        let Self {
            mesh,
            points,
            normals,
            given,
            indices,
            piece_of,
            wants,
            has_colors,
        } = self;
        let bridge::Mesh {
            counts,
            corners,
            holes,
            left_handed,
            smoothing,
            rules,
            shows_cage,
        } = mesh;
        let bridge::Rules {
            boundary,
            face_varying,
            triangles,
            corners: sharp_points,
            corner_sharpness,
            creases,
            crease_lengths,
            crease_sharpness,
        } = rules;
        let mut print = Fingerprint::new();
        for list in [
            counts,
            corners,
            holes,
            sharp_points,
            creases,
            crease_lengths,
        ] {
            print.add_list(list);
        }
        print.add_list(corner_sharpness);
        print.add_list(crease_sharpness);
        for word in [smoothing, boundary, face_varying, triangles] {
            print.add_list(word.as_bytes());
        }
        let answers = [left_handed, shows_cage, has_colors];
        print.add_list(&answers.map(|&answer| u8::from(answer)));
        print.add_list(points);
        let mut add_values = |name: &str, values: &bridge::Values| {
            let bridge::Values {
                numbers,
                width,
                spread,
                color_space,
            } = values;
            for word in [name, spread, color_space] {
                print.add_list(word.as_bytes());
            }
            print.add(*width as u64, bytemuck::cast_slice(numbers));
        };
        add_values("normals", normals);
        for (name, values) in given {
            add_values(name, values);
        }
        for (name, indices) in indices {
            print.add(1, name.as_bytes());
            print.add_list(indices);
        }
        print.add_list(piece_of);
        for wants in wants {
            print.add(2, &[u8::from(wants.is_some())]);
            let Some(wants) = wants else {
                continue;
            };
            print.add(6, &[u8::from(wants.needs_closed_surface)]);
            // Whether it lights others makes no difference to its shape.
            let Wants {
                values,
                places,
                tangents,
                ..
            } = &**wants;
            for (kind, names) in [(3, values), (4, places), (5, tangents)] {
                for name in names {
                    print.add(kind, name.as_bytes());
                }
            }
        }
        print.finish()
    }

    /// This is what takes time. Less of it when `tangents` have seen the mesh before it has bent.
    pub fn make(mut self, tangents: &mut Tangents) -> Made {
        let mut made = Made {
            shapes: vec![None; self.wants.len()],
            ..Made::default()
        };
        let smoothed = self.smooth(&mut made);
        let cut = match Cut::new(&self.mesh, &self.points) {
            Ok(cut) => cut,
            Err(what) => {
                made.shape_missing.push(format!("{what} It is left out."));
                return made;
            }
        };
        if cut.triangles.is_empty() {
            // Without faces there is nothing to see, so nothing is missing.
            return made;
        }
        let (normals, faces) = match smoothed {
            Ok(Some(Smoothed { normals, faces })) => (Some(Values::Points(normals)), Some(faces)),
            Ok(None) => (self.own_normals(&cut, &mut made), None),
            Err(why_not) => {
                made.shape_missing.push(format!(
                    "It is to be smoothed (`{}`){why_not}. The cage that controls it is shown.",
                    self.mesh.smoothing
                ));
                (None, None)
            }
        };
        let mut named = Vec::with_capacity(self.given.len());
        for (name, values) in &self.given {
            match cut.spread(&called(name), values) {
                Ok(values) => named.extend(values.map(|values| (Arc::clone(name), values))),
                Err(what) => made.missing(name).push(what),
            }
        }
        let mut whole = Shape {
            curves: None,
            points: self.points,
            triangles: cut.triangles,
            normals,
            named,
        };
        for name in names(&self.wants, |wants| &wants.places) {
            if let Some(NamedValues::One(_)) = whole.named(name) {
                made.missing(name).push(format!(
                    "Its {} have 1 number each, not 2. It counts for both.",
                    called(name)
                ));
            }
        }
        let bumps = names(&self.wants, |wants| &wants.tangents);
        tangents.forget_all_but(&bumps);
        for places in bumps {
            if let Some(tangents) = tangents.of(&whole, places) {
                let name = tangents::name(places).into();
                whole.named.push((name, tangents));
            }
        }
        // What was only needed for the tangents goes, and so does what another piece needs.
        let wants = |piece: usize, name: &str| match &self.wants[piece] {
            None => self.has_colors && name == DISPLAY_COLOR,
            Some(wants) => {
                let mut tangents = wants.tangents.iter();
                wants.values.contains(name) || tangents.any(|places| tangents::name(places) == name)
            }
        };
        if let [only] = &mut made.shapes[..] {
            whole.named.retain(|(name, _)| wants(0, name));
            *only = Some(whole);
            made.check_boundaries(&self.wants);
            return made;
        }
        let mut triangles = vec![Vec::new(); made.shapes.len()];
        for (triangle, &face) in cut.faces.iter().enumerate() {
            let face = faces.as_ref().map_or(face, |faces| faces[face as usize]);
            triangles[self.piece_of[face as usize] as usize].push(triangle as u32);
        }
        let mut split = Split::new(&whole);
        let pieces = made.shapes.iter_mut().zip(&triangles).enumerate();
        for (piece, (shape, triangles)) in pieces {
            if !triangles.is_empty() {
                *shape = Some(split.piece(triangles, |name| wants(piece, name)));
            }
        }
        made.check_boundaries(&self.wants);
        made
    }

    /// Puts the smooth surface in the place of its cage. From here on it is a mesh like any
    /// other. `None` when it was one before, and otherwise it says why the cage stays.
    fn smooth(&mut self, made: &mut Made) -> Result<Option<Smoothed>, String> {
        if self.mesh.smoothing == "none" {
            return Ok(None);
        }
        if self.mesh.shows_cage {
            return Err(String::new());
        }
        let there = self.given.iter();
        let there = there.filter(|(_, values)| !values.spread.is_empty());
        let there: Vec<_> = there
            .map(|(name, values)| (Arc::clone(name), called(name), values))
            .collect();
        let given = there.iter().map(|(name, called, values)| smooth::Given {
            name: called,
            width: values.width,
            values,
            indices: self.indices.get(name).map_or(&[], Vec::as_slice),
        });
        let smooth = smooth::smooth(&self.mesh, &self.points, &given.collect::<Vec<_>>())
            .map_err(|what| format!(", but {what}"))?;
        let names = there.into_iter().map(|(name, ..)| name);
        let names: Vec<_> = names.collect();
        self.given.clear();
        for (name, values) in names.into_iter().zip(smooth.values) {
            match values {
                Ok(values) => {
                    self.given.insert(name, values);
                }
                Err(what) => made.missing(&name).push(what),
            }
        }
        made.shape_missing.extend(smooth.missing);
        (self.mesh, self.points) = (smooth.mesh, smooth.points);
        Ok(Some(Smoothed {
            normals: smooth.normals,
            faces: smooth.faces,
        }))
    }

    /// The normals that the file gives.
    fn own_normals(&mut self, cut: &Cut, made: &mut Made) -> Option<Values<Vec3>> {
        let normals = &mut self.normals;
        if normals.width == 3 {
            let mut are_numbers = true;
            for normal in bytemuck::cast_slice_mut::<f32, Vec3>(&mut normals.numbers) {
                are_numbers &= normal.is_finite();
                *normal = normal.normalize_or_zero();
            }
            if !are_numbers {
                let what = "Some of its normals are not numbers. They are not used.";
                made.shape_missing.push(what.to_owned());
                return None;
            }
        }
        match cut.spread("normals", normals) {
            Ok(None) => None,
            Ok(Some(NamedValues::Three(normals))) => Some(normals),
            Ok(Some(_)) => {
                made.shape_missing.push(format!(
                    "Its normals have {} numbers each, not 3. They are not used.",
                    normals.width
                ));
                None
            }
            Err(what) => {
                made.shape_missing.push(what);
                None
            }
        }
    }
}

// Check each material separately. The subsurface walk only visits triangles
// of its own rendered object. A neighboring piece cannot close an opening.
fn has_boundary(points: &[Vec3], triangles: &[[u32; 3]]) -> bool {
    // A seam can duplicate a point for texture coordinates or normals.
    // Equal positions, including the two zeros, still share a wall.
    let mut positions = std::collections::HashMap::with_capacity(points.len());
    let indices: Vec<u32> = points
        .iter()
        .enumerate()
        .map(|(index, p)| {
            let key = p.to_array().map(|x| if x == 0. { 0 } else { x.to_bits() });
            *positions.entry(key).or_insert(index as u32)
        })
        .collect();
    let mut edges = Vec::with_capacity(3 * triangles.len());
    for triangle in triangles {
        let [a, b, c] = triangle.map(|i| indices[i as usize]);
        if a == b || b == c || c == a {
            continue;
        }
        for (i, j) in [(a, b), (b, c), (c, a)] {
            edges.push([i.min(j), i.max(j)]);
        }
    }
    edges.sort_unstable();
    edges.chunk_by(|a, b| a == b).any(|same| same.len() == 1)
}

impl Made {
    fn check_boundaries(&mut self, wants: &[Option<Rc<Wants>>]) {
        let open = self.shapes.iter().zip(wants).any(|(shape, wants)| {
            wants.as_ref().is_some_and(|w| w.needs_closed_surface)
                && shape
                    .as_ref()
                    .is_some_and(|s| has_boundary(&s.points, &s.triangles))
        });
        if open {
            self.shape_missing.push("Its subsurface material needs a closed surface. Open edges can cause it to lose light.".into());
        }
    }

    /// Where to say what is wrong with the values of this name.
    fn missing(&mut self, name: &str) -> &mut Vec<String> {
        if name == DISPLAY_COLOR {
            &mut self.color_missing
        } else {
            &mut self.shape_missing
        }
    }
}

/// All names of one kind that some of the pieces want, each of them once.
fn names(
    wants: &[Option<Rc<Wants>>],
    kind: impl Fn(&Wants) -> &BTreeSet<Arc<str>>,
) -> BTreeSet<&str> {
    let wants = wants.iter().flatten();
    wants
        .flat_map(|wants| kind(wants))
        .map(|name| &**name)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fingerprint::assert_different;

    fn values(width: usize, spread: &str, numbers: &[f32]) -> bridge::Values {
        bridge::Values {
            numbers: numbers.to_vec(),
            width,
            spread: spread.to_owned(),
            ..Default::default()
        }
    }

    /// The first of the values are places on pictures.
    fn wants(places: usize, values: &[&str], tangents: &[&str]) -> Option<Rc<Wants>> {
        let set = |names: &[&str]| names.iter().map(|&name| name.into()).collect();
        Some(Rc::new(Wants {
            values: set(values),
            places: set(&values[..places]),
            tangents: set(tangents),
            ..Default::default()
        }))
    }

    #[test]
    fn a_subsurface_walk_needs_a_closed_piece() {
        let closed = [[0, 1, 2], [0, 2, 3], [0, 3, 1], [1, 3, 2]];
        let points = [Vec3::ZERO, Vec3::X, Vec3::Y, Vec3::Z, -Vec3::ZERO];
        assert!(!has_boundary(&points, &closed));
        assert!(has_boundary(&points, &closed[..3]));
        let mut seam = closed;
        seam[0][0] = 4;
        assert!(!has_boundary(&points, &seam));
        let mut plane = squares();
        plane.wants[0] = Some(Rc::new(Wants {
            needs_closed_surface: true,
            ..Default::default()
        }));
        let made = plane.make(&mut Tangents::default());
        assert!(made.shapes[0].is_some());
        assert!(
            made.shape_missing
                .iter()
                .any(|note| note.contains("Open edges"))
        );
    }

    /// Two squares next to each other, from 0 to 2. The second is another piece.
    fn squares() -> Ingredients {
        let places = [
            0.0, 0.0, 1.0, 0.0, 1.0, 1.0, 0.0, 1.0, 0.0, 0.0, 1.0, 0.0, 1.0, 1.0, 0.0, 1.0,
        ];
        Ingredients {
            mesh: bridge::Mesh {
                counts: vec![4, 4],
                corners: vec![0, 1, 4, 3, 1, 2, 5, 4],
                smoothing: "none".to_owned(),
                ..Default::default()
            },
            points: (0..6)
                .map(|at| Vec3::new((at % 3) as f32, (at / 3) as f32, 0.0))
                .collect(),
            normals: values(3, "constant", &[0.0, 0.0, 2.0]),
            given: BTreeMap::from([
                ("st".into(), values(2, "faceVarying", &places)),
                ("dirt".into(), values(1, "uniform", &[0.25, 0.5])),
            ]),
            indices: BTreeMap::from([("st".into(), vec![0, 1, 2, 3, 0, 1, 2, 3])]),
            piece_of: vec![0, 1],
            wants: vec![wants(1, &["st"], &["st"]), wants(0, &["dirt"], &[])],
            has_colors: false,
        }
    }

    #[test]
    fn each_piece_gets_what_its_material_wants() {
        let made = squares().make(&mut Tangents::default());
        assert_eq!((made.shape_missing, made.color_missing), (vec![], vec![]));
        let [Some(left), Some(right)] = &made.shapes[..] else {
            panic!("a shape for each piece");
        };
        let names = |shape: &Shape| -> Vec<String> {
            shape.named.iter().map(|(n, _)| n.to_string()).collect()
        };
        assert_eq!(names(left), ["st", "tangents of st"]);
        assert_eq!(names(right), ["dirt"]);
        for (shape, from) in [(left, 0.0), (right, 1.0)] {
            assert_eq!((shape.triangles.len(), shape.points.len()), (2, 4));
            let x = shape.points.iter().map(|point| point.x - from);
            assert_eq!(x.sum::<f32>(), 2.0);
            assert_eq!(shape.normals, Some(Values::Everywhere(Vec3::Z)));
        }
        let half = NamedValues::One(Values::Triangles(vec![0.5; 2]));
        assert_eq!(right.named("dirt"), Some(&half));
    }

    #[test]
    fn places_need_two_numbers() {
        let mut squares = squares();
        squares.wants[1] = wants(1, &["dirt"], &[]);
        let what = "Its values called `dirt` have 1 number each, not 2. It counts for both.";
        let made = squares.make(&mut Tangents::default());
        assert_eq!(made.shape_missing, [what]);
    }

    #[test]
    fn different_ingredients_have_different_fingerprints() {
        let with = |change: &dyn Fn(&mut Ingredients)| {
            let mut ingredients = squares();
            change(&mut ingredients);
            ingredients.fingerprint()
        };
        assert_eq!(squares().fingerprint(), with(&|_| ()));
        let st = |change: &dyn Fn(&mut bridge::Values)| {
            with(&|all| change(all.given.get_mut("st").expect("it is there")))
        };
        assert_different(&[
            squares().fingerprint(),
            with(&|all| all.mesh.counts[0] = 3),
            with(&|all| all.mesh.corners[0] = 5),
            with(&|all| all.mesh.holes.push(1)),
            with(&|all| all.mesh.left_handed = true),
            with(&|all| all.mesh.smoothing = "loop".to_owned()),
            with(&|all| all.mesh.shows_cage = true),
            with(&|all| all.mesh.rules.boundary = "none".to_owned()),
            with(&|all| all.mesh.rules.face_varying = "none".to_owned()),
            with(&|all| all.mesh.rules.triangles = "none".to_owned()),
            with(&|all| all.mesh.rules.corners.push(1)),
            with(&|all| all.mesh.rules.corner_sharpness.push(1.0)),
            with(&|all| all.mesh.rules.creases.push(1)),
            with(&|all| all.mesh.rules.crease_lengths.push(1)),
            with(&|all| all.mesh.rules.crease_sharpness.push(1.0)),
            with(&|all| all.points[0].x = 0.5),
            with(&|all| all.normals.numbers[0] = 0.5),
            with(&|all| all.normals.spread = "uniform".to_owned()),
            st(&|st| st.numbers[0] = 0.5),
            st(&|st| st.width = 1),
            st(&|st| st.spread = "vertex".to_owned()),
            st(&|st| st.color_space = "raw".to_owned()),
            with(&|all| _ = all.given.remove("dirt")),
            with(&|all| _ = all.indices.insert("st".into(), vec![0; 8])),
            with(&|all| _ = all.indices.insert("dirt".into(), Vec::new())),
            with(&|all| all.piece_of[0] = 1),
            with(&|all| all.wants[1] = None),
            with(&|all| all.wants[1] = wants(0, &[], &[])),
            with(&|all| all.wants[1] = wants(0, &[], &["dirt"])),
            with(&|all| all.wants[1] = wants(1, &["dirt"], &[])),
            with(&|all| all.wants.swap(0, 1)),
            with(&|all| all.has_colors = true),
        ]);
    }
}
