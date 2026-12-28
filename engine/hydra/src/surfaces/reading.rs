//! Reads what meshes, curves and solids are made from.

use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;
use std::sync::Arc;

use super::known::Known;
use super::making::{Given, Ingredients, Made};
use super::{News, Surface};
use crate::bridge::{self, Bones, Prim, Topics};
use crate::fingerprint::Print;
use crate::scene::Shape;
use crate::tangents::Tangents;
use crate::target::Target;
use crate::things::Visit;
use crate::values::{self, DISPLAY_COLOR, DISPLAY_OPACITY};
use crate::{color, solids};

/// Finds what was made from the same before, by its fingerprint.
pub(super) type Find<'a> = &'a dyn Fn(&Print) -> Option<Rc<Known>>;

impl<T: Target> Surface<T> {
    pub(super) fn read(&mut self, visit: &Visit, about: Topics, find: Find) -> News {
        self.try_to_read(visit, about, find)
            .unwrap_or_else(|error| {
                let what = format!("It cannot be read and is left out: {error}.");
                (self.shape_missing, self.color_missing) = (vec![what], Vec::new());
                self.bones = Bones::default();
                // Nothing is known, so the next change is a reason to read all of it.
                self.primvars = None;
                News::Everything {
                    known: Known::nothing(self.pieces.len()).into(),
                    new: Vec::new(),
                    color: None,
                }
            })
    }

    fn try_to_read(
        &mut self,
        visit: &Visit,
        about: Topics,
        find: Find,
    ) -> Result<News, cxx::Exception> {
        let Visit { hydra, prim, .. } = visit;
        let wanted = self.wanted();
        let mut names = vec!["points", "normals", DISPLAY_COLOR, DISPLAY_OPACITY];
        let is_curves = prim.kind == "basisCurves";
        if is_curves {
            names.push("widths");
        }
        names.extend(wanted.iter().map(|name| &**name));
        let new = hydra.primvars(&prim.path, &names)?;
        let old = self.primvars.as_deref();
        // Another pose has as many points and normals as the one before.
        let as_many = |name: &str| old.is_some_and(|old| old.count(name) == new.count(name));
        if about.bones || about.shape || !as_many("points") || !as_many("normals") {
            self.bones = hydra.bones(&prim.path)?;
        }
        // Hydra often says that all of them could have changed when none has.
        let same = |name: &str| old.is_some_and(|old| old.same(&new, name));
        let same_shape = !about.shape
            && !about.faces
            && same("points")
            && same("normals")
            && (!is_curves || same("widths"))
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
        if has_colors && !is_mesh && !is_curves {
            self.color_missing.push(format!(
                "Its colors change along the surface, which a `{}` cannot show yet.",
                prim.kind
            ));
        }
        let had_colors = self.pieces.iter().any(|piece| piece.has_colors);
        if same_shape && !((is_mesh || is_curves) && has_colors) && !had_colors {
            return Ok(News::Color(color));
        }

        self.shape_missing.clear();
        let mut given = Given::new();
        for name in wanted {
            let values = values::read(primvars, &name, &mut self.shape_missing);
            given.insert(name, values);
        }
        if has_colors && (is_mesh || is_curves) {
            given.insert(DISPLAY_COLOR.into(), colors);
        }
        let (known, new) = if is_curves {
            let curves = hydra.curves(&prim.path)?;
            let made = super::curves::make(
                &curves,
                &primvars.values("points")?,
                &primvars.values("widths")?,
                primvars.count("normals") != 0,
                &given,
            );
            let (known, new) = Known::of(None, made);
            (known.into(), new)
        } else if is_mesh {
            self.mesh(visit, given, has_colors, find)?
        } else {
            let made = solid(&prim.kind, &hydra.solid(&prim.path)?, &given);
            let (known, new) = Known::of(None, made);
            (known.into(), new)
        };
        let missing = known.shape_missing.iter().cloned();
        self.shape_missing.extend(missing);
        if known.shapes.iter().all(Option::is_none) {
            self.color_missing.clear();
        } else {
            let missing = known.color_missing.iter().cloned();
            self.color_missing.extend(missing);
        }
        Ok(News::Everything { known, new, color })
    }

    /// The names of all values that its materials ask for.
    fn wanted(&self) -> BTreeSet<Arc<str>> {
        let wants = self.pieces.iter().filter_map(|piece| piece.wants.as_ref());
        wants
            .flat_map(|wants| wants.values.iter().chain(&wants.tangents))
            .cloned()
            .collect()
    }

    /// What becomes of a mesh, and its shapes when it is the first one of its kind.
    fn mesh(
        &mut self,
        visit: &Visit,
        given: Given,
        has_colors: bool,
        find: Find,
    ) -> Result<(Rc<Known>, Vec<Option<Shape>>), cxx::Exception> {
        let left_out = |missing: &mut Vec<String>, what: String| {
            missing.push(what);
            Ok((Known::nothing(self.pieces.len()).into(), Vec::new()))
        };
        let primvars = self.primvars.as_deref().expect("they were just read");
        let missing = &mut self.shape_missing;
        let mesh = visit.hydra.mesh(&visit.prim.path)?;
        let points = primvars.values("points")?;
        if !matches!(points.width, 0 | 3) {
            let what = format!(
                "Its points have {} numbers each, not 3. It is left out.",
                points.width
            );
            return left_out(missing, what);
        }
        let mut normals = bridge::Values::default();
        let mut indices = BTreeMap::new();
        if mesh.smoothing == "none" {
            match primvars.values("normals") {
                Ok(values) => normals = values,
                Err(error) => missing.push(format!("Its normals are not used: {error}.")),
            }
        } else if !mesh.shows_cage {
            let indices_of = |name: &Arc<str>| (Arc::clone(name), primvars.indices(name));
            indices = given.keys().map(indices_of).collect();
        }
        let (piece_of, parts_missing) = self.pieces_of_faces(visit.hydra, mesh.counts.len());
        let ingredients = Ingredients {
            mesh,
            points: bytemuck::cast_slice(&points.numbers).to_vec(),
            normals,
            given,
            indices,
            piece_of,
            wants: self
                .pieces
                .iter()
                .map(|piece| piece.wants.clone())
                .collect(),
            has_colors,
        };
        let from = ingredients.fingerprint();
        let (known, new) = match find(&from) {
            Some(known) => (known, Vec::new()),
            None => {
                // What has changed once may well do it again. All others need no memory.
                let mut forgotten = Tangents::default();
                let tangents = match self.known {
                    Some(_) => &mut self.tangents,
                    None => &mut forgotten,
                };
                let (known, new) = Known::of(Some(from), ingredients.make(tangents));
                (known.into(), new)
            }
        };
        if known.shapes.iter().any(Option::is_some) {
            self.shape_missing.extend(parts_missing);
        }
        Ok((known, new))
    }

    /// For each face of the mesh, the piece that it belongs to, and what is wrong with the
    /// parts. With only one piece there is nothing to say.
    fn pieces_of_faces(&self, hydra: &bridge::Hydra, count: usize) -> (Vec<u32>, Vec<String>) {
        let mut missing = Vec::new();
        if self.pieces.len() < 2 {
            return (Vec::new(), missing);
        }
        let mut parts: Vec<(&String, u32)> = Vec::new();
        for (place, piece) in (0..).zip(&self.pieces) {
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
                    missing.push(format!(
                        "Its part `{name}` cannot have a material of its own: {error}."
                    ));
                    continue;
                }
            };
            let is_there = |face: &&i32| usize::try_from(**face).is_ok_and(|face| face < count);
            if let Some(face) = faces.iter().find(|face| !is_there(face)) {
                missing.push(format!(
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
            missing.push(
                "Some of its faces are in several parts. They have the material of the last one, by name."
                    .to_owned(),
            );
        }
        (piece_of, missing)
    }
}

fn solid(kind: &str, solid: &bridge::Solid, given: &Given) -> Made {
    let mut made = Made {
        shapes: vec![None],
        ..Made::default()
    };
    if !solids::has_lengths(solid) {
        let what = "One of its sizes is not a length. It is left out.";
        made.shape_missing.push(what.to_owned());
        return made;
    }
    let mut shape = solids::triangles(kind, solid);
    // A ball with a radius of zero, for example, has nothing to see.
    if !solids::has_area(&shape) {
        return made;
    }
    for (name, values) in given {
        let values = values::everywhere(kind, name, values, &mut made.shape_missing);
        let values = values.map(|values| (name.clone(), values));
        shape.named.extend(values);
    }
    made.shapes = vec![Some(shape)];
    made
}

impl Prim {
    /// Whether this is some faces of a mesh, set apart by the file.
    pub fn is_part(&self) -> bool {
        self.kind == "geomSubset"
    }
}
