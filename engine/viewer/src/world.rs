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
        };
        world.follow()?;
        Ok(world)
    }

    /// The file's name.
    pub fn name(&self) -> String {
        let name = self.path.file_name().unwrap_or(self.path.as_os_str());
        name.to_string_lossy().into_owned()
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

    /// What is not shown, or not as the file has it.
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

    /// Hands the renderer what has changed. Says whether that was anything.
    pub fn follow(&mut self) -> Result<bool, Error> {
        let has_changed = self.follower.update(&mut self.scene)?;
        if has_changed {
            self.missing = reasons(&self.follower.missing());
        }
        Ok(has_changed)
    }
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
    use super::*;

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
