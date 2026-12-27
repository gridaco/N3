//! Everything in a Hydra scene as it was described last, and where it is.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::ops::Bound;
use std::rc::Rc;
use std::sync::Arc;

use glam::DAffine3;

use crate::bridge::{self, Prim, Topics};
use crate::brought::HandedDown;
use crate::copies::{Again, Copies, Found, Instance, Instancer, Instances, Passed, Spot, Step};
use crate::name::Name;
use crate::units::{affine, shrinks_to_a_point};
use crate::values::DISPLAY_COLOR;

/// All paths are where Hydra keeps things, not where they are in the file.
pub struct Things {
    all: BTreeMap<String, Thing>,
    /// How many there have been.
    count: u64,
    /// The things that an instancer makes copies of.
    members: HashMap<String, BTreeSet<String>>,
    instancers: HashMap<String, Instancer>,
    world: Instancer,
    /// The names of the values that copies can bring for somebody. Nothing else is read. It
    /// only ever gets longer.
    pub asked: BTreeSet<Arc<str>>,
    /// How many descriptions were asked for.
    #[cfg(test)]
    pub described: usize,
}

/// One entry of the Hydra scene.
pub struct Thing {
    pub prim: Prim,
    /// What is not shown about it, in plain sentences.
    pub missing: Vec<String>,
    /// Counts the things in the order they came. At first this is the order of the file.
    number: u64,
    /// For a native instance, the instancer that Hydra made for it and others.
    stands_in: Option<Rc<str>>,
}

/// A thing that is shown, and that something has changed about.
pub struct Visit<'a> {
    pub hydra: &'a bridge::Hydra,
    pub things: &'a Things,
    pub prim: &'a Prim,
    /// What has to be asked again.
    pub about: Topics,
    pub found: Found<'a>,
    /// What its copies have that its shape may not have.
    pub passed: Passed<'a>,
    /// The parts of a mesh, by name.
    pub parts: Vec<&'a Prim>,
    /// The number of the update.
    pub now: u64,
}

/// The order in which things are handed over. Things that are there once come first, as in
/// the file. The others follow by name, because Hydra finds the prototypes of native
/// instances in another order each time.
pub type Order = (bool, u64, String);

/// No scene has this many instancers inside each other. Only something that is part of itself.
const TOO_DEEP: usize = 100;

impl Things {
    /// `to_ours` leads from the scene's world to meters with Y up.
    pub fn new(to_ours: DAffine3) -> Self {
        Self {
            all: BTreeMap::new(),
            count: 0,
            members: HashMap::new(),
            instancers: HashMap::new(),
            world: Instancer::world(to_ours),
            asked: BTreeSet::from([DISPLAY_COLOR.into()]),
            #[cfg(test)]
            described: 0,
        }
    }

    pub fn get(&self, path: &str) -> Option<&Thing> {
        self.all.get(path)
    }

    pub fn iter(&self) -> impl Iterator<Item = (&str, &Thing)> {
        self.all.iter().map(|(path, thing)| (path.as_str(), thing))
    }

    pub fn instancer(&self, path: &str) -> Option<&Instancer> {
        self.instancers.get(path)
    }

    /// All instancers, by where Hydra keeps them.
    pub fn instancers(&self) -> impl Iterator<Item = (&String, &Instancer)> {
        self.instancers.iter()
    }

    /// Something and everything below it.
    pub fn at_and_below(&self, path: &str) -> Vec<String> {
        if path == "/" {
            return self.all.keys().cloned().collect();
        }
        let from = format!("{path}/");
        // The character after the slash.
        let to = format!("{path}0");
        let below = (Bound::Included(from), Bound::Excluded(to));
        let itself = self.all.get_key_value(path).into_iter();
        itself
            .chain(self.all.range(below))
            .map(|(path, _)| path.clone())
            .collect()
    }

    /// The parts of a mesh, by name. Nothing else has any.
    pub fn parts(&self, prim: &Prim) -> Vec<&Prim> {
        if prim.kind != "mesh" {
            return Vec::new();
        }
        let (from, to) = (format!("{}/", prim.path), format!("{}0", prim.path));
        let is_inside = |path: &str| !path[from.len()..].contains('/');
        let below = (Bound::Included(&from), Bound::Excluded(&to));
        let below = self.all.range::<String, _>(below);
        below
            .filter(|(path, thing)| thing.prim.is_part() && is_inside(path))
            .map(|(_, thing)| &thing.prim)
            .collect()
    }

    /// Takes over the newest description of a thing. Says whether it is different.
    pub fn describe(&mut self, prim: Prim) -> bool {
        #[cfg(test)]
        {
            self.described += 1;
        }
        let path = prim.path.clone();
        let old = self.all.get(&path).map(|thing| &thing.prim);
        if old == Some(&prim) {
            return false;
        }
        let before = old.and_then(|old| old.instancers.first()).cloned();
        let now = prim.instancers.first().cloned();
        if before != now {
            self.leave(before.as_deref(), &path);
            if let Some(now) = now {
                self.members.entry(now).or_default().insert(path.clone());
            }
        }
        if let Some(thing) = self.all.get_mut(&path) {
            thing.prim = prim;
        } else {
            let thing = Thing {
                prim,
                missing: Vec::new(),
                number: self.count,
                stands_in: None,
            };
            self.count += 1;
            self.all.insert(path, thing);
        }
        true
    }

    pub fn remove(&mut self, path: &str) {
        if let Some(thing) = self.all.remove(path) {
            self.leave(thing.prim.instancers.first().map(String::as_str), path);
            self.instancers.remove(path);
        }
    }

    fn leave(&mut self, instancer: Option<&str>, path: &str) {
        let Some(instancer) = instancer else { return };
        if let Some(members) = self.members.get_mut(instancer) {
            members.remove(path);
            if members.is_empty() {
                self.members.remove(instancer);
            }
        }
    }

    pub fn set_missing(&mut self, path: &str, missing: Vec<String>) {
        let thing = self.all.get_mut(path).expect("it was just looked at");
        thing.missing = missing;
    }

    /// The things that an instancer makes copies of.
    pub fn members(&self, instancer: &str) -> impl Iterator<Item = &String> {
        self.members.get(instancer).into_iter().flatten()
    }

    /// The instancer that has to know when a thing changes, because it is an instance.
    pub fn stands_in(&self, path: &str) -> Option<&str> {
        self.all.get(path)?.stands_in.as_deref()
    }

    /// In how many instancers a thing is, one inside the other.
    pub fn depth(&self, path: &str) -> usize {
        let around = |path: &&str| -> Option<&str> {
            Some(self.all.get(*path)?.prim.instancers.first()?.as_str())
        };
        std::iter::successors(Some(path), around)
            .take(TOO_DEEP)
            .count()
    }

    pub fn order(&self, path: &str) -> Order {
        let copied = !self.all[path].prim.instancers.is_empty();
        if copied {
            (true, 0, self.first_name(path))
        } else {
            (false, self.all[path].number, String::new())
        }
    }

    /// Where a thing is. `None` when it is not shown, or when it cannot be, and then
    /// `missing` says why.
    pub fn find(&self, path: &str, missing: &mut Vec<String>) -> Option<Found<'_>> {
        let prim = &self.all[path].prim;
        let instancer = prim.instancers.first().cloned().unwrap_or_default();
        let prototype = prim.prototypes.first().cloned().unwrap_or_default();
        let copies = if instancer.is_empty() {
            self.world.copies("")
        } else if self.all.contains_key(&instancer) && self.all.contains_key(&prototype) {
            self.instancers.get(&instancer)?.copies(&prototype)
        } else {
            // When it is in what native instances share, each of them has an instancer like
            // it. Those say what is left out.
            if !instancer.starts_with("/__Prototype_") {
                missing.push(format!(
                    "Its copies are made by {instancer}, which is not in the scene. It is left out."
                ));
            }
            return None;
        }?;
        if !prim.problem.is_empty() {
            missing.push(format!(
                "It cannot be read and is left out: {}.",
                prim.problem
            ));
            return None;
        }
        let inside = match affine(&prim.matrix) {
            Ok(inside) => inside,
            Err(what) => {
                missing.push(format!("{what} It is left out."));
                return None;
            }
        };
        let found = Found {
            copies,
            name: copies.name(path_inside(prim, self.prototype_of(prim))),
            spot: Spot {
                instancer,
                prototype,
                inside,
            },
        };
        let is_shown = !shrinks_to_a_point(&inside) && found.first_shown().is_some();
        is_shown.then_some(found)
    }

    /// What the copies of a thing have from all instancers around them.
    pub fn passed<'a>(&'a self, found: &Found<'a>) -> Passed<'a> {
        let around = |copies: &Copies<'a>| {
            let Spot {
                instancer,
                prototype,
                ..
            } = copies.instancer()?;
            self.instancers.get(instancer)?.copies(prototype)
        };
        let is_copied = !found.spot.instancer.is_empty();
        let first = is_copied.then_some(found.copies);
        Passed(
            std::iter::successors(first, around)
                .take(TOO_DEEP)
                .collect(),
        )
    }

    /// The path of a thing in the file, or of its first copy that is shown.
    pub fn first_name(&self, path: &str) -> String {
        if let Some(found) = self.find(path, &mut Vec::new())
            && let Some(copy) = found.first_shown()
        {
            return found.name.text(copy);
        }
        path_inside(&self.all[path].prim, None)
    }

    /// What a prototype is called in the file, also when nothing is there. `root` is where
    /// Hydra would keep it for this instancer.
    pub fn name_of_prototype(&self, instancer: &str, root: &str) -> String {
        // Hydra puts a name of its own behind the path, one for each instancer.
        let place = match root.rsplit_once("/ForInstancer") {
            Some((place, _)) => place,
            None => root,
        };
        // What is copied together with the instancer has Hydra's names in front as well.
        let around = self.prototype_of(&self.all[instancer].prim);
        let inside = around.and_then(|around| place.strip_prefix(&around.path)?.strip_prefix('/'));
        if let Some(inside) = inside
            && let Some(found) = self.find(instancer, &mut Vec::new())
            && let Some(copy) = found.first_shown()
        {
            return found.copies.name(inside.to_owned()).text(copy);
        }
        place.to_owned()
    }

    /// What all copies of a thing are called, shown or not.
    pub fn name(&self, path: &str) -> Option<Name> {
        Some(self.find(path, &mut Vec::new())?.name)
    }

    /// The root of the prototype a thing is part of.
    fn prototype_of(&self, prim: &Prim) -> Option<&Prim> {
        let root = self.all.get(prim.prototypes.first()?)?;
        Some(&root.prim)
    }

    /// Reads again what is out of date about an instancer. `changed` are the native
    /// instances that are different, among those that it stands for. Says whether what it
    /// makes copies of has to look again.
    pub fn refresh_instancer(
        &mut self,
        hydra: &bridge::Hydra,
        path: &str,
        about: Topics,
        changed: &[String],
        now: u64,
    ) -> bool {
        let known = self.instancers.remove(path);
        let was_there = known.is_some();
        let mut missing = Vec::new();
        // An instancer that is hidden hides its copies. It can also have become something else.
        let prim = &self.all[path].prim;
        let found = if prim.kind == "instancer" && prim.visible {
            self.find(path, &mut missing)
        } else {
            None
        };
        let Some(found) = found else {
            self.set_missing(path, missing);
            return was_there;
        };
        let again = Again {
            hydra,
            path,
            about: if was_there { about } else { Topics::ALL },
            asked: &self.asked,
            now,
        };
        let mut instancer = known.unwrap_or_default();
        // Instances are part of the same prototype as the instancer that Hydra makes for them.
        let around = self.prototype_of(prim);
        let instances = Instances {
            changed,
            read: &|path| self.instance(hydra, path),
            name: &|path| {
                let instance = self.all.get(path);
                instance.map_or(path.to_owned(), |thing| path_inside(&thing.prim, around))
            },
        };
        let noticed = match instancer.refresh(&again, &found, &instances) {
            Ok(noticed) => noticed,
            Err(error) => {
                missing.push(format!(
                    "Its copies cannot be read. They are left out: {error}."
                ));
                self.set_missing(path, missing);
                return was_there;
            }
        };
        if again.about.topology {
            let stands_in: Rc<str> = path.into();
            for instance in instancer.instances() {
                if let Some(thing) = self.all.get_mut(instance) {
                    thing.stands_in = Some(stands_in.clone());
                }
            }
        }
        self.instancers.insert(path.to_owned(), instancer);
        self.set_missing(path, missing);
        noticed
    }

    /// Reads a native instance.
    fn instance(&self, hydra: &bridge::Hydra, path: &str) -> Instance {
        Instance {
            step: self.step(path),
            handed_down: HandedDown::read(hydra, path, &self.asked),
        }
    }

    /// From the prototype to the instancer, for a native instance.
    fn step(&self, path: &str) -> Step {
        let Some(Thing { prim, .. }) = self.all.get(path) else {
            return Err("It is not in the scene.".to_owned());
        };
        if !prim.visible {
            Ok(None)
        } else if !prim.problem.is_empty() {
            Err(format!("It cannot be read: {}.", prim.problem))
        } else {
            Ok(Some(affine(&prim.matrix)?))
        }
    }
}

/// The path of a thing in the USD file, counted from its prototype or from the top.
fn path_inside(prim: &Prim, prototype: Option<&Prim>) -> String {
    let path = match prototype {
        // For things that Hydra made up there is only Hydra's own path.
        _ if prim.source.is_empty() => match prototype {
            Some(root) => prim.path.strip_prefix(&root.path).unwrap_or(&prim.path),
            None => return prim.path.clone(),
        },
        None => return prim.source.clone(),
        // Inside a native instance the source already starts there. A dot is the instance.
        Some(root) if root.source == "." => prim.source.trim_start_matches('.'),
        Some(root) => prim
            .source
            .strip_prefix(&root.source)
            .unwrap_or(&prim.source),
    };
    path.trim_start_matches('/').to_owned()
}
