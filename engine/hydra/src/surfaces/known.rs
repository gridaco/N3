//! Remembers what has become of meshes, so that equal ones are worked out once.

use std::collections::HashMap;
use std::rc::{Rc, Weak};
use std::sync::Arc;

use super::making::Made;
use crate::fingerprint::{Print, of_shape};
use crate::scene::Shape;

/// What has become of a mesh or a solid. The shapes themselves are in the target.
#[derive(Default)]
pub struct Known {
    /// The fingerprint of what it was made from. Without one, nobody finds it again.
    from: Option<Print>,
    /// For each piece the fingerprint of its shape, and the names of the values on it. `None`
    /// where there is nothing to see.
    pub shapes: Vec<Option<(Print, Vec<Arc<str>>)>>,
    /// What is not as the file wants it.
    pub shape_missing: Vec<String>,
    pub color_missing: Vec<String>,
}

impl Known {
    /// Keeps the shapes apart, because they go to the target.
    pub fn of(from: Option<Print>, made: Made) -> (Self, Vec<Option<Shape>>) {
        let known = |shape: &Shape| {
            let names = shape.named.iter().map(|(name, _)| Arc::clone(name));
            (of_shape(shape), names.collect())
        };
        let shapes = made.shapes.iter().map(|shape| shape.as_ref().map(known));
        let known = Self {
            from,
            shapes: shapes.collect(),
            shape_missing: made.shape_missing,
            color_missing: made.color_missing,
        };
        (known, made.shapes)
    }

    /// Nothing to see in any of the pieces.
    pub fn nothing(pieces: usize) -> Self {
        Self {
            shapes: vec![None; pieces],
            ..Self::default()
        }
    }
}

/// Everything that somebody uses, by the fingerprint of what it was made from.
#[derive(Default)]
pub struct Memory {
    all: HashMap<Print, Weak<Known>>,
    /// These wait for the end of an update, because the next thing may want what the one
    /// before has just given up.
    given_up: Vec<Rc<Known>>,
}

impl Memory {
    /// What was made from the same before, as long as all of its shapes are still in the
    /// target.
    pub fn find(&self, from: &Print, is_there: impl Fn(&Print) -> bool) -> Option<Rc<Known>> {
        let known = self.all.get(from)?.upgrade()?;
        let mut shapes = known.shapes.iter().flatten();
        shapes.all(|(shape, _)| is_there(shape)).then_some(known)
    }

    pub fn add(&mut self, known: &Rc<Known>) {
        if let Some(from) = known.from {
            self.all.insert(from, Rc::downgrade(known));
        }
    }

    pub fn give_up(&mut self, known: Rc<Known>) {
        self.given_up.push(known);
    }

    /// Forgets what nobody uses any more.
    pub fn sweep(&mut self) {
        for known in std::mem::take(&mut self.given_up) {
            let Some(from) = known.from else {
                continue;
            };
            drop(known);
            // Something newer may have the same fingerprint.
            let is_unused = |known: &Weak<Known>| known.strong_count() == 0;
            if self.all.get(&from).is_some_and(is_unused) {
                self.all.remove(&from);
            }
        }
    }

    #[cfg(test)]
    pub fn unused<'a>(&self, used: impl Iterator<Item = &'a Known>) -> usize {
        let used: std::collections::HashSet<Print> = used.filter_map(|known| known.from).collect();
        self.all.keys().filter(|from| !used.contains(*from)).count()
    }
}
