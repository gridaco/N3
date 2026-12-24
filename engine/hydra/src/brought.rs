//! Values that come with the copies of a thing, for what its shape does not say itself.
//!
//! A point instancer has lists of them. A native instance is a thing in the scene, and what
//! it has goes for everything in it.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use cxx::UniquePtr;
use glam::Vec4;

use crate::bridge::{self, Primvars};
use crate::color;
use crate::difference::compare;
use crate::values::{self, DISPLAY_COLOR, DISPLAY_OPACITY, called};

/// The values that a point instancer has for its copies, under the names that somebody asks
/// for.
#[derive(Default)]
pub struct Brought {
    from: Option<UniquePtr<Primvars>>,
    all: BTreeMap<Arc<str>, Given>,
}

/// The values of one name.
#[derive(Default)]
struct Given {
    /// One for all copies, or one for each. Empty when they bring none.
    values: Vec<Vec4>,
    one_each: bool,
    /// What about them is not shown.
    missing: Vec<String>,
}

impl Brought {
    /// Adds the entries that are different. Says whether all are. `asked` has at least the
    /// names of the last time.
    pub fn refresh(
        &mut self,
        hydra: &bridge::Hydra,
        instancer: &str,
        asked: &BTreeSet<Arc<str>>,
        changed: &mut Vec<usize>,
    ) -> Result<bool, cxx::Exception> {
        let names = names(asked);
        let new = hydra.primvars(instancer, &names)?;
        let old = self.from.take();
        let new = &*self.from.insert(new);
        // Hydra often says that all of them could have changed, when a list has.
        let same = |old: &Primvars| names.iter().all(|name| old.same(new, name));
        if old.is_some_and(|old| same(&old)) {
            return Ok(false);
        }
        let mut all = false;
        for name in asked {
            let given = Given::read(new, name);
            let old = self.all.insert(name.clone(), given).unwrap_or_default();
            let new = &self.all[name];
            all |= if old.one_each && new.one_each {
                compare(&old.values, &new.values, 1, changed)
            } else {
                old.values != new.values
            };
        }
        Ok(all)
    }

    /// What a copy has under this name, filled up to four numbers as the renderer does it
    /// with the values of a shape. `count` is how many copies there are.
    pub fn value(&self, name: &str, entry: usize, count: usize) -> Option<Vec4> {
        let given = self.all.get(name)?;
        if !given.one_each {
            given.values.first().copied()
        } else if given.fits(count) {
            given.values.get(entry).copied()
        } else {
            None
        }
    }

    /// The names whose values cannot be used, because their number is wrong.
    pub fn unfit(&self, count: usize) -> Vec<Arc<str>> {
        let unfit = self.all.iter().filter(|(_, given)| !given.fits(count));
        unfit.map(|(name, _)| name.clone()).collect()
    }

    /// What is not shown about the values under these names.
    pub fn missing(&self, count: usize, wanted: &BTreeSet<Arc<str>>) -> Vec<String> {
        let mut missing = Vec::new();
        for (name, given) in self.all.iter().filter(|(name, _)| wanted.contains(*name)) {
            missing.extend(given.missing.iter().cloned());
            if !given.fits(count) {
                let has = given.values.len();
                missing.push(format!(
                    "It has {has} {}, but needs {count}. They are not used.",
                    called(name)
                ));
            }
        }
        missing
    }
}

/// The values that a native instance has for everything in it, under the names that somebody
/// asks for.
#[derive(Debug, Default, PartialEq)]
pub struct HandedDown {
    values: Vec<(Arc<str>, Vec4)>,
    /// What is not shown about them, with the name of the value.
    pub missing: Vec<(Arc<str>, String)>,
}

impl HandedDown {
    /// Hydra also has lists with the values of all instances, but not what color space each
    /// of them is in.
    pub fn read(hydra: &bridge::Hydra, instance: &str, asked: &BTreeSet<Arc<str>>) -> Self {
        let mut all = Self::default();
        let primvars = match hydra.primvars(instance, &names(asked)) {
            Ok(primvars) => primvars,
            Err(error) => {
                let what = format!("What it hands down cannot be read: {error}.");
                let names = asked.iter().cloned();
                all.missing.extend(names.map(|name| (name, what.clone())));
                return all;
            }
        };
        for name in asked {
            let given = Given::read(&primvars, name);
            // USD only hands down what is one for all.
            if !given.one_each {
                let value = given.values.first().map(|value| (name.clone(), *value));
                all.values.extend(value);
                let missing = given.missing.into_iter();
                all.missing.extend(missing.map(|what| (name.clone(), what)));
            }
        }
        all
    }

    pub fn value(&self, name: &str) -> Option<Vec4> {
        let mut values = self.values.iter();
        Some(values.find(|(known, _)| **known == *name)?.1)
    }
}

/// What to read for them. A color also has to say how solid it is.
fn names(asked: &BTreeSet<Arc<str>>) -> Vec<&str> {
    let names = asked.iter().map(|name| &**name);
    names.chain([DISPLAY_OPACITY]).collect()
}

impl Given {
    fn read(primvars: &Primvars, name: &str) -> Self {
        let mut missing = Vec::new();
        let mut values = if name == DISPLAY_COLOR {
            let (colors, what) = color::display(primvars);
            missing = what;
            colors
        } else {
            values::read(primvars, name, &mut missing)
        };
        let is_constant = values.spread == "constant";
        let count = values.numbers.len() / values.width.max(1);
        if is_constant && count != 1 {
            missing.push(format!(
                "It has {count} {}, but needs 1. They are not used.",
                called(name)
            ));
            values = bridge::Values::default();
        }
        let filled = |numbers: &[f32]| match *numbers {
            [x] => Vec4::splat(x),
            [x, y] => Vec4::new(x, y, 0.0, 1.0),
            [x, y, z] => Vec4::new(x, y, z, 1.0),
            _ => Vec4::from_slice(numbers),
        };
        Self {
            values: values
                .numbers
                .chunks(values.width.max(1))
                .map(filled)
                .collect(),
            one_each: !is_constant && !values.spread.is_empty(),
            missing,
        }
    }

    /// Whether there are as many as needed.
    fn fits(&self, count: usize) -> bool {
        !self.one_each || self.values.len() == count
    }
}
