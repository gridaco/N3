//! An open USD file and the renderer's copy of it, which follows every change.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use glam::DAffine3;
use n3_hydra::{Camera, Follower, Missing, Stage};
use n3_render::{Renderer, Scene, Seen};

use crate::Error;

#[derive(Debug)]
pub struct World {
    path: PathBuf,
    /// What the renderer draws.
    pub scene: Scene,
    follower: Follower,
    missing: Vec<Reason>,
    /// Something changed since somebody last looked at what is missing.
    is_outdated: bool,
}

/// Why something is not shown, or not as the file has it, and where.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Reason {
    pub what: String,
    pub paths: Vec<String>,
}

impl World {
    pub fn open(path: &Path, renderer: &Renderer) -> Result<Self, Error> {
        let mut world = Self {
            path: path.to_owned(),
            scene: renderer.new_scene()?,
            follower: Follower::new(Stage::open(path)?),
            missing: Vec::new(),
            is_outdated: false,
        };
        world.follow()?;
        world.look_again();
        Ok(world)
    }

    /// The file's name.
    pub fn name(&self) -> String {
        name_of(&self.path)
    }

    pub fn cameras(&self) -> &[Camera] {
        self.follower.cameras()
    }

    /// The camera the file wants to be seen through: the one in its render settings, or
    /// its first.
    pub fn first_camera(&self) -> Option<usize> {
        let settings = self.follower.settings();
        let asked = settings.and_then(|settings| settings.camera);
        asked.or((!self.cameras().is_empty()).then_some(0))
    }

    /// What is not shown, or not as the file has it. See [`Self::look_again`].
    pub fn missing(&self) -> &[Reason] {
        &self.missing
    }

    /// What a person means who points at something: the whole instance it is part of, or
    /// the thing itself. This is a path in the file.
    pub fn thing(&mut self, seen: Seen) -> Option<String> {
        let path = self.follower.path(seen)?;
        self.follower.stage().handle(&path)
    }

    /// All that can be seen at a path and below it.
    pub fn parts(&self, path: &str) -> Vec<Seen> {
        let objects = self.follower.objects(path).into_iter().map(Seen::Object);
        let lights = self.follower.lights(path).into_iter().map(Seen::Light);
        objects.chain(lights).collect()
    }

    /// Where something is. The error says why it cannot go anywhere else.
    pub fn place_of(&mut self, path: &str) -> Result<DAffine3, Error> {
        Ok(self.follower.stage().place_of(path)?)
    }

    /// Puts something elsewhere. The file stays as it is.
    pub fn place(&mut self, path: &str, to_world: DAffine3) -> Result<(), Error> {
        self.follower.stage().place(path, to_world)?;
        Ok(())
    }

    /// Hands the renderer what has changed.
    pub fn follow(&mut self) -> Result<(), Error> {
        self.is_outdated |= self.follower.update(&mut self.scene)?;
        Ok(())
    }

    /// Finds out again what is missing, if anything has changed. Says whether it has.
    ///
    /// This goes through everything in the scene, and a hundred thousand things take longer
    /// than a hand can wait. So it is not part of every step that a hand makes.
    pub fn look_again(&mut self) -> bool {
        let is_outdated = std::mem::take(&mut self.is_outdated);
        if is_outdated {
            self.missing = reasons(&self.follower.missing());
        }
        is_outdated
    }
}

/// A file's name without its folders.
pub fn name_of(path: &Path) -> String {
    let name = path.file_name().unwrap_or(path.as_os_str());
    name.to_string_lossy().into_owned()
}

/// Collects the paths that share a reason, in the order the reasons first came.
fn reasons(missing: &[Missing]) -> Vec<Reason> {
    let mut reasons: Vec<Reason> = Vec::new();
    let mut places = HashMap::new();
    for Missing { path, what } in missing {
        let place = *places.entry(what).or_insert_with(|| {
            reasons.push(Reason {
                what: what.clone(),
                paths: Vec::new(),
            });
            reasons.len() - 1
        });
        reasons[place].paths.push(path.clone());
    }
    reasons
}

#[cfg(test)]
mod tests {
    use n3_render::RaySearch;

    use super::*;
    use crate::testing::{fixture, gpu};

    #[test]
    fn a_mesh_with_several_materials_is_one_thing() {
        let (device, queue) = gpu();
        let renderer = Renderer::new(device, queue, RaySearch::Software).unwrap();
        let scene = fixture("museum/materials/binding/binding/parts/backsplash.usda");
        let mut world = World::open(&scene, &renderer).unwrap();
        let tiles = world.parts("/Backsplash/Tiles");
        assert_eq!(tiles.len(), 3, "white, blue and black ones");
        for part in tiles {
            assert_eq!(world.thing(part).as_deref(), Some("/Backsplash/Tiles"));
        }
    }

    #[test]
    fn a_reason_is_told_once_with_all_its_places() {
        let missing = [
            ("/A", "Too soft."),
            ("/B", "Too hard."),
            ("/C", "Too soft."),
        ];
        let missing = missing.map(|(path, what)| Missing {
            path: path.to_owned(),
            what: what.to_owned(),
        });
        let [soft, hard] = &reasons(&missing)[..] else {
            panic!("there are two reasons");
        };
        assert_eq!(
            (&soft.what[..], &soft.paths[..]),
            ("Too soft.", &["/A".to_owned(), "/C".to_owned()][..])
        );
        assert_eq!(
            (&hard.what[..], &hard.paths[..]),
            ("Too hard.", &["/B".to_owned()][..])
        );
    }
}
