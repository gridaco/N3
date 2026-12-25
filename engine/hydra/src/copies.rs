//! Where things are when they appear more than once.
//!
//! Hydra describes a copied thing once, as part of a prototype, and names the instancer
//! that makes the copies. The instancer has lists with an entry for each copy, and can
//! itself be part of another prototype, to any depth. So the copies of a prototype are
//! all pairs of a copy of the instancer and an entry in its lists, and a million of them
//! fit into a few thousand entries.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::Arc;

use cxx::UniquePtr;
use glam::{DAffine3, DMat3, DQuat, DVec3, Vec3, Vec4};

use crate::bridge::{self, Topics};
use crate::brought::{Brought, HandedDown};
use crate::difference::{Difference, compare};
use crate::name::{Layout, Name};
use crate::units::{affine, shrinks_to_a_point, usable};

/// Where a thing is, apart from how often and where its prototype is.
#[derive(Debug, Clone, PartialEq)]
pub struct Spot {
    /// Where Hydra keeps the instancer and the prototype. Empty for what is there once.
    pub instancer: String,
    pub prototype: String,
    /// From the thing to its prototype, or to the world.
    pub inside: DAffine3,
}

/// Where a thing is, with all its copies.
pub struct Found<'a> {
    pub copies: Copies<'a>,
    pub spot: Spot,
    pub name: Name,
}

impl Found<'_> {
    /// Where the copies are that are shown.
    pub fn places(&self) -> impl Iterator<Item = (usize, DAffine3)> {
        let places = self.lookup(self.copies.len());
        (0..self.copies.len()).filter_map(move |copy| Some((copy, places.at(copy)?)))
    }

    /// Makes something for every copy that is shown, from its name and its place. What is
    /// wrong with one of them is wrong with all, so then there are none.
    pub fn each<Made>(
        &self,
        make: impl Fn(String, DAffine3) -> Result<Made, &'static str>,
    ) -> Result<Vec<(usize, Made)>, String> {
        self.places()
            .map(|(copy, to_world)| Ok((copy, make(self.name.text(copy), to_world)?)))
            .collect::<Result<_, &str>>()
            .map_err(|what| format!("{what} It is left out."))
    }

    /// The first copy that is shown, if any is.
    pub fn first_shown(&self) -> Option<usize> {
        let places = self.lookup(1);
        (0..self.copies.len()).find(|&copy| places.at(copy).is_some())
    }

    /// Prepares to look up about as many places as `count`.
    pub fn lookup(&self, count: usize) -> Places<'_> {
        Places {
            inside: self.spot.inside,
            ..self.copies.lookup(count)
        }
    }

    /// Which copies are new or elsewhere, compared with where the thing was the last time.
    pub fn since(&self, last: Option<&Spot>, now: u64) -> Difference {
        let Copies { prototype, .. } = self.copies;
        let of = |spot: &Spot| (spot.instancer.clone(), spot.prototype.clone());
        let Some(last) = last.filter(|last| of(last) == of(&self.spot)) else {
            return Difference::everything(self.copies.len());
        };
        let mut difference = if prototype.changed_in == now {
            prototype.difference.clone()
        } else {
            Difference::default()
        };
        if last.inside != self.spot.inside {
            difference.changed = (0..self.copies.len()).collect();
        }
        difference
    }
}

/// All copies of a prototype. What is there once belongs to the only copy of the world.
#[derive(Clone, Copy)]
pub struct Copies<'a> {
    instancer: &'a Instancer,
    prototype: &'a Prototype,
}

impl<'a> Copies<'a> {
    pub fn len(&self) -> usize {
        self.instancer.outer.len() * self.prototype.entries.len()
    }

    /// The name of a thing at this path inside the prototype.
    pub fn name(&self, inside: String) -> Name {
        Name {
            around: self.prototype.layout.clone(),
            inside,
        }
    }

    /// Where the instancer is that makes them. Nothing for the world.
    pub fn instancer(&self) -> Option<&'a Spot> {
        self.instancer.spot.as_ref()
    }

    fn lookup(&self, count: usize) -> Places<'a> {
        let Self {
            instancer,
            prototype,
        } = *self;
        // Copies of the instancer share its entries, so with many of them it pays to work
        // out all entries before.
        let steps = (count > prototype.entries.len()).then(|| {
            let entries = prototype.entries.iter();
            entries
                .map(|&entry| instancer.lists.place(entry as usize))
                .collect()
        });
        Places {
            copies: *self,
            steps,
            inside: DAffine3::IDENTITY,
        }
    }
}

/// Looks up where copies are.
pub struct Places<'a> {
    copies: Copies<'a>,
    steps: Option<Vec<Option<DAffine3>>>,
    inside: DAffine3,
}

impl Places<'_> {
    /// `None` for a copy that is not shown.
    pub fn at(&self, copy: usize) -> Option<DAffine3> {
        let Copies {
            instancer,
            prototype,
        } = self.copies;
        let count = prototype.entries.len();
        let around = instancer.outer[copy / count]?;
        let step = match &self.steps {
            Some(steps) => steps[copy % count],
            None => {
                let entry = prototype.entries[copy % count];
                instancer.lists.place(entry as usize)
            }
        };
        Some(around * step? * self.inside)
    }
}

/// What the copies of a thing have from the instancers that make them.
pub struct Passed<'a>(
    /// The copies of the thing, those of the instancer that makes them, and so on.
    pub Vec<Copies<'a>>,
);

impl Passed<'_> {
    /// Under this name. The closest one wins, as with everything that is passed down in USD.
    pub fn value(&self, name: &str, copy: usize) -> Option<Vec4> {
        let mut copy = copy;
        self.0.iter().find_map(|copies| {
            let entries = &copies.prototype.entries;
            let entry = entries[copy % entries.len()] as usize;
            copy /= entries.len();
            copies.instancer.lists.value(name, entry)
        })
    }
}

/// Something that makes copies.
#[derive(Default)]
pub struct Instancer {
    /// Where the instancer was the last time.
    spot: Option<Spot>,
    /// Where its own copies are. `None` for those that are not shown.
    outer: Vec<Option<DAffine3>>,
    lists: Lists,
    /// Like [`Layout::instances`].
    names: Arc<[String]>,
    /// By where Hydra keeps them.
    prototypes: BTreeMap<String, Prototype>,
}

/// Something an instancer makes copies of.
#[derive(Default)]
struct Prototype {
    /// `None` for the world.
    layout: Option<Arc<Layout>>,
    /// Like [`Layout::entries`].
    entries: Arc<[u32]>,
    /// Which of these make no sense, and why.
    broken: BTreeMap<usize, String>,
    /// What was different about the copies in the update `changed_in`.
    difference: Difference,
    changed_in: u64,
}

/// What an instancer has to look at again.
pub struct Again<'a> {
    pub hydra: &'a bridge::Hydra,
    /// Where Hydra keeps the instancer.
    pub path: &'a str,
    pub about: Topics,
    /// The names of the values that its copies bring for somebody.
    pub asked: &'a BTreeSet<Arc<str>>,
    /// The number of the update.
    pub now: u64,
}

/// What an instancer has to know about the native instances that it stands for.
pub struct Instances<'a> {
    /// The ones that could be different since the last time.
    pub changed: &'a [String],
    pub read: &'a dyn Fn(&str) -> Instance,
    pub name: &'a dyn Fn(&str) -> String,
}

/// A native instance: a copy that is a thing in the scene.
#[derive(Debug, PartialEq)]
pub struct Instance {
    pub step: Step,
    pub handed_down: HandedDown,
}

/// From the prototype to the instancer, for one copy. `None` when the copy is hidden.
pub type Step = Result<Option<DAffine3>, String>;

impl Instancer {
    /// The world is like an instancer that makes one copy of everything.
    pub fn world(to_ours: DAffine3) -> Self {
        let once = Prototype {
            entries: [0].into(),
            ..Default::default()
        };
        Self {
            outer: vec![Some(to_ours)],
            lists: Lists {
                read: vec![Instance {
                    step: Ok(Some(DAffine3::IDENTITY)),
                    handed_down: HandedDown::default(),
                }],
                ..Default::default()
            },
            prototypes: BTreeMap::from([(String::new(), once)]),
            ..Default::default()
        }
    }

    pub fn copies(&self, prototype: &str) -> Option<Copies<'_>> {
        self.prototypes.get(prototype).map(|prototype| Copies {
            instancer: self,
            prototype,
        })
    }

    /// Reads again what is out of date. Says whether the things it copies have to look
    /// again where they are, or what they are called.
    pub fn refresh(
        &mut self,
        again: &Again,
        found: &Found,
        instances: &Instances,
    ) -> Result<bool, cxx::Exception> {
        let &Again {
            hydra,
            path,
            about,
            now,
            ..
        } = again;
        let mut entries: Option<BTreeMap<String, Arc<[u32]>>> = None;
        let mut paths = None;
        if about.topology {
            let topology = hydra.topology(path)?;
            let mut all: BTreeMap<_, Vec<_>> = BTreeMap::new();
            for bridge::Prototype { path, entries } in topology.prototypes {
                all.entry(path).or_default().extend(entries);
            }
            let ascending = |mut entries: Vec<u32>| {
                entries.sort_unstable();
                entries.into()
            };
            let last = all.values().flatten().max();
            self.lists.end = last.map_or(0, |last| *last as usize + 1);
            let all = all.into_iter();
            entries = Some(
                all.map(|(root, entries)| (root, ascending(entries)))
                    .collect(),
            );
            paths = Some(topology.instances);
        }
        let lists = self.lists.refresh(again, paths, instances)?;

        let outer = found.since(self.spot.as_ref(), now);
        if let Some(before) = &outer.before {
            self.outer = before.iter().map(|before| self.outer[(*before)?]).collect();
        }
        let places = found.lookup(outer.changed.len());
        for &copy in &outer.changed {
            self.outer[copy] = places.at(copy);
        }
        self.spot = Some(found.spot.clone());

        let count = self.prototypes.len();
        if let Some(entries) = &entries {
            self.prototypes.retain(|root, _| entries.contains_key(root));
        }
        let mut noticed = self.prototypes.len() < count;
        for root in entries.iter().flat_map(BTreeMap::keys) {
            if !self.prototypes.contains_key(root) {
                self.prototypes.insert(root.clone(), Prototype::default());
            }
        }
        if about.topology {
            let paths = self.lists.instances.iter();
            self.names = paths.map(|path| (instances.name)(path)).collect();
        }
        for (root, prototype) in &mut self.prototypes {
            let new = entries.as_mut().and_then(|entries| entries.remove(root));
            let new = new.unwrap_or_else(|| prototype.entries.clone());
            let old = std::mem::replace(&mut prototype.entries, new);
            let steps = lists.of_part(&old, &prototype.entries);
            prototype.check(&self.lists, &steps);
            let counts = [self.outer.len(), prototype.entries.len()];
            let difference = Difference::of_pairs(&outer, &steps, old.len(), counts);
            if !difference.is_none() {
                (prototype.difference, prototype.changed_in) = (difference, now);
                noticed = true;
            }
            let layout = Layout {
                instancer: found.name.clone(),
                entries: prototype.entries.clone(),
                instances: self.names.clone(),
            };
            if prototype.layout.as_deref() != Some(&layout) {
                prototype.layout = Some(Arc::new(layout));
                noticed = true;
            }
        }
        Ok(noticed)
    }

    /// Where Hydra keeps the native instances that it stands for.
    pub fn instances(&self) -> &[String] {
        &self.lists.instances
    }

    /// What is not shown about the values under these names that its copies bring.
    pub fn missing(&self, wanted: &BTreeSet<Arc<str>>) -> Vec<String> {
        self.lists.brought.missing(self.lists.count, wanted)
    }

    /// The same for its native instances, each only once, for the first of them.
    pub fn missing_of_instances(
        &self,
        wanted: &BTreeSet<Arc<str>>,
    ) -> impl Iterator<Item = (String, &str)> {
        let mut first = BTreeMap::new();
        for (entry, instance) in self.lists.read.iter().enumerate() {
            if matches!(instance.step, Ok(Some(_))) {
                for (name, what) in &instance.handed_down.missing {
                    if wanted.contains(name) {
                        first.entry(what.as_str()).or_insert(entry);
                    }
                }
            }
        }
        // All of them have the same prototype.
        let layout = self.prototypes.values().next();
        let layout = layout.and_then(|prototype| prototype.layout.as_ref());
        first
            .into_iter()
            .filter_map(move |(what, entry)| Some((layout?.text(entry), what)))
    }

    /// The first copy of each prototype that is left out for a reason, how many there are,
    /// and why.
    pub fn broken(&self) -> impl Iterator<Item = (String, usize, &str)> {
        self.prototypes.values().filter_map(|prototype| {
            let (&copy, why) = prototype.broken.first_key_value()?;
            let name = prototype.layout.as_ref()?.text(copy);
            Some((name, prototype.broken.len(), why.as_str()))
        })
    }

    /// Where Hydra keeps the prototypes, or would keep them.
    pub fn prototypes(&self) -> impl Iterator<Item = &str> {
        self.prototypes.keys().map(String::as_str)
    }

    /// How many copies of a prototype are shown.
    pub fn count_shown(&self, prototype: &str) -> usize {
        self.copies(prototype).map_or(0, |copies| {
            let places = copies.lookup(copies.len());
            let is_shown = |&copy: &usize| places.at(copy).is_some();
            (0..copies.len()).filter(is_shown).count()
        })
    }

    /// How many copies have a place, but no prototype. Those that are switched off do not
    /// count.
    pub fn count_unknown(&self) -> usize {
        let mut is_known = vec![false; self.lists.count];
        for prototype in self.prototypes.values() {
            for &entry in &*prototype.entries {
                if let Some(known) = is_known.get_mut(entry as usize) {
                    *known = true;
                }
            }
        }
        let is_missing = |&entry: &usize| !is_known[entry] && self.lists.is_shown(entry);
        (0..is_known.len()).filter(is_missing).count() * self.outer.iter().flatten().count()
    }
}

impl Prototype {
    /// Looks for entries that make no sense, among those that are different.
    fn check(&mut self, lists: &Lists, steps: &Difference) {
        let mut check = |step: usize| {
            match lists.step(self.entries[step] as usize) {
                Ok(_) => self.broken.remove(&step),
                Err(why) => self.broken.insert(step, why),
            };
        };
        if steps.before.is_some() {
            // The entries have other numbers now.
            (0..self.entries.len()).for_each(&mut check);
            self.broken.retain(|&step, _| step < self.entries.len());
        } else {
            steps.changed.iter().copied().for_each(check);
        }
    }
}

const TOO_SHORT: &str = "One of the lists for its copies is too short.";

/// The lists of an instancer, with an entry for each copy.
#[derive(Default)]
struct Lists {
    count: usize,
    /// One more than the last entry that any prototype has. The lists can be too short.
    end: usize,
    /// For a point instancer. Its copies are nothing but entries.
    points: Option<UniquePtr<bridge::Steps>>,
    /// Whether each is shown. Empty when all are.
    shown: Vec<bool>,
    /// Native instances are things in the scene. This is where Hydra keeps the one for
    /// each entry.
    instances: Vec<String>,
    read: Vec<Instance>,
    entry_of: HashMap<String, usize>,
    /// For a point instancer. Native instances bring their own.
    brought: Brought,
}

impl Lists {
    /// Reads again what is out of date. Says which entries are different.
    fn refresh(
        &mut self,
        again: &Again,
        paths: Option<Vec<String>>,
        instances: &Instances,
    ) -> Result<Difference, cxx::Exception> {
        let &Again {
            hydra,
            path,
            about,
            asked,
            ..
        } = again;
        let mut changed = Vec::new();
        let mut before = None;
        let mut all = false;
        let unfit = self.brought.unfit(self.count);
        if let Some(paths) = paths.filter(|paths| *paths != self.instances) {
            let known = self.replace_instances(paths, instances.read);
            changed.extend((0..known.len()).filter(|&entry| known[entry].is_none()));
            before = Some(known);
        }
        for path in instances.changed {
            let Some(&entry) = self.entry_of.get(path) else {
                continue;
            };
            let old = std::mem::replace(&mut self.read[entry], (instances.read)(path));
            if self.read[entry] != old {
                changed.push(entry);
            }
        }
        if self.instances.is_empty() {
            if about.steps {
                let new = hydra.steps(path)?;
                if let Some(old) = &self.points {
                    all |= compare_steps(old, &new, &mut changed);
                }
                self.count = (new.translations().len() / 3).max(new.matrices().len() / 16);
                self.points = Some(new);
            }
            if about.shown {
                let old = std::mem::replace(&mut self.shown, hydra.shown(path)?);
                let was_shown = |entry| old.get(entry) != Some(&false);
                let entries = 0..old.len().max(self.shown.len());
                changed.extend(entries.filter(|&entry| was_shown(entry) != self.is_shown(entry)));
            }
            if about.primvars {
                all |= self.brought.refresh(hydra, path, asked, &mut changed)?;
            }
        } else {
            self.count = self.instances.len();
        }
        all |= unfit != self.brought.unfit(self.count);
        if all {
            changed = (0..self.end).collect();
        } else {
            changed.sort_unstable();
            changed.dedup();
        }
        Ok(Difference { before, changed })
    }

    /// Takes over a new list of native instances, and reads those that were not in the last
    /// one. Says which entry each had before.
    fn replace_instances(
        &mut self,
        paths: Vec<String>,
        read: &dyn Fn(&str) -> Instance,
    ) -> Vec<Option<usize>> {
        let known = paths.iter().map(|path| self.entry_of.get(path).copied());
        let before: Vec<Option<usize>> = known.collect();
        let mut old: Vec<_> = self.read.drain(..).map(Some).collect();
        let list = paths.iter().zip(&before).map(|(path, entry)| {
            let known = entry.and_then(|entry| old[entry].take());
            known.unwrap_or_else(|| read(path))
        });
        self.read = list.collect();
        self.entry_of = paths.iter().cloned().zip(0..).collect();
        self.instances = paths;
        before
    }

    /// Where a copy is, seen from the instancer.
    fn place(&self, entry: usize) -> Option<DAffine3> {
        self.step(entry).ok()?
    }

    /// What a copy brings along under this name.
    fn value(&self, name: &str, entry: usize) -> Option<Vec4> {
        match self.read.get(entry) {
            Some(instance) => instance.handed_down.value(name),
            None => self.brought.value(name, entry, self.count),
        }
    }

    /// Whether the mask lets a copy of a point instancer through.
    fn is_shown(&self, entry: usize) -> bool {
        self.shown.get(entry) != Some(&false)
    }

    /// Something with a size of zero counts as hidden.
    fn step(&self, entry: usize) -> Step {
        let step = match &self.points {
            None => self.read.get(entry).ok_or(TOO_SHORT)?.step.clone()?,
            Some(_) if !self.is_shown(entry) => None,
            Some(points) => Some(step_of(points, entry)?),
        };
        Ok(step.filter(|step| !shrinks_to_a_point(step)))
    }
}

/// From the prototype to the instancer, for one entry of a point instancer.
fn step_of(points: &bridge::Steps, entry: usize) -> Result<DAffine3, String> {
    let (translations, scales) = (points.translations(), points.scales());
    let matrices = points.matrices();
    if translations.is_empty() && matrices.is_empty() {
        return Err("Nothing says where its copies are.".to_owned());
    }
    let vector = |list: &[f32], otherwise| match list.as_chunks().0 {
        [] => Ok(otherwise),
        list => list
            .get(entry)
            .map(|vector| Vec3::from_array(*vector).as_dvec3())
            .ok_or(TOO_SHORT),
    };
    let turn = match points.turns() {
        0 => DQuat::IDENTITY,
        // USD does not make them one long either.
        _ => {
            let turn = points.turn(entry).map_err(|_| TOO_SHORT)?;
            DQuat::from_array(turn.map(f64::from))
        }
    };
    let stretch = DMat3::from_diagonal(vector(scales, DVec3::ONE)?);
    let to_instancer = DAffine3::from_mat3_translation(
        DMat3::from_quat(turn) * stretch,
        vector(translations, DVec3::ZERO)?,
    );
    let matrix = match matrices.as_chunks().0 {
        [] => DAffine3::IDENTITY,
        list => affine(list.get(entry).ok_or(TOO_SHORT)?)?,
    };
    Ok(usable(to_instancer * matrix)?)
}

/// Adds the entries that are different in one of the lists. Says whether all are.
fn compare_steps(old: &bridge::Steps, new: &bridge::Steps, changed: &mut Vec<usize>) -> bool {
    let bytes = |steps: &bridge::Steps| steps.turns_as_bytes().len() / steps.turns().max(1);
    let (width, new_width) = (bytes(old), bytes(new));
    let [old_turns, new_turns] = [old, new].map(bridge::Steps::turns_as_bytes);
    compare(old.translations(), new.translations(), 3, changed)
        || compare(old.scales(), new.scales(), 3, changed)
        || compare(old.matrices(), new.matrices(), 16, changed)
        // Otherwise half precision has become single precision, or the other way around.
        || width != new_width
        || compare(old_turns, new_turns, width.max(1), changed)
}
