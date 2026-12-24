//! Reads the shapes of meshes and solids, one for each material.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use glam::Vec3;

use super::{News, Piece, Surface};
use crate::bridge::{self, Prim, Primvars, Topics};
use crate::mesh::Cut;
use crate::scene::{NamedValues, Shape, Values};
use crate::smooth::{self, Smooth};
use crate::split::Split;
use crate::target::Target;
use crate::things::Visit;
use crate::values::{self, DISPLAY_COLOR, DISPLAY_OPACITY, called};
use crate::{color, solids, tangents};

/// Values that shapes have, by name.
type Given = BTreeMap<Arc<str>, bridge::Values>;

impl<T: Target> Surface<T> {
    pub(super) fn read(&mut self, visit: &Visit, about: Topics) -> News {
        self.try_to_read(visit, about).unwrap_or_else(|error| {
            let what = format!("It cannot be read and is left out: {error}.");
            (self.shape_missing, self.color_missing) = (vec![what], Vec::new());
            // Nothing is known, so the next change is a reason to read all of it.
            self.primvars = None;
            News::Everything(self.pieces.iter().map(|_| None).collect(), None)
        })
    }

    fn try_to_read(&mut self, visit: &Visit, about: Topics) -> Result<News, cxx::Exception> {
        let Visit { hydra, prim, .. } = visit;
        let wanted = self.wanted();
        let mut names = vec!["points", "normals", DISPLAY_COLOR, DISPLAY_OPACITY];
        names.extend(wanted.iter().map(|name| &**name));
        let new = hydra.primvars(&prim.path, &names)?;
        // Hydra often says that all of them could have changed when none has.
        let old = self.primvars.as_deref();
        let same = |name: &str| old.is_some_and(|old| old.same(&new, name));
        let same_shape = !about.shape
            && !about.faces
            && same("points")
            && same("normals")
            && wanted.iter().all(|name| same(name));
        let only_color = self.pieces.iter().any(|piece| piece.wants.is_none());
        let same_colors = !only_color || same(DISPLAY_COLOR) && same(DISPLAY_OPACITY);
        self.primvars = Some(new);
        let primvars = self.primvars.as_deref().expect("they were just read");
        if same_shape && (same_colors || !self.has_shape()) {
            return Ok(News::Nothing);
        }

        let (colors, missing) = if only_color {
            color::display(primvars)
        } else {
            Default::default()
        };
        let color = match bytemuck::cast_slice(&colors.numbers) {
            &[color] if colors.spread == "constant" => Some(color),
            _ => None,
        };
        let has_colors = color.is_none() && !colors.spread.is_empty();
        self.color_missing = missing;
        let is_mesh = prim.kind == "mesh";
        if has_colors && !is_mesh {
            self.color_missing.push(format!(
                "Its colors change along the surface, which a `{}` cannot show yet.",
                prim.kind
            ));
        }
        let had_colors = self.pieces.iter().any(|piece| piece.has_colors);
        if same_shape && !(is_mesh && has_colors) && !had_colors {
            return Ok(News::Color(color));
        }

        self.shape_missing.clear();
        let mut given = Given::new();
        for name in wanted {
            let values = values::read(primvars, &name, &mut self.shape_missing);
            given.insert(name, values);
        }
        let shapes = if is_mesh {
            if has_colors {
                given.insert(DISPLAY_COLOR.into(), colors);
            }
            self.mesh(visit, &given, has_colors)?
        } else {
            vec![self.solid(&prim.kind, &hydra.solid(&prim.path)?, &given)]
        };
        if shapes.iter().all(Option::is_none) {
            self.color_missing.clear();
        }
        Ok(News::Everything(shapes, color))
    }

    /// The names of all values that its materials ask for.
    fn wanted(&self) -> BTreeSet<Arc<str>> {
        let wants = self.pieces.iter().filter_map(|piece| piece.wants.as_ref());
        wants
            .flat_map(|wants| wants.values.iter().chain(&wants.tangents))
            .cloned()
            .collect()
    }

    /// One shape for each piece.
    fn mesh(
        &mut self,
        visit: &Visit,
        given: &Given,
        has_colors: bool,
    ) -> Result<Vec<Option<Shape>>, cxx::Exception> {
        let nothing = || self.pieces.iter().map(|_| None).collect();
        let primvars = self.primvars.as_deref().expect("they were just read");
        let missing = &mut self.shape_missing;
        let mut mesh = visit.hydra.mesh(&visit.prim.path)?;
        let faces_in_file = mesh.counts.len();
        if mesh.points_are_computed {
            missing.push(
                "A skeleton or another calculation moves its points. It is left out.".to_owned(),
            );
            return Ok(nothing());
        }
        let points = primvars.values("points")?;
        if !matches!(points.width, 0 | 3) {
            missing.push(format!(
                "Its points have {} numbers each, not 3. It is left out.",
                points.width
            ));
            return Ok(nothing());
        }
        let mut points: Vec<Vec3> = bytemuck::cast_slice(&points.numbers).to_vec();
        let (mut smooth_normals, mut smooth_from, mut why_not) = (None, None, String::new());
        let smooth_given;
        let mut given = given;
        if mesh.smoothing != "none" && !mesh.shows_cage {
            match smoothed(&mesh, &points, given, primvars) {
                // From here on it is a mesh like any other.
                Ok((smooth, values)) => {
                    (mesh, points) = (smooth.mesh, smooth.points);
                    smooth_normals = Some(Values::Points(smooth.normals));
                    smooth_from = Some(smooth.faces);
                    missing.extend(smooth.missing);
                    let mut left = Given::new();
                    for (name, values) in values {
                        let missing = if &*name == DISPLAY_COLOR {
                            &mut self.color_missing
                        } else {
                            &mut *missing
                        };
                        left.extend(fitting(values.map(Some), missing).map(|new| (name, new)));
                    }
                    smooth_given = left;
                    given = &smooth_given;
                }
                Err(what) => why_not = format!(", but {what}"),
            }
        }
        let cut = match Cut::new(&mesh, &points) {
            Ok(cut) => cut,
            Err(what) => {
                missing.push(format!("{what} It is left out."));
                return Ok(nothing());
            }
        };
        if cut.triangles.is_empty() {
            // Without faces there is nothing to see, so nothing is missing.
            return Ok(nothing());
        }
        let normals = if smooth_normals.is_some() {
            smooth_normals
        } else if mesh.smoothing == "none" {
            normals(primvars, &cut, missing)
        } else {
            // Smoothing gives the surface its normals. USD ignores all others.
            missing.push(format!(
                "It is to be smoothed (`{}`){why_not}. The cage that controls it is shown.",
                mesh.smoothing
            ));
            None
        };
        let mut named = Vec::with_capacity(given.len());
        for (name, values) in given {
            let values = cut.spread(&called(name), values);
            let missing = if &**name == DISPLAY_COLOR {
                &mut self.color_missing
            } else {
                &mut *missing
            };
            if let Some(values) = fitting(values, missing) {
                named.push((name.clone(), values));
            }
        }
        let mut whole = Shape {
            points,
            triangles: cut.triangles,
            normals,
            named,
        };
        self.add_tangents(&mut whole);
        // What was only needed for the tangents goes, and so does what another piece needs.
        let wants = |piece: &Piece<T>, name: &str| match &piece.wants {
            None => has_colors && name == DISPLAY_COLOR,
            Some(wants) => {
                wants.values.contains(name)
                    || wants
                        .tangents
                        .iter()
                        .any(|places| tangents::name(places) == name)
            }
        };
        if let [piece] = &self.pieces[..] {
            whole.named.retain(|(name, _)| wants(piece, name));
            return Ok(vec![Some(whole)]);
        }
        let piece_of = self.pieces_of_faces(visit.hydra, faces_in_file);
        let mut triangles: Vec<Vec<u32>> = self.pieces.iter().map(|_| Vec::new()).collect();
        for (triangle, &face) in cut.faces.iter().enumerate() {
            let face = match &smooth_from {
                Some(faces) => faces[face as usize],
                None => face,
            };
            triangles[piece_of[face as usize]].push(triangle as u32);
        }
        let mut split = Split::new(&whole);
        let pieces = self.pieces.iter().zip(&triangles);
        Ok(pieces
            .map(|(piece, triangles)| {
                let is_there = !triangles.is_empty();
                is_there.then(|| split.piece(triangles, |name| wants(piece, name)))
            })
            .collect())
    }

    /// Made for the whole mesh, so that no seam shows where two materials meet.
    fn add_tangents(&self, whole: &mut Shape) {
        let wants = self.pieces.iter().filter_map(|piece| piece.wants.as_ref());
        let all: BTreeSet<_> = wants.flat_map(|wants| &wants.tangents).collect();
        for places in all {
            if let Some(tangents) = tangents::of(whole, places) {
                let name = tangents::name(places).into();
                whole.named.push((name, tangents));
            }
        }
    }

    /// For each face of the mesh, the piece that it belongs to.
    fn pieces_of_faces(&mut self, hydra: &bridge::Hydra, count: usize) -> Vec<usize> {
        let mut parts: Vec<(&String, usize)> = Vec::new();
        for (place, piece) in self.pieces.iter().enumerate() {
            parts.extend(piece.parts.iter().map(|part| (part, place)));
        }
        // In an order that does not depend on what came first.
        parts.sort();
        let mut piece_of = vec![0; count];
        let mut is_named = vec![false; count];
        let mut twice = false;
        for (part, piece) in parts {
            let name = part.rsplit('/').next().unwrap_or(part);
            let faces = match hydra.faces(part) {
                Ok(faces) => faces,
                Err(error) => {
                    self.shape_missing.push(format!(
                        "Its part `{name}` cannot have a material of its own: {error}."
                    ));
                    continue;
                }
            };
            let is_there = |face: &&i32| usize::try_from(**face).is_ok_and(|face| face < count);
            if let Some(face) = faces.iter().find(|face| !is_there(face)) {
                self.shape_missing.push(format!(
                    "Its part `{name}` has the face {face}, but the mesh has only {count}."
                ));
            }
            for &face in faces.iter().filter(is_there) {
                let face = face as usize;
                twice |= is_named[face];
                (is_named[face], piece_of[face]) = (true, piece);
            }
        }
        if twice {
            self.shape_missing.push(
                "Some of its faces are in several parts. They have the material of the last one, by name."
                    .to_owned(),
            );
        }
        piece_of
    }

    fn solid(&mut self, kind: &str, solid: &bridge::Solid, given: &Given) -> Option<Shape> {
        let missing = &mut self.shape_missing;
        if !solids::has_lengths(solid) {
            missing.push("One of its sizes is not a length. It is left out.".to_owned());
            return None;
        }
        let mut shape = solids::triangles(kind, solid);
        // A ball with a radius of zero, for example, has nothing to see.
        if !solids::has_area(&shape) {
            return None;
        }
        for (name, values) in given {
            if let Some(values) = values::everywhere(kind, name, values, missing) {
                shape.named.push((name.clone(), values));
            }
        }
        Some(shape)
    }
}

/// Values with their name, or why they are not used.
type Judged = Vec<(Arc<str>, Result<bridge::Values, String>)>;

/// Smooths a mesh together with its values.
fn smoothed(
    mesh: &bridge::Mesh,
    points: &[Vec3],
    given: &Given,
    primvars: &Primvars,
) -> Result<(Smooth, Judged), String> {
    let there = given.iter().filter(|(_, values)| !values.spread.is_empty());
    let there: Vec<_> = there
        .map(|(name, values)| (name, called(name), values, primvars.indices(name)))
        .collect();
    let all = there
        .iter()
        .map(|(_, name, values, indices)| smooth::Given {
            name,
            width: values.width,
            values,
            indices,
        });
    let mut smooth = smooth::smooth(mesh, points, &all.collect::<Vec<_>>())?;
    let names = there.iter().map(|(name, ..)| Arc::clone(name));
    let values = names.zip(smooth.values.drain(..)).collect();
    Ok((smooth, values))
}

fn normals(primvars: &Primvars, cut: &Cut, missing: &mut Vec<String>) -> Option<Values<Vec3>> {
    let mut normals = match primvars.values("normals") {
        Ok(normals) => normals,
        Err(error) => {
            missing.push(format!("Its normals are not used: {error}."));
            return None;
        }
    };
    if normals.width == 3 {
        for normal in bytemuck::cast_slice_mut::<f32, Vec3>(&mut normals.numbers) {
            *normal = normal.normalize_or_zero();
        }
    }
    match fitting(cut.spread("normals", &normals), missing)? {
        NamedValues::Three(normals) => Some(normals),
        _ => {
            missing.push(format!(
                "Its normals have {} numbers each, not 3. They are not used.",
                normals.width
            ));
            None
        }
    }
}

/// Values that do not fit are listed and not used.
fn fitting<T>(values: Result<Option<T>, String>, missing: &mut Vec<String>) -> Option<T> {
    values.unwrap_or_else(|what| {
        missing.push(what);
        None
    })
}

impl Prim {
    /// Whether this is some faces of a mesh, set apart by the file.
    pub fn is_part(&self) -> bool {
        self.kind == "geomSubset"
    }
}
