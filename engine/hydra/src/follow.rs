//! Keeps a target the same as a Hydra scene.
//!
//! Hydra tells what changed about which thing. Only that is asked again, and only what is
//! different is passed on. Reading a scene once is the first step of following it, so
//! there is only one way to understand a scene.

use std::collections::{BTreeSet, HashMap, HashSet};
use std::sync::Arc;

use cxx::UniquePtr;
use glam::UVec2;
use n3_render as render;

use crate::Error;
use crate::bridge::{self, Change, Changes, Prim, Topics};
use crate::cameras::{Cameras, missing_settings};
use crate::copies::Instancer;
use crate::lamps::Lamps;
use crate::lights::Kind;
use crate::scene::{Camera, Missing, Settings};
use crate::surfaces::{Surface, Surfaces};
use crate::target::Target;
use crate::things::{Thing, Things, Visit};
use crate::units::to_meters_y_up;
use crate::values::DISPLAY_COLOR;

pub struct Following<T: Target> {
    hydra: UniquePtr<bridge::Hydra>,
    watch: UniquePtr<bridge::Watch>,
    units: Units,
    purposes: Purposes,
    /// Counts the updates.
    now: u64,
    /// The next update cannot go on from the last one, but has to start from the beginning.
    starts_over: bool,
    pub things: Things,
    pub shown: Shown<T>,
    /// What OpenUSD said was wrong with the scene as a whole.
    complaints: String,
    render_settings: Result<bridge::RenderSettings, String>,
    settings: Option<Settings>,
}

/// Which things to show, besides those that are always there. USD gives things a purpose when
/// they are not for everybody.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Purposes {
    /// What is for finished pictures.
    pub render: bool,
    /// Simple stand-ins for these.
    pub proxy: bool,
    /// What is only there to work with.
    pub guide: bool,
}

impl Default for Purposes {
    /// Those of a finished picture.
    fn default() -> Self {
        Self {
            render: true,
            proxy: false,
            guide: false,
        }
    }
}

impl Purposes {
    fn include(self, purpose: &str) -> bool {
        match purpose {
            "render" => self.render,
            "proxy" => self.proxy,
            "guide" => self.guide,
            // `geometry` is Hydra's word for `default`.
            _ => true,
        }
    }
}

/// What the numbers in a scene mean. Hydra does not say it.
#[derive(Debug, Clone)]
pub struct Units {
    /// How long one unit is.
    pub meters: f64,
    /// `Y` or `Z`.
    pub up_axis: String,
}

/// What the things have become, by where Hydra keeps them.
pub struct Shown<T: Target> {
    pub surfaces: Surfaces<T>,
    pub lamps: Lamps<T>,
    pub cameras: Cameras,
}

#[derive(Clone, Copy, PartialEq)]
enum Role {
    Surface,
    Lamp(Kind),
    Dome,
    Camera,
    Nothing,
}

/// What an update still has to look at.
#[derive(Default)]
struct Todo {
    about: HashMap<String, Topics>,
    /// With how deep they are nested. The outer ones come first, because they decide where
    /// the inner ones are.
    instancers: BTreeSet<(usize, String)>,
    /// The native instances that are different, by the instancer that stands for them.
    instances: HashMap<String, Vec<String>>,
    things: BTreeSet<String>,
}

impl<T: Target> Following<T> {
    pub fn new(hydra: UniquePtr<bridge::Hydra>, units: Units) -> Self {
        let to_ours = to_meters_y_up(units.meters, &units.up_axis);
        Self {
            watch: hydra.watch(),
            hydra,
            now: 0,
            starts_over: false,
            things: Things::new(to_ours),
            shown: Shown {
                surfaces: Surfaces::new(to_ours, units.meters),
                lamps: Lamps::new(units.meters),
                cameras: Cameras::new(units.meters),
            },
            complaints: String::new(),
            render_settings: Ok(bridge::RenderSettings::default()),
            settings: None,
            units,
            purposes: Purposes::default(),
        }
    }

    /// From the next update on.
    pub fn show(&mut self, purposes: Purposes) {
        self.starts_over |= self.purposes != purposes;
        self.purposes = purposes;
    }

    /// Follows this Hydra scene from now on. When it is another one than before, it has to
    /// show the same file.
    pub fn turn_to(&mut self, hydra: UniquePtr<bridge::Hydra>) {
        if !self.hydra.is_same(&hydra) {
            self.hydra = hydra;
            self.starts_over = true;
        }
    }

    /// Takes over everything that changed since the last time. Says whether that was
    /// anything. After an error the next call starts from the beginning.
    pub fn update(&mut self, target: &mut T) -> Result<bool, Error> {
        if self.starts_over {
            // Skies use the pictures that are kept with the materials.
            self.shown.lamps.clear(target)?;
            self.shown.surfaces.clear(target)?;
            let hydra = std::mem::replace(&mut self.hydra, UniquePtr::null());
            let purposes = self.purposes;
            *self = Self::new(hydra, self.units.clone());
            self.purposes = purposes;
        }
        // Unless it gets to its end.
        self.starts_over = true;
        let changes = self.watch.pin_mut().changes();
        let changes = changes.map_err(|error| Error::Read {
            reason: error.to_string(),
        })?;
        let is_anything = !changes.gone.is_empty() || !changes.changed.is_empty();
        if is_anything {
            self.follow(changes, target)?;
        }
        self.starts_over = false;
        Ok(is_anything)
    }

    fn follow(&mut self, mut changes: Changes, target: &mut T) -> Result<(), render::Error> {
        self.now += 1;
        self.complaints = std::mem::take(&mut changes.complaints);
        let mut todo = Todo::default();
        let gone = self.forget(&changes, &mut todo);
        // Hydra also tells about things that have just gone.
        let is_there = |change: &Change| change.is_new || self.things.get(&change.path).is_some();
        changes.changed.retain(is_there);
        for Change { path, about, .. } in &changes.changed {
            todo.about.insert(path.clone(), *about);
            let is_different = about.prim && self.things.describe(self.hydra.prim(path));
            if is_different || about.primvars {
                self.tell_instancer(path, &mut todo);
            }
        }
        // From here on it is known who is part of what.
        for Change { path, .. } in &changes.changed {
            self.add(path, &mut todo);
        }
        for path in todo.instances.keys().cloned().collect::<Vec<_>>() {
            self.add(&path, &mut todo);
        }
        for path in &gone {
            self.add_members(path, &mut todo);
        }
        self.follow_instancers(&mut todo);
        self.follow_parts(&changes, &gone, &mut todo);
        self.follow_materials(&changes, &gone, &mut todo, target)?;
        self.visit_all(todo, target)?;
        self.ask_copies(target)?;
        // At the end, so that new things can take over what these have given up.
        for path in &gone {
            self.shown.leave(path, Role::Nothing, target)?;
        }
        self.shown.surfaces.sweep(target)?;
        self.shown.lamps.send_sky(target)?;
        self.shown.cameras.collect(&self.things);
        let mut topics = changes.changed.iter().map(|change| change.about);
        // They need not be among the things that are gone. Below a material they are not a thing.
        if !changes.gone.is_empty() || topics.any(|about| about.settings) {
            let read = self.hydra.render_settings();
            self.render_settings = read.map_err(|error| error.to_string());
        }
        self.settings = self.find_settings();
        Ok(())
    }

    /// Forgets what is gone, and says what that was. Things that came back at once are not.
    fn forget(&mut self, changes: &Changes, todo: &mut Todo) -> Vec<String> {
        let new = changes.changed.iter().filter(|change| change.is_new);
        let new: HashSet<_> = new.map(|change| change.path.as_str()).collect();
        let mut gone = Vec::new();
        for path in &changes.gone {
            for path in self.things.at_and_below(path) {
                if !new.contains(path.as_str()) {
                    self.tell_instancer(&path, todo);
                    self.things.remove(&path);
                    gone.push(path);
                }
            }
        }
        gone
    }

    /// An instance is a thing by itself, but its place and what it hands down count in the
    /// instancer's lists.
    fn tell_instancer(&self, instance: &str, todo: &mut Todo) {
        if let Some(instancer) = self.things.stands_in(instance) {
            let instances = todo.instances.entry(instancer.to_owned()).or_default();
            instances.push(instance.to_owned());
        }
    }

    fn add(&self, path: &str, todo: &mut Todo) {
        let Some(thing) = self.things.get(path) else {
            return;
        };
        if thing.prim.kind == "instancer" || self.things.instancer(path).is_some() {
            let depth = self.things.depth(path);
            todo.instancers.insert((depth, path.to_owned()));
        }
        todo.things.insert(path.to_owned());
    }

    fn add_members(&self, instancer: &str, todo: &mut Todo) {
        for member in self.things.members(instancer) {
            self.add(member, todo);
        }
    }

    fn follow_instancers(&mut self, todo: &mut Todo) {
        let mut seen = HashSet::new();
        while let Some((_, path)) = todo.instancers.pop_first() {
            // Only something that is part of itself could come up twice.
            if !seen.insert(path.clone()) {
                continue;
            }
            let about = todo.about.get(&path).copied().unwrap_or_default();
            let instances = todo.instances.remove(&path).unwrap_or_default();
            let (hydra, now) = (&self.hydra, self.now);
            if self
                .things
                .refresh_instancer(hydra, &path, about, &instances, now)
            {
                self.add_members(&path, todo);
            }
        }
    }

    /// Parts of a mesh are not shown by themselves. The mesh has to look at them.
    fn follow_parts(&self, changes: &Changes, gone: &[String], todo: &mut Todo) {
        let changed = changes.changed.iter();
        let changed = changed.map(|change| (&change.path, change.about.faces));
        for (path, other_faces) in changed.chain(gone.iter().map(|path| (path, false))) {
            let Some((around, _)) = path.rsplit_once('/') else {
                continue;
            };
            let is_mesh = |thing: &Thing| thing.prim.kind == "mesh";
            if self.things.get(around).is_some_and(is_mesh) {
                todo.about.entry(around.to_owned()).or_default().faces |= other_faces;
                self.add(around, todo);
            }
        }
    }

    /// Passes on what is different about materials. Things only have to look again when
    /// their material wants to know something else about them.
    fn follow_materials(
        &mut self,
        changes: &Changes,
        gone: &[String],
        todo: &mut Todo,
        target: &mut T,
    ) -> Result<(), render::Error> {
        let changed = changes
            .changed
            .iter()
            .filter(|change| change.about.material);
        let changed = changed.map(|change| change.path.as_str());
        let changed = changed.chain(gone.iter().map(String::as_str));
        let surfaces = &mut self.shown.surfaces;
        let materials = &mut surfaces.materials;
        let others = materials.refresh(changed, &self.hydra, &self.things, target)?;
        if !others.is_empty() {
            // Those that are gone still have their materials until the end.
            let is_there = |path: &&String| self.things.get(path).is_some();
            let these = surfaces.with(&others).filter(is_there);
            todo.things.extend(these.cloned());
        }
        Ok(())
    }

    /// What materials want to know can also come with the copies of a thing. All materials are
    /// known once all things were looked at, so this is like one more update. A name that
    /// nobody wants any more stays, because people hide and show things again and again.
    fn ask_copies(&mut self, target: &mut T) -> Result<(), render::Error> {
        let wanted = self.wanted();
        if wanted.is_subset(&self.things.asked) {
            return Ok(());
        }
        self.things.asked.extend(wanted);
        self.now += 1;
        let mut todo = Todo::default();
        for (path, instancer) in self.things.instancers() {
            let about = Topics {
                primvars: true,
                ..Default::default()
            };
            todo.about.insert(path.clone(), about);
            let instances = instancer.instances().to_vec();
            todo.instances.insert(path.clone(), instances);
            self.add(path, &mut todo);
        }
        self.follow_instancers(&mut todo);
        self.visit_all(todo, target)
    }

    /// The names of the values that somebody wants to know about what is shown.
    fn wanted(&self) -> BTreeSet<Arc<str>> {
        let mut wanted = self.shown.surfaces.materials.wanted();
        // Things without a material show it.
        wanted.insert(DISPLAY_COLOR.into());
        wanted
    }

    fn visit_all(&mut self, todo: Todo, target: &mut T) -> Result<(), render::Error> {
        let Todo { about, things, .. } = todo;
        let things = things.into_iter();
        let mut things: Vec<_> = things
            .map(|path| (self.things.order(&path), path))
            .collect();
        things.sort();
        self.read_pictures(things.iter().map(|(_, path)| &**path), target)?;
        for (_, path) in things {
            let about = about.get(&path).copied().unwrap_or_default();
            self.visit(&path, about, target)?;
        }
        Ok(())
    }

    /// Reads the pictures of all materials that these things have and that are new.
    fn read_pictures<'a>(
        &mut self,
        things: impl Iterator<Item = &'a str>,
        target: &mut T,
    ) -> Result<(), render::Error> {
        let mut materials = BTreeSet::new();
        for path in things {
            let prim = &self.things.get(path).expect("it was just described").prim;
            let is_shown = can_be_shown(prim, self.purposes)
                && self.things.find(path, &mut Vec::new()).is_some();
            if is_shown {
                let parts = self.things.parts(prim);
                materials.extend(parts.iter().map(|part| &*part.material));
                materials.insert(&prim.material);
            }
        }
        materials.remove("");
        let materials = materials.into_iter();
        let known = &mut self.shown.surfaces.materials;
        known.read_ahead(materials, &self.hydra, &self.things, target)
    }

    fn visit(&mut self, path: &str, about: Topics, target: &mut T) -> Result<(), render::Error> {
        let prim = &self.things.get(path).expect("it was just described").prim;
        if prim.kind == "instancer" {
            return self.shown.leave(path, Role::Nothing, target);
        }
        let mut missing = Vec::new();
        let found = if can_be_shown(prim, self.purposes) {
            self.things.find(path, &mut missing)
        } else {
            None
        };
        if let Some(found) = found {
            let role = role(prim, &mut missing);
            self.shown.leave(path, role, target)?;
            let visit = Visit {
                hydra: &self.hydra,
                things: &self.things,
                prim,
                about,
                passed: self.things.passed(&found),
                found,
                parts: self.things.parts(prim),
                now: self.now,
            };
            self.shown.refresh(role, &visit, &mut missing, target)?;
        } else {
            let role = role(prim, &mut Vec::new());
            self.shown.hide(path, role, about, target)?;
        }
        self.things.set_missing(path, missing);
        Ok(())
    }

    fn find_settings(&self) -> Option<Settings> {
        let settings = self.render_settings.as_ref().ok()?;
        if settings.path.is_empty() {
            return None;
        }
        let side = |pixels: i32| pixels.max(0) as u32;
        let mut cameras = self.cameras().iter();
        Some(Settings {
            path: settings.path.clone(),
            camera: cameras.position(|camera| camera.path == settings.camera),
            picture: UVec2::new(side(settings.width), side(settings.height)),
        })
    }

    pub fn cameras(&self) -> &[Camera] {
        self.shown.cameras.list()
    }

    pub fn settings(&self) -> Option<&Settings> {
        self.settings.as_ref()
    }

    /// Whether there is a light that can be shown, also when it is off or hidden in this frame.
    pub fn has_lights(&self) -> bool {
        let mut things = self.things.iter();
        things.any(|(path, thing)| {
            let role = role(&thing.prim, &mut Vec::new());
            matches!(role, Role::Lamp(_) | Role::Dome)
                && self.purposes.include(&thing.prim.purpose)
                // What is only hidden gives no reason.
                && (self.shown.lamps.has(path) || thing.missing.is_empty())
        })
    }

    /// What to say when pictures have no places on a surface. Its copies can bring them.
    fn without_places(&self, path: &str, surface: &Surface<T>) -> Vec<String> {
        let names = surface.lacks_places();
        if names.is_empty() {
            return Vec::new();
        }
        let Some(found) = self.things.find(path, &mut Vec::new()) else {
            return Vec::new();
        };
        let passed = self.things.passed(&found);
        let is_without = |name: &&str| {
            let mut copies = found.places();
            copies.any(|(copy, _)| passed.value(name, copy).is_none())
        };
        let names = names.into_iter().filter(is_without);
        let what = names.map(|name| {
            format!(
                "It has no places called `{name}` for the pictures and patterns of its material."
            )
        });
        what.collect()
    }

    /// What is in the scene but not shown, or not as the scene has it.
    pub fn missing(&self) -> Vec<Missing> {
        let mut list = Vec::new();
        let (mut materials, mut animations) = (BTreeSet::new(), BTreeSet::new());
        let wanted = self.wanted();
        for (path, thing) in self.things.iter() {
            let mut missing = thing.missing.clone();
            let surface = self.shown.surfaces.get(path);
            if let Some(surface) = surface.filter(|surface| !surface.is_hidden()) {
                missing.extend(surface.missing().cloned());
                let is_there = |path: &&String| self.things.get(path).is_some();
                animations.extend(surface.animation().filter(is_there));
                missing.extend(self.without_places(path, surface));
                if surface.has_shape() && thing.prim.gives_light {
                    missing.push("It is also a light, but gives off none.".to_owned());
                }
                for material in surface.materials() {
                    if self.things.get(material).is_some() {
                        materials.insert(material);
                    } else {
                        // Inside a copy, the rest of its path is OpenUSD's own and tells nobody
                        // anything.
                        let name = material.rsplit('/').next().unwrap_or(material);
                        missing.push(format!("Its material `{name}` is not in the scene."));
                    }
                }
                let mut refused = surface.refused();
                if let (Some((copy, why)), Some(name)) = (refused.next(), self.things.name(path)) {
                    list.push(left_out(name.text(copy), why, 1 + refused.count()));
                }
            }
            let instead = self.shown.lamps.instead(path);
            if let (Some((copy, what)), Some(name)) = (instead, self.things.name(path)) {
                list.push(Missing {
                    path: name.text(copy),
                    what: what.to_owned(),
                });
            }
            if let Some(instancer) = self.things.instancer(path) {
                let broken = instancer.broken();
                list.extend(broken.map(|(name, count, why)| left_out(name, why, count)));
                missing.extend(instancer.missing(&wanted));
                let instances = instancer.missing_of_instances(&wanted);
                list.extend(instances.map(|(path, what)| Missing {
                    path,
                    what: what.to_owned(),
                }));
                if self.purposes.include(&thing.prim.purpose) {
                    missing.extend(self.lost_prototypes(path, instancer));
                }
            }
            if !missing.is_empty() {
                let name = self.things.first_name(path);
                list.extend(missing.into_iter().map(|what| Missing {
                    path: name.clone(),
                    what,
                }));
            }
        }
        for path in materials {
            let missing = self.shown.surfaces.materials.missing(path);
            list.extend(missing.map(|what| Missing {
                path: self.things.first_name(path),
                what: what.clone(),
            }));
        }
        for path in animations {
            let wrong = self.hydra.wrong_about_animation(path);
            let wrong = wrong.unwrap_or_else(|error| vec![format!("It cannot be read: {error}.")]);
            list.extend(wrong.into_iter().map(|what| Missing {
                path: self.things.first_name(path),
                what,
            }));
        }
        if !self.complaints.is_empty() {
            list.push(Missing {
                path: "/".to_owned(),
                what: format!("OpenUSD finds something wrong: {}.", self.complaints),
            });
        }
        list.extend(self.missing_settings());
        list.sort();
        list.dedup();
        list
    }

    /// Hydra skips some prototypes, and their copies would be gone without a word: those that
    /// are kept in a `class`, although USD's documentation recommends that place, those that
    /// have the instancer itself in them, and those that are elsewhere when the instancer is
    /// in a native instance.
    fn lost_prototypes(&self, path: &str, instancer: &Instancer) -> Vec<String> {
        let unknown = instancer.count_unknown();
        if unknown > 0 && instancer.prototypes().next().is_none() {
            return vec!["It has places for copies, but Hydra finds nothing to copy.".to_owned()];
        }
        let unknown = (unknown > 0).then(|| {
            format!("Nothing says what some of its copies are. Copies left out: {unknown}.")
        });
        let lost = instancer.prototypes().filter_map(|root| {
            let name = self.things.name_of_prototype(path, root);
            let why = match self.things.get(root).map(|root| &root.prim) {
                Some(prim) if prim.instancers.iter().any(|known| known == path) => return None,
                // Hydra also says so about places where nothing is, when all around is copied.
                Some(prim) if !prim.instancers.is_empty() && !prim.source.is_empty() => {
                    format!("Hydra cannot copy {name} into a native instance.")
                }
                _ => format!("Hydra has nothing at {name}, and skips what is in a `class`."),
            };
            let count = instancer.count_shown(root);
            (count > 0).then(|| format!("{why} Copies left out: {count}."))
        });
        lost.chain(unknown).collect()
    }

    fn missing_settings(&self) -> Vec<Missing> {
        let settings = match &self.render_settings {
            Ok(settings) => settings,
            Err(error) => {
                return vec![Missing {
                    path: "/".to_owned(),
                    what: format!("Its render settings cannot be read: {error}."),
                }];
            }
        };
        let Some(found) = &self.settings else {
            return Vec::new();
        };
        let mut missing: Vec<_> = missing_settings(settings)
            .into_iter()
            .map(str::to_owned)
            .collect();
        if found.camera.is_none() {
            missing.push(format!(
                "It asks for the camera `{}`, which is not in the scene.",
                settings.camera
            ));
        }
        let path = &settings.path;
        let missing = missing.into_iter();
        missing
            .map(|what| Missing {
                path: path.clone(),
                what,
            })
            .collect()
    }
}

/// Several copies that are not shown, for the reason of the first one.
fn left_out(path: String, why: &str, count: usize) -> Missing {
    Missing {
        path,
        what: format!("{why} Copies left out, with this one: {count}."),
    }
}

/// Whether a thing is shown where it is, or where its copies are.
fn can_be_shown(prim: &Prim, purposes: Purposes) -> bool {
    match prim.kind.as_str() {
        // Groups, and things that only count for something else.
        "" | "instancer" | "material" | "geomSubset" | "renderSettings" | "renderProduct"
        | "renderVar" | "renderPass" => false,
        // What moves the points of meshes, and how.
        "skeleton" | "skelAnimation" | "skelBlendShape" | "extComputation" => false,
        // What OpenUSD's own programs keep next to a scene, to draw it.
        "task" | "renderBuffer" => false,
        // A camera takes pictures even when it is hidden itself.
        "camera" => true,
        _ => prim.visible && purposes.include(&prim.purpose),
    }
}

fn role(prim: &Prim, missing: &mut Vec<String>) -> Role {
    if prim.instancers.len() > 1 {
        // Never seen from a USD file, which gives every instancer prototypes of its own.
        let what = "Several instancers copy it. Only the copies of the first are shown.";
        missing.push(what.to_owned());
    }
    let kind = prim.kind.as_str();
    let known = ["geometry", "render", "proxy", "guide"];
    if !known.contains(&prim.purpose.as_str()) && kind != "camera" {
        missing.push(format!(
            "Its purpose `{}` is unknown to USD. It is left out.",
            prim.purpose
        ));
        return Role::Nothing;
    }
    match kind {
        "mesh" | "basisCurves" | "sphere" | "cube" | "cylinder" | "cone" | "capsule" | "plane" => {
            Role::Surface
        }
        "rectLight" => Role::Lamp(Kind::Rectangle),
        "diskLight" => Role::Lamp(Kind::Disk),
        "sphereLight" => Role::Lamp(Kind::Sphere),
        "cylinderLight" => Role::Lamp(Kind::Cylinder),
        "distantLight" => Role::Lamp(Kind::Distant),
        "domeLight" => Role::Dome,
        "camera" => Role::Camera,
        _ => {
            missing.push(format!("It is a `{kind}`, which is not shown yet."));
            Role::Nothing
        }
    }
}

impl<T: Target> Shown<T> {
    fn refresh(
        &mut self,
        role: Role,
        visit: &Visit,
        missing: &mut Vec<String>,
        target: &mut T,
    ) -> Result<(), render::Error> {
        match role {
            Role::Surface => self.surfaces.refresh(visit, target)?,
            Role::Lamp(kind) => self.lamps.refresh(visit, kind, missing, target)?,
            Role::Dome => {
                let pictures = &mut self.surfaces.materials.pictures;
                self.lamps.refresh_dome(visit, pictures, missing, target)?;
            }
            Role::Camera => self.cameras.refresh(visit, missing),
            Role::Nothing => {}
        }
        Ok(())
    }

    /// Takes a thing out of sight.
    fn hide(
        &mut self,
        path: &str,
        role: Role,
        about: Topics,
        target: &mut T,
    ) -> Result<(), render::Error> {
        // Everything else is read again in no time.
        let keeps = if matches!(role, Role::Surface | Role::Dome) {
            role
        } else {
            Role::Nothing
        };
        self.leave(path, keeps, target)?;
        self.lamps.hide_dome(path, about, target)?;
        self.surfaces.hide_all(path, about, target)
    }

    /// Takes away what a thing was before, except in the role that it keeps.
    fn leave(&mut self, path: &str, keeps: Role, target: &mut T) -> Result<(), render::Error> {
        if keeps != Role::Surface {
            self.surfaces.remove(path, target)?;
        }
        if !matches!(keeps, Role::Lamp(_)) {
            self.lamps.remove(path, target)?;
        }
        if keeps != Role::Dome {
            let pictures = &mut self.surfaces.materials.pictures;
            self.lamps.remove_dome(path, pictures, target)?;
        }
        if keeps != Role::Camera {
            self.cameras.remove(path);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests;
