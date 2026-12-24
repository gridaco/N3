//! Meshes and solids with their colors and copies, on the way from Hydra to a target.

use std::collections::HashMap;
use std::mem;

use cxx::UniquePtr;
use glam::Vec3;
use n3_render::Error;

use crate::bridge::{self, Prim, Primvars, Topics};
use crate::copies::{Place, Spot};
use crate::mesh::Cut;
use crate::scene::{Shape, Values};
use crate::shared::Shared;
use crate::smooth::{self, Given};
use crate::target::{Placed, Target, refused};
use crate::things::Visit;
use crate::{color, solids};

/// Everything that has a surface, by where Hydra keeps it.
pub struct Surfaces<T: Target> {
    all: HashMap<String, Surface<T>>,
    /// Equal shapes are the same one, by their fingerprint. Hydra repeats a prototype for
    /// every instancer that uses it, and files repeat shapes on their own.
    shapes: Shared<[u64; 2], T::Shape>,
    /// Things of one color share a material.
    materials: Shared<Option<[u32; 3]>, T::Material>,
    /// How many shapes were read. Nothing takes more time.
    #[cfg(test)]
    pub shapes_read: usize,
}

/// A mesh or a solid with all its copies.
pub struct Surface<T: Target> {
    /// Where it was the last time. `None` while it is hidden.
    spot: Option<Spot>,
    /// What has changed while it was hidden.
    unread: Topics,
    /// What its shape and its colors were made from.
    primvars: Option<UniquePtr<Primvars>>,
    /// `None` when there is nothing to see, or when it cannot be shown.
    shape: Option<T::Shape>,
    /// The one color of all of it. Without one, its copies may bring theirs.
    color: Option<Vec3>,
    /// The colors change along the surface, so they are part of the shape.
    has_colors: bool,
    copies: Vec<Copy<T>>,
    /// What is not shown about the shape.
    shape_missing: Vec<String>,
    /// What is not shown about the colors.
    color_missing: Vec<String>,
}

/// What became of a copy.
enum Copy<T: Target> {
    Hidden,
    Shown {
        object: T::Object,
        material: T::Material,
    },
    /// The renderer does not want it, for this reason.
    Refused(Box<str>),
}

/// What reading a surface again has brought.
enum News {
    Nothing,
    /// The one color of all of it.
    Color(Option<Vec3>),
    /// All of it. There is no shape when there is nothing to see.
    Everything(Option<Shape>, Option<Vec3>),
}

impl<T: Target> Default for Surfaces<T> {
    fn default() -> Self {
        Self {
            all: HashMap::new(),
            shapes: Shared::default(),
            materials: Shared::default(),
            #[cfg(test)]
            shapes_read: 0,
        }
    }
}

impl<T: Target> Default for Surface<T> {
    fn default() -> Self {
        Self {
            spot: None,
            unread: Topics::ALL,
            primvars: None,
            shape: None,
            color: None,
            has_colors: false,
            copies: Vec::new(),
            shape_missing: Vec::new(),
            color_missing: Vec::new(),
        }
    }
}

impl<T: Target> Surfaces<T> {
    pub fn get(&self, path: &str) -> Option<&Surface<T>> {
        self.all.get(path)
    }

    pub fn iter(&self) -> impl Iterator<Item = (&String, &Surface<T>)> {
        self.all.iter()
    }

    /// Follows a change: reads again what is out of date, and passes it on.
    pub fn refresh(&mut self, visit: &Visit, target: &mut T) -> Result<(), Error> {
        let path = &visit.prim.path;
        let mut surface = self.all.remove(path).unwrap_or_default();
        surface.note(visit.about);
        let news = match mem::take(&mut surface.unread) {
            Topics {
                shape: false,
                primvars: false,
                ..
            } => News::Nothing,
            about => surface.read(visit.hydra, visit.prim, about),
        };
        #[cfg(test)]
        if let News::Everything(..) = news {
            self.shapes_read += 1;
        }
        let sent = self.send(&mut surface, news, visit, target);
        // Also when it failed: this is how we know what is in the target.
        self.all.insert(path.clone(), surface);
        sent
    }

    fn send(
        &mut self,
        surface: &mut Surface<T>,
        news: News,
        visit: &Visit,
        target: &mut T,
    ) -> Result<(), Error> {
        let Visit { found, now, .. } = visit;
        let mut copies = found.since(surface.spot.as_ref(), *now);
        surface.spot = Some(found.spot.clone());
        let every_copy = match news {
            News::Nothing => false,
            News::Color(color) => self.set_color(surface, color, target)?,
            News::Everything(shape, color) => {
                let had_colors = surface.has_colors;
                surface.has_colors = shape.as_ref().is_some_and(|shape| shape.colors.is_some());
                let other_shape = self.set_shape(surface, shape, target)?;
                let other_color = self.set_color(surface, color, target)?;
                other_shape || other_color || had_colors != surface.has_colors
            }
        };
        if let Some(before) = &copies.before {
            let mut take = |copy: &Option<usize>| match copy {
                Some(copy) => mem::replace(&mut surface.copies[*copy], Copy::Hidden),
                None => Copy::Hidden,
            };
            let stay = before.iter().map(&mut take).collect();
            for mut gone in mem::replace(&mut surface.copies, stay) {
                self.hide(&mut gone, target)?;
            }
        }
        if every_copy {
            copies.changed = (0..surface.copies.len()).collect();
        }
        let places = found.lookup(copies.changed.len());
        for &copy in &copies.changed {
            self.show(surface, copy, places.at(copy), target)?;
        }
        Ok(())
    }

    /// Says whether the copies have to be told.
    fn set_shape(
        &mut self,
        surface: &mut Surface<T>,
        shape: Option<Shape>,
        target: &mut T,
    ) -> Result<bool, Error> {
        let old = surface.shape;
        let new = match shape {
            None => None,
            Some(shape) => {
                let key = fingerprint(&shape);
                let alone = old.filter(|&old| self.shapes.users(old) == 1);
                let answer = if let Some(known) = self.shapes.find(&key) {
                    Ok(known)
                } else if let Some(old) = alone {
                    let answer = refused(target.set_shape(old, shape).map(|()| old))?;
                    answer.inspect(|_| self.shapes.rename(old, key))
                } else {
                    let answer = refused(target.add_shape(shape))?;
                    answer.inspect(|&new| self.shapes.add(key, new))
                };
                answer.map_err(|why| surface.shape_missing.push(why)).ok()
            }
        };
        if new == old {
            return Ok(false);
        }
        if let Some(new) = new {
            self.shapes.take(new);
        }
        if let Some(old) = old {
            self.shapes.release(old);
        }
        surface.shape = new;
        Ok(true)
    }

    /// Says whether the copies have to be told.
    fn set_color(
        &mut self,
        surface: &mut Surface<T>,
        color: Option<Vec3>,
        target: &mut T,
    ) -> Result<bool, Error> {
        let old = mem::replace(&mut surface.color, color);
        if old.map(bits) == color.map(bits) {
            return Ok(false);
        }
        // With a color of its own, all copies have the same material. When nobody else has
        // it, one change to it is enough.
        if let (Some(old), Some(new)) = (old, color)
            && let Some(material) = self.materials.find(&Some(bits(old)))
            && self.materials.users(material) == surface.shown().count()
            && self.materials.find(&Some(bits(new))).is_none()
        {
            target.set_material(material, color)?;
            self.materials.rename(material, Some(bits(new)));
            return Ok(false);
        }
        Ok(true)
    }

    fn material(&mut self, color: Option<Vec3>, target: &mut T) -> Result<T::Material, Error> {
        let key = color.map(bits);
        if let Some(known) = self.materials.find(&key) {
            return Ok(known);
        }
        let material = target.add_material(color)?;
        self.materials.add(key, material);
        Ok(material)
    }

    fn show(
        &mut self,
        surface: &mut Surface<T>,
        copy: usize,
        place: Option<Place>,
        target: &mut T,
    ) -> Result<(), Error> {
        let copy = &mut surface.copies[copy];
        let (Some(place), Some(shape)) = (place, surface.shape) else {
            return self.hide(copy, target);
        };
        let color = if surface.has_colors {
            None
        } else {
            surface.color.or(place.color)
        };
        let material = self.material(color, target)?;
        let placed = Placed {
            shape,
            material,
            to_world: place.to_world,
        };
        let answer = match *copy {
            Copy::Shown { object, .. } => target.set_object(object, placed).map(|()| object),
            _ => target.add_object(placed),
        };
        match refused(answer)? {
            Ok(object) => {
                self.materials.take(material);
                let before = mem::replace(copy, Copy::Shown { object, material });
                if let Copy::Shown { material, .. } = before {
                    self.materials.release(material);
                }
            }
            Err(why) => {
                self.hide(copy, target)?;
                *copy = Copy::Refused(why.into());
            }
        }
        Ok(())
    }

    fn hide(&mut self, copy: &mut Copy<T>, target: &mut T) -> Result<(), Error> {
        if let Copy::Shown { object, material } = mem::replace(copy, Copy::Hidden) {
            target.remove_object(object)?;
            self.materials.release(material);
        }
        Ok(())
    }

    /// Takes a thing out of sight, but keeps its shape, because people hide and show things
    /// again and again.
    pub fn hide_all(&mut self, path: &str, about: Topics, target: &mut T) -> Result<(), Error> {
        let Some(mut surface) = self.all.remove(path) else {
            return Ok(());
        };
        surface.note(about);
        surface.spot = None;
        for mut copy in mem::take(&mut surface.copies) {
            self.hide(&mut copy, target)?;
        }
        self.all.insert(path.to_owned(), surface);
        Ok(())
    }

    /// Takes a thing away with all its copies.
    pub fn remove(&mut self, path: &str, target: &mut T) -> Result<(), Error> {
        let Some(mut surface) = self.all.remove(path) else {
            return Ok(());
        };
        for copy in &mut surface.copies {
            self.hide(copy, target)?;
        }
        if let Some(shape) = surface.shape {
            self.shapes.release(shape);
        }
        Ok(())
    }

    /// Takes away the shapes and materials that nobody uses any more. This comes last,
    /// because the next thing may want what the one before has just given up.
    pub fn sweep(&mut self, target: &mut T) -> Result<(), Error> {
        for shape in self.shapes.take_unused() {
            target.remove_shape(shape)?;
        }
        for material in self.materials.take_unused() {
            target.remove_material(material)?;
        }
        Ok(())
    }

    /// Takes everything away, as far as it is there.
    pub fn clear(&mut self, target: &mut T) {
        for surface in self.all.values() {
            for (_, object) in surface.shown() {
                let _ = target.remove_object(object);
            }
        }
        for shape in self.shapes.ids() {
            let _ = target.remove_shape(shape);
        }
        for material in self.materials.ids() {
            let _ = target.remove_material(material);
        }
        *self = Self::default();
    }
}

impl<T: Target> Surface<T> {
    fn note(&mut self, about: Topics) {
        self.unread.shape |= about.shape;
        self.unread.primvars |= about.primvars;
    }

    pub fn is_hidden(&self) -> bool {
        self.spot.is_none()
    }

    /// The copies that are in the target, with their names there.
    pub fn shown(&self) -> impl Iterator<Item = (usize, T::Object)> {
        let copies = self.copies.iter().enumerate();
        copies.filter_map(|(number, copy)| match copy {
            Copy::Shown { object, .. } => Some((number, *object)),
            _ => None,
        })
    }

    /// The name of a copy in the target, if it is there.
    pub fn object(&self, copy: usize) -> Option<T::Object> {
        match self.copies.get(copy)? {
            Copy::Shown { object, .. } => Some(*object),
            _ => None,
        }
    }

    /// The copies that the renderer does not want, and why.
    pub fn refused(&self) -> impl Iterator<Item = (usize, &str)> {
        let copies = self.copies.iter().enumerate();
        copies.filter_map(|(number, copy)| match copy {
            Copy::Refused(why) => Some((number, &**why)),
            _ => None,
        })
    }

    /// What is not shown about it.
    pub fn missing(&self) -> impl Iterator<Item = &String> {
        self.shape_missing.iter().chain(&self.color_missing)
    }

    pub fn has_shape(&self) -> bool {
        self.shape.is_some()
    }

    fn read(&mut self, hydra: &bridge::Hydra, prim: &Prim, about: Topics) -> News {
        self.try_to_read(hydra, prim, about)
            .unwrap_or_else(|error| {
                let what = format!("It cannot be read and is left out: {error}.");
                (self.shape_missing, self.color_missing) = (vec![what], Vec::new());
                // Nothing is known, so the next change is a reason to read all of it.
                self.primvars = None;
                News::Everything(None, None)
            })
    }

    fn try_to_read(
        &mut self,
        hydra: &bridge::Hydra,
        prim: &Prim,
        about: Topics,
    ) -> Result<News, cxx::Exception> {
        let new = hydra.primvars(&prim.path)?;
        // Hydra often says that all of them could have changed when none has.
        let old = self.primvars.as_deref();
        let same = |name| old.is_some_and(|old| old.same(&new, name));
        let same_shape = !about.shape && same("points") && same("normals");
        let same_colors = same("displayColor") && same("displayOpacity");
        let primvars = &*self.primvars.insert(new);
        if same_shape && (same_colors || self.shape.is_none()) {
            return Ok(News::Nothing);
        }

        let (colors, missing) = color::display(primvars)?;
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
        if same_shape && !(is_mesh && has_colors) && !self.has_colors {
            return Ok(News::Color(color));
        }

        self.shape_missing.clear();
        let shape = if is_mesh {
            self.mesh(hydra.mesh(&prim.path)?, has_colors.then_some(colors))?
        } else {
            self.solid(&prim.kind, &hydra.solid(&prim.path)?)
        };
        if shape.is_none() {
            self.color_missing.clear();
        }
        Ok(News::Everything(shape, color))
    }

    fn mesh(
        &mut self,
        mut mesh: bridge::Mesh,
        mut colors: Option<bridge::Values>,
    ) -> Result<Option<Shape>, cxx::Exception> {
        let primvars = self.primvars.as_ref().expect("they were just read");
        let missing = &mut self.shape_missing;
        if mesh.points_are_computed {
            missing.push(
                "A skeleton or another calculation moves its points. It is left out.".to_owned(),
            );
            return Ok(None);
        }
        let mut points = bytemuck::cast_slice(&primvars.triples("points")?.numbers).to_vec();
        let (mut normals, mut why_not) = (None, String::new());
        if mesh.smoothing != "none" && !mesh.shows_cage {
            let indices = primvars.indices("displayColor");
            let given = colors.as_ref().map(|values| Given {
                name: "colors",
                width: 3,
                values,
                indices: &indices,
            });
            match smooth::smooth(&mesh, &points, given.as_slice()) {
                // From here on it is a mesh like any other.
                Ok(mut smooth) => {
                    (mesh, points) = (smooth.mesh, smooth.points);
                    normals = Some(Values::Points(smooth.normals));
                    let new = smooth.values.pop();
                    colors = new.and_then(|new| fitting(new.map(Some), &mut self.color_missing));
                    missing.append(&mut smooth.missing);
                }
                Err(what) => why_not = format!(", but {what}"),
            }
        }
        let cut = match Cut::new(&mesh, &points) {
            Ok(cut) => cut,
            Err(what) => {
                missing.push(format!("{what} It is left out."));
                return Ok(None);
            }
        };
        if cut.triangles.is_empty() {
            // Without faces there is nothing to see, so nothing is missing.
            return Ok(None);
        }
        let normals = if normals.is_some() {
            normals
        } else if mesh.smoothing == "none" {
            let mut normals = primvars.triples("normals")?;
            for normal in bytemuck::cast_slice_mut::<f32, Vec3>(&mut normals.numbers) {
                *normal = normal.normalize_or_zero();
            }
            fitting(cut.spread("normals", &normals), missing)
        } else {
            // Smoothing gives the surface its normals. USD ignores all others.
            missing.push(format!(
                "It is to be smoothed (`{}`){why_not}. The cage that controls it is shown.",
                mesh.smoothing
            ));
            None
        };
        let colors = colors.map(|colors| cut.spread("colors", &colors));
        let colors = colors.and_then(|colors| fitting(colors, &mut self.color_missing));
        Ok(Some(Shape {
            points,
            triangles: cut.triangles,
            normals,
            colors,
        }))
    }

    fn solid(&mut self, kind: &str, solid: &bridge::Solid) -> Option<Shape> {
        if !solids::has_lengths(solid) {
            let what = "One of its sizes is not a length. It is left out.";
            self.shape_missing.push(what.to_owned());
            return None;
        }
        // A ball with a radius of zero, for example, has nothing to see.
        Some(solids::triangles(kind, solid)).filter(solids::has_area)
    }
}

/// Values that do not fit are listed and not used.
fn fitting<T>(values: Result<Option<T>, String>, missing: &mut Vec<String>) -> Option<T> {
    values.unwrap_or_else(|what| {
        missing.push(what);
        None
    })
}

fn bits(color: Vec3) -> [u32; 3] {
    color.to_array().map(f32::to_bits)
}

/// Two numbers that only equal shapes share. By chance, others would do so once in more
/// shapes than all computers can hold.
pub fn fingerprint(shape: &Shape) -> [u64; 2] {
    let mut print = [0, 1];
    let mut add = |kind: u64, bytes: &[u8]| {
        let head = [kind, bytes.len() as u64];
        print = bridge::fingerprint(bytemuck::bytes_of(&head), print);
        print = bridge::fingerprint(bytes, print);
    };
    add(0, bytemuck::cast_slice(&shape.points));
    add(0, bytemuck::cast_slice(&shape.triangles));
    for values in [&shape.normals, &shape.colors] {
        match values {
            None => add(0, &[]),
            Some(Values::Everywhere(value)) => add(1, bytemuck::bytes_of(value)),
            Some(Values::Triangles(values)) => add(2, bytemuck::cast_slice(values)),
            Some(Values::Points(values)) => add(3, bytemuck::cast_slice(values)),
            Some(Values::Corners(values)) => add(4, bytemuck::cast_slice(values)),
        }
    }
    print
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn different_shapes_have_different_fingerprints() {
        let shape = Shape {
            points: vec![Vec3::ZERO, Vec3::X, Vec3::Y],
            triangles: vec![[0, 1, 2]],
            normals: None,
            colors: None,
        };
        let with = |change: &dyn Fn(&mut Shape)| {
            let mut shape = shape.clone();
            change(&mut shape);
            fingerprint(&shape)
        };
        assert_eq!(fingerprint(&shape), with(&|_| ()));
        let each = || vec![Vec3::Z; 3];
        let prints = [
            fingerprint(&shape),
            with(&|shape| shape.points[1].x = 2.0),
            with(&|shape| shape.points.push(Vec3::Z)),
            with(&|shape| shape.triangles[0] = [0, 2, 1]),
            with(&|shape| shape.normals = Some(Values::Points(each()))),
            with(&|shape| shape.colors = Some(Values::Points(each()))),
            with(&|shape| shape.colors = Some(Values::Triangles(each()))),
            with(&|shape| shape.colors = Some(Values::Corners(vec![[Vec3::Z; 3]]))),
            with(&|shape| shape.colors = Some(Values::Everywhere(Vec3::Z))),
        ];
        for half in [0, 1] {
            let mut halves = prints.map(|print| print[half]);
            halves.sort_unstable();
            assert!(halves.windows(2).all(|pair| pair[0] != pair[1]));
        }
    }
}
