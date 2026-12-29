use std::cell::OnceCell;
use std::collections::HashMap;
use std::fmt;
use std::sync::Arc;

use crate::name::Name;

use n3_render as render;

use crate::follow::Following;
use crate::scene::{Camera, Missing, Settings};
use crate::stage::{Error, Stage};

/// Keeps a scene of the renderer the same as an open USD file.
///
/// Whatever happens to the [stage](Self::stage), [`Self::update`] takes over, and only
/// that. Moving a thing never reads or sends its shape again.
pub struct Follower {
    stage: Stage,
    following: Following<render::Scene>,
    // A pointer can cross many parts of the same evaluation. Store one name per
    // prototype part, never a formatted path for each of a million copies.
    names: OnceCell<HashMap<render::Seen, (Arc<Name>, usize)>>,
}

impl Follower {
    pub fn new(stage: Stage) -> Self {
        Self {
            names: OnceCell::new(),
            following: stage.follow(),
            stage,
        }
    }

    pub fn stage(&mut self) -> &mut Stage {
        &mut self.stage
    }

    /// Read the composed prims, including those with nothing to draw.
    pub fn source(&self) -> &Stage {
        &self.stage
    }

    /// Takes over everything that changed since the last time, the first time all of it.
    /// Says whether that was anything. It has to be the same scene every time.
    ///
    /// What cannot be shown does not stop the rest, and is listed in [`Self::missing`].
    /// After an error the scene is half done, and the next call builds it again.
    pub fn update(&mut self, scene: &mut render::Scene) -> Result<bool, Error> {
        self.stage.hand_on_changes(&mut self.following)?;
        let result = self.following.update(scene);
        if !matches!(result, Ok(false)) {
            self.names.take();
        }
        result
    }

    /// At first in the order of the file. New ones come behind the others, and those that
    /// are part of an instance at the end, by name.
    pub fn cameras(&self) -> &[Camera] {
        self.following.cameras()
    }

    /// `None` when the file names no render settings.
    pub fn settings(&self) -> Option<&Settings> {
        self.following.settings()
    }

    /// Whether the file has a light that can be shown, also when it is off or hidden in this
    /// frame. Things that glow are no lights.
    pub fn has_lights(&self) -> bool {
        self.following.has_lights()
    }

    /// What is in the file but not shown right now, or not as the file has it. This is
    /// worked out anew each time, so only ask after [`Self::update`] found something.
    pub fn missing(&self) -> Vec<Missing> {
        let mut missing = self.stage.missing();
        missing.extend(self.following.missing());
        missing
    }

    /// The path a person would look for in the file. See [`Scene::object_path`] for copies.
    ///
    /// [`Scene::object_path`]: crate::Scene::object_path
    pub fn path(&self, seen: render::Seen) -> Option<String> {
        let names = self.names.get_or_init(|| {
            let shown = &self.following.shown;
            let mut names = HashMap::new();
            for (path, surface) in shown.surfaces.iter() {
                if let Some(name) = self.following.things.name(path) {
                    let name = Arc::new(name);
                    for (copy, id) in surface.shown() {
                        names.insert(render::Seen::Object(id), (name.clone(), copy));
                    }
                }
            }
            for (path, copy, id) in shown.lamps.sent() {
                if let Some(name) = self.following.things.name(path) {
                    names.insert(render::Seen::Light(id), (Arc::new(name), copy));
                }
            }
            names
        });
        let (name, copy) = names.get(&seen)?;
        Some(name.text(*copy))
    }

    /// Everything with a surface that is at a path or below it. A mesh whose faces have
    /// different materials is several objects.
    pub fn objects(&self, path: &str) -> Vec<render::ObjectId> {
        let surfaces = self.following.shown.surfaces.iter();
        surfaces
            .filter_map(|(thing, surface)| {
                let copies = self.following.things.name(thing)?.copies_at(path);
                Some(copies.into_iter().flat_map(|copy| surface.objects(copy)))
            })
            .flatten()
            .collect()
    }

    /// Everything that gives light from a place or a direction, at a path or below it.
    pub fn lights(&self, path: &str) -> Vec<render::LightId> {
        let lights = self.following.shown.lamps.sent();
        lights
            .filter(|&(thing, copy, _)| {
                let name = self.following.things.name(thing);
                name.is_some_and(|name| name.copies_at(path).contains(&copy))
            })
            .map(|(.., light)| light)
            .collect()
    }
}

impl fmt::Debug for Follower {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Follower").finish_non_exhaustive()
    }
}
