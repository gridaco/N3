//! Meshes and solids with their materials and copies, on the way from Hydra to a target.

mod reading;

use std::collections::{HashMap, HashSet};
use std::mem;
use std::rc::Rc;
use std::sync::Arc;

use cxx::UniquePtr;
use glam::{DAffine3, Vec3, Vec4Swizzles};
use n3_render::Error;

use crate::bridge::{self, Primvars, Topics};
use crate::copies::{Passed, Spot};
use crate::material::Wants;
use crate::materials::{Materials, bits};
use crate::scene::{NamedValues, Shape, Values};
use crate::shared::{Shared, remove_all};
use crate::target::{Placed, Target, if_there, refused};
use crate::things::Visit;
use crate::values::DISPLAY_COLOR;

/// Everything that has a surface, by where Hydra keeps it.
pub struct Surfaces<T: Target> {
    all: HashMap<String, Surface<T>>,
    /// Equal shapes are the same one, by their fingerprint. Hydra repeats a prototype for
    /// every instancer that uses it, and files repeat shapes on their own.
    shapes: Shared<[u64; 2], T::Shape>,
    /// Nobody uses these any more, but they may still be in the target.
    retired: Vec<T::Shape>,
    pub materials: Materials<T>,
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
    /// What its shapes and its color were made from.
    primvars: Option<UniquePtr<Primvars>>,
    /// The first one has all faces that belong to no part of the mesh.
    pieces: Vec<Piece<T>>,
    /// The one color of all of it. Without one, its copies may bring theirs.
    color: Option<Vec3>,
    /// What is not shown about the shape.
    shape_missing: Vec<String>,
    /// What is not shown about the colors.
    color_missing: Vec<String>,
}

/// All faces that have the same material.
struct Piece<T: Target> {
    /// Where Hydra keeps the material. Empty without one.
    material: String,
    /// The parts of the mesh whose faces these are.
    parts: Vec<String>,
    /// What the material wants to know about the shape. Nothing when there is no material
    /// that can be shown, and only the color counts.
    wants: Option<Rc<Wants>>,
    /// Which of these values the shape does not have. Its copies may bring them.
    lacks: Vec<Arc<str>>,
    /// `None` when there is nothing to see, or when it cannot be shown.
    shape: Option<T::Shape>,
    /// Only the color counts, and it changes along the surface, so it is part of the shape.
    has_colors: bool,
    copies: Vec<Copy<T>>,
}

/// What became of a copy.
enum Copy<T: Target> {
    Hidden,
    Shown {
        object: T::Object,
        /// Its material, unless it is one that the scene has.
        made: Option<T::Material>,
    },
    /// The renderer does not want it, for this reason.
    Refused(Box<str>),
}

/// What reading a surface again has brought.
enum News {
    Nothing,
    /// The one color of all of it.
    Color(Option<Vec3>),
    /// All of it: a shape for each piece, or none where there is nothing to see.
    Everything(Vec<Option<Shape>>, Option<Vec3>),
}

impl<T: Target> Default for Surface<T> {
    fn default() -> Self {
        Self {
            spot: None,
            unread: Topics::ALL,
            primvars: None,
            pieces: Vec::new(),
            color: None,
            shape_missing: Vec::new(),
            color_missing: Vec::new(),
        }
    }
}

impl<T: Target> Surfaces<T> {
    /// `to_ours` leads from the scene's world to meters with Y up, and `meters` is how long
    /// one unit is.
    pub fn new(to_ours: DAffine3, meters: f64) -> Self {
        Self {
            all: HashMap::new(),
            shapes: Shared::default(),
            retired: Vec::new(),
            materials: Materials::new(to_ours, meters),
            #[cfg(test)]
            shapes_read: 0,
        }
    }

    pub fn get(&self, path: &str) -> Option<&Surface<T>> {
        self.all.get(path)
    }

    pub fn iter(&self) -> impl Iterator<Item = (&String, &Surface<T>)> {
        self.all.iter()
    }

    /// Those that have one of these materials.
    pub fn with<'a>(&'a self, materials: &'a HashSet<&str>) -> impl Iterator<Item = &'a String> {
        let has_one = |surface: &Surface<T>| materials.iter().any(|path| surface.has(path));
        let all = self.all.iter();
        all.filter(move |(_, surface)| has_one(surface))
            .map(|(path, _)| path)
    }

    /// Follows a change: reads again what is out of date, and passes it on.
    pub fn refresh(&mut self, visit: &Visit, target: &mut T) -> Result<(), Error> {
        let path = &visit.prim.path;
        let mut surface = self.all.remove(path).unwrap_or_default();
        surface.note(visit.about);
        let done = self.follow(&mut surface, visit, target);
        // Also when it failed: this is how we know what is in the target.
        self.all.insert(path.clone(), surface);
        done
    }

    fn follow(
        &mut self,
        surface: &mut Surface<T>,
        visit: &Visit,
        target: &mut T,
    ) -> Result<(), Error> {
        let mut tell = self.follow_materials(surface, visit, target)?;
        let news = match mem::take(&mut surface.unread) {
            Topics {
                shape: false,
                primvars: false,
                faces: false,
                ..
            } => News::Nothing,
            about => surface.read(visit, about),
        };
        #[cfg(test)]
        if let News::Everything(..) = news {
            self.shapes_read += 1;
        }
        self.send(surface, news, visit, &mut tell, target)
    }

    /// Finds out which pieces there are and what their materials want. Says for each piece
    /// whether its copies have to be told.
    fn follow_materials(
        &mut self,
        surface: &mut Surface<T>,
        visit: &Visit,
        target: &mut T,
    ) -> Result<Vec<bool>, Error> {
        let groups = group(visit);
        // First the new ones and then the old ones, so that nothing is read twice.
        let mut wants = Vec::with_capacity(groups.len());
        for (material, _) in &groups {
            wants.push(if material.is_empty() {
                None
            } else {
                self.materials.take(material, visit.hydra, target)?
            });
        }
        let was_shown = !surface.is_hidden();
        for piece in surface.pieces.iter().filter(|piece| piece.has_material()) {
            self.materials.release(&piece.material, was_shown);
        }
        // The faces of a part that is gone now belong to another piece.
        surface.unread.faces |= surface.pieces.len() != groups.len();
        let copies = surface.pieces.first().map_or(0, |piece| piece.copies.len());
        while surface.pieces.len() > groups.len() {
            let gone = surface.pieces.last_mut().expect("there are too many");
            for copy in &mut gone.copies {
                self.hide(copy, target)?;
            }
            if let Some(shape) = gone.shape {
                self.shapes.release(shape);
            }
            surface.pieces.pop();
        }
        surface
            .pieces
            .resize_with(groups.len(), || Piece::new(copies));

        let mut tell = Vec::with_capacity(groups.len());
        let known = surface.pieces.iter_mut().zip(groups).zip(wants);
        for ((piece, (material, parts)), wants) in known {
            tell.push(piece.material != material || piece.wants.is_some() != wants.is_some());
            surface.unread.faces |= piece.parts != parts || piece.wants != wants;
            (piece.material, piece.parts, piece.wants) = (material, parts, wants);
        }
        Ok(tell)
    }

    fn send(
        &mut self,
        surface: &mut Surface<T>,
        news: News,
        visit: &Visit,
        tell: &mut [bool],
        target: &mut T,
    ) -> Result<(), Error> {
        let Visit { found, now, .. } = visit;
        let copies = found.since(surface.spot.as_ref(), *now);
        surface.spot = Some(found.spot.clone());
        match news {
            News::Nothing => {}
            News::Color(color) => self.set_color(surface, color, tell, target)?,
            News::Everything(shapes, color) => {
                let missing = &mut surface.shape_missing;
                for ((piece, shape), tell) in surface.pieces.iter_mut().zip(shapes).zip(&mut *tell)
                {
                    let named = shape.as_ref().and_then(|shape| shape.named(DISPLAY_COLOR));
                    let has_colors = piece.wants.is_none() && named.is_some();
                    *tell |= mem::replace(&mut piece.has_colors, has_colors) != has_colors;
                    let lacks = piece.lacks(shape.as_ref());
                    *tell |= lacks != piece.lacks;
                    piece.lacks = lacks;
                    *tell |= self.set_shape(piece, shape, missing, target)?;
                }
                self.set_color(surface, color, tell, target)?;
            }
        }
        let count = found.copies.len();
        let is_everywhere = tell.iter().any(|&tell| tell);
        let places = found.lookup(if is_everywhere {
            count
        } else {
            copies.changed.len()
        });
        for (piece, &tell) in surface.pieces.iter_mut().zip(&*tell) {
            if let Some(before) = &copies.before {
                let mut stays = vec![false; piece.copies.len()];
                before.iter().flatten().for_each(|&copy| stays[copy] = true);
                for (copy, stays) in piece.copies.iter_mut().zip(stays) {
                    if !stays {
                        self.hide(copy, target)?;
                    }
                }
                let mut take = |copy: &Option<usize>| match copy {
                    Some(copy) => mem::replace(&mut piece.copies[*copy], Copy::Hidden),
                    None => Copy::Hidden,
                };
                piece.copies = before.iter().map(&mut take).collect();
            }
            let (color, passed) = (surface.color, &visit.passed);
            if tell {
                for copy in 0..piece.copies.len() {
                    self.show(piece, color, copy, places.at(copy), passed, target)?;
                }
            } else {
                for &copy in &copies.changed {
                    self.show(piece, color, copy, places.at(copy), passed, target)?;
                }
            }
        }
        Ok(())
    }

    /// Says whether the copies have to be told.
    fn set_shape(
        &mut self,
        piece: &mut Piece<T>,
        shape: Option<Shape>,
        missing: &mut Vec<String>,
        target: &mut T,
    ) -> Result<bool, Error> {
        let old = piece.shape;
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
                answer.map_err(|why| missing.push(why)).ok()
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
        piece.shape = new;
        Ok(true)
    }

    /// Marks the pieces whose copies have to be told.
    fn set_color(
        &mut self,
        surface: &mut Surface<T>,
        color: Option<Vec3>,
        tell: &mut [bool],
        target: &mut T,
    ) -> Result<(), Error> {
        let old = mem::replace(&mut surface.color, color);
        if old.map(bits) == color.map(bits) {
            return Ok(());
        }
        // With a color of its own, all copies have the same material.
        if let (Some(old), Some(new)) = (old, color) {
            let colored = surface.pieces.iter().filter(|piece| piece.wants.is_none());
            let copies = colored.flat_map(|piece| &piece.copies);
            let has_one = |copy: &&Copy<T>| matches!(copy, Copy::Shown { made: Some(_), .. });
            let users = copies.filter(has_one).count();
            if self.materials.recolor(old, new, users, target)? {
                return Ok(());
            }
        }
        for (piece, tell) in surface.pieces.iter().zip(tell) {
            *tell |= piece.wants.is_none();
        }
        Ok(())
    }

    fn show(
        &mut self,
        piece: &mut Piece<T>,
        color: Option<Vec3>,
        copy: usize,
        to_world: Option<DAffine3>,
        passed: &Passed,
        target: &mut T,
    ) -> Result<(), Error> {
        let (Some(to_world), Some(shape)) = (to_world, piece.shape) else {
            return self.hide(&mut piece.copies[copy], target);
        };
        let materials = &mut self.materials;
        let brought = piece.lacks.iter().filter_map(|name| {
            let value = passed.value(name, copy)?;
            Some((name.clone(), value))
        });
        let brought: Vec<_> = brought.collect();
        let (material, made) = if piece.wants.is_some() && brought.is_empty() {
            (materials.id(&piece.material, target)?, None)
        } else {
            let made = if piece.wants.is_some() {
                materials.with(&piece.material, &brought, target)?
            } else if piece.has_colors {
                materials.matte(None, target)?
            } else {
                let its_own = || Some(passed.value(DISPLAY_COLOR, copy)?.xyz());
                materials.matte(color.or_else(its_own), target)?
            };
            (made, Some(made))
        };
        let placed = Placed {
            shape,
            material,
            to_world,
        };
        let copy = &mut piece.copies[copy];
        let answer = match *copy {
            Copy::Shown { object, .. } => target.set_object(object, placed).map(|()| object),
            _ => target.add_object(placed),
        };
        match refused(answer)? {
            Ok(object) => {
                if let Some(made) = made {
                    self.materials.take_made(made);
                }
                let before = mem::replace(copy, Copy::Shown { object, made });
                if let Copy::Shown {
                    made: Some(made), ..
                } = before
                {
                    self.materials.release_made(made);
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
        if let Copy::Shown { object, made } = *copy {
            target.remove_object(object)?;
            if let Some(made) = made {
                self.materials.release_made(made);
            }
        }
        *copy = Copy::Hidden;
        Ok(())
    }

    fn hide_copies(&mut self, surface: &mut Surface<T>, target: &mut T) -> Result<(), Error> {
        for piece in &mut surface.pieces {
            for copy in &mut piece.copies {
                self.hide(copy, target)?;
            }
            piece.copies.clear();
        }
        Ok(())
    }

    /// Takes a thing out of sight, but keeps its shapes and materials, because people hide
    /// and show things again and again.
    pub fn hide_all(&mut self, path: &str, about: Topics, target: &mut T) -> Result<(), Error> {
        let Some(mut surface) = self.all.remove(path) else {
            return Ok(());
        };
        surface.note(about);
        if surface.spot.take().is_some() {
            for piece in surface.pieces.iter().filter(|piece| piece.has_material()) {
                self.materials.hide(&piece.material);
            }
        }
        let done = self.hide_copies(&mut surface, target);
        self.all.insert(path.to_owned(), surface);
        done
    }

    /// Takes a thing away with all its copies.
    pub fn remove(&mut self, path: &str, target: &mut T) -> Result<(), Error> {
        let Some(mut surface) = self.all.remove(path) else {
            return Ok(());
        };
        if let Err(error) = self.hide_copies(&mut surface, target) {
            self.all.insert(path.to_owned(), surface);
            return Err(error);
        }
        for piece in &surface.pieces {
            if piece.has_material() {
                self.materials
                    .release(&piece.material, !surface.is_hidden());
            }
            if let Some(shape) = piece.shape {
                self.shapes.release(shape);
            }
        }
        Ok(())
    }

    /// Takes away the shapes and materials that nobody uses any more. This comes last,
    /// because the next thing may want what the one before has just given up.
    pub fn sweep(&mut self, target: &mut T) -> Result<(), Error> {
        self.retired.extend(self.shapes.take_unused());
        remove_all(&mut self.retired, |shape| target.remove_shape(shape))?;
        self.materials.sweep(target)
    }

    /// Takes everything away, as far as it is there.
    pub fn clear(&self, target: &mut T) -> Result<(), Error> {
        for (_, object) in self.all.values().flat_map(Surface::shown) {
            if_there(target.remove_object(object))?;
        }
        for shape in self.shapes.ids().chain(self.retired.iter().copied()) {
            if_there(target.remove_shape(shape))?;
        }
        self.materials.clear(target)
    }
}

impl<T: Target> Piece<T> {
    fn new(copies: usize) -> Self {
        Self {
            material: String::new(),
            parts: Vec::new(),
            wants: None,
            lacks: Vec::new(),
            shape: None,
            has_colors: false,
            copies: (0..copies).map(|_| Copy::Hidden).collect(),
        }
    }

    fn lacks(&self, shape: Option<&Shape>) -> Vec<Arc<str>> {
        let (Some(wants), Some(shape)) = (&self.wants, shape) else {
            return Vec::new();
        };
        let values = wants.values.iter();
        values
            .filter(|name| shape.named(name).is_none())
            .cloned()
            .collect()
    }

    fn has_material(&self) -> bool {
        !self.material.is_empty()
    }
}

/// The materials of a thing, and which parts of it have each of them. The first is its own,
/// which all faces have that are in none of its parts.
fn group(visit: &Visit) -> Vec<(String, Vec<String>)> {
    let own = visit.prim.material.clone();
    let mut groups = vec![(own, Vec::new())];
    for part in &visit.parts {
        let known = groups
            .iter_mut()
            .find(|(material, _)| *material == part.material);
        let part_path = part.path.clone();
        match known {
            Some((_, parts)) => parts.push(part_path),
            None => groups.push((part.material.clone(), vec![part_path])),
        }
    }
    if groups.len() == 1 {
        // All of it looks the same, so nobody has to find out which faces are where.
        groups[0].1.clear();
    }
    groups
}

impl<T: Target> Surface<T> {
    fn note(&mut self, about: Topics) {
        self.unread.shape |= about.shape;
        self.unread.primvars |= about.primvars;
        self.unread.faces |= about.faces;
    }

    pub fn is_hidden(&self) -> bool {
        self.spot.is_none()
    }

    /// Everything of it that is in the target: which copy it is, and its name there.
    pub fn shown(&self) -> impl Iterator<Item = (usize, T::Object)> {
        self.shown_by_piece()
            .map(|(_, copy, object)| (copy, object))
    }

    /// The same, with the place in Hydra of each material, which is empty without one.
    pub fn shown_by_piece(&self) -> impl Iterator<Item = (&str, usize, T::Object)> {
        self.pieces.iter().flat_map(|piece| {
            let copies = piece.copies.iter().enumerate();
            copies.filter_map(|(number, copy)| match copy {
                Copy::Shown { object, .. } => Some((piece.material.as_str(), number, *object)),
                _ => None,
            })
        })
    }

    /// The names in the target of what there is of a copy.
    pub fn objects(&self, copy: usize) -> impl Iterator<Item = T::Object> {
        self.pieces
            .iter()
            .filter_map(move |piece| match piece.copies.get(copy)? {
                Copy::Shown { object, .. } => Some(*object),
                _ => None,
            })
    }

    /// The copies that the renderer does not want, and why.
    pub fn refused(&self) -> impl Iterator<Item = (usize, &str)> {
        let count = self.pieces.first().map_or(0, |piece| piece.copies.len());
        (0..count).filter_map(|copy| {
            let mut pieces = self.pieces.iter();
            pieces.find_map(|piece| match piece.copies.get(copy)? {
                Copy::Refused(why) => Some((copy, &**why)),
                _ => None,
            })
        })
    }

    /// What is not shown about it.
    pub fn missing(&self) -> impl Iterator<Item = &String> {
        self.shape_missing.iter().chain(&self.color_missing)
    }

    pub fn has_shape(&self) -> bool {
        self.pieces.iter().any(|piece| piece.shape.is_some())
    }

    /// How many shapes it keeps.
    #[cfg(test)]
    pub fn shapes(&self) -> usize {
        let shapes = self.pieces.iter().filter(|piece| piece.shape.is_some());
        shapes.count()
    }

    /// Whether some of its faces have this material.
    pub fn has(&self, material: &str) -> bool {
        self.pieces.iter().any(|piece| piece.material == material)
    }

    /// Where Hydra keeps the materials of all that can be seen of it.
    pub fn materials(&self) -> impl Iterator<Item = &str> {
        let seen = self.pieces.iter().filter(|piece| piece.shape.is_some());
        seen.map(|piece| piece.material.as_str())
            .filter(|material| !material.is_empty())
    }
}

/// Two numbers that only equal shapes share. By chance, others would do so once in more
/// shapes than all computers can hold.
pub fn fingerprint(shape: &Shape) -> [u64; 2] {
    let mut print = Fingerprint([0, 1]);
    print.add(0, bytemuck::cast_slice(&shape.points));
    print.add(0, bytemuck::cast_slice(&shape.triangles));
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
    print.0
}

struct Fingerprint([u64; 2]);

impl Fingerprint {
    fn add(&mut self, kind: u64, bytes: &[u8]) {
        let head = [kind, bytes.len() as u64];
        self.0 = bridge::fingerprint(bytemuck::bytes_of(&head), self.0);
        self.0 = bridge::fingerprint(bytes, self.0);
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

#[cfg(test)]
mod tests {
    use glam::Vec4;

    use super::*;

    #[test]
    fn different_shapes_have_different_fingerprints() {
        let shape = Shape {
            points: vec![Vec3::ZERO, Vec3::X, Vec3::Y],
            triangles: vec![[0, 1, 2]],
            normals: None,
            named: Vec::new(),
        };
        let with = |change: &dyn Fn(&mut Shape)| {
            let mut shape = shape.clone();
            change(&mut shape);
            fingerprint(&shape)
        };
        let named = |name: &str, values: NamedValues| {
            with(&|shape| shape.named.push((name.into(), values.clone())))
        };
        assert_eq!(fingerprint(&shape), with(&|_| ()));
        let each = || vec![Vec3::Z; 3];
        let prints = [
            fingerprint(&shape),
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
        ];
        for half in [0, 1] {
            let mut halves = prints.map(|print| print[half]);
            halves.sort_unstable();
            assert!(halves.windows(2).all(|pair| pair[0] != pair[1]));
        }
    }
}
