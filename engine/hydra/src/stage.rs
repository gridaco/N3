use std::fmt;
use std::path::Path;

use glam::DAffine3;
use n3_render as render;

use crate::bridge;
use crate::follow::{Following, Units};
use crate::scene::{Missing, Scene};
use crate::target::{Plain, Target};
use crate::units::{affine, rows, shrinks_to_a_point, to_meters_y_up, usable};

/// A USD file that is open, together with everything it refers to.
///
/// Changes stay in memory. The file is never written.
pub struct Stage {
    stage: cxx::UniquePtr<bridge::Stage>,
    units: Units,
}

impl Stage {
    /// Opens a file at the first frame of its animation, as OpenUSD's own tools do.
    pub fn open(path: impl AsRef<Path>) -> Result<Self, Error> {
        let path = path.as_ref();
        let failed = |reason: String| Error::Open {
            path: path.display().to_string(),
            reason,
        };
        let text = path
            .to_str()
            .ok_or_else(|| failed("the name is not valid UTF-8".to_owned()))?;
        let stage = bridge::open(text).map_err(|error| failed(error.to_string()))?;
        let units = Units {
            meters: stage.meters_per_unit(),
            up_axis: stage.up_axis(),
        };
        if units.meters > 0.0 && units.meters.is_finite() {
            Ok(Self { stage, units })
        } else {
            Err(failed(format!("its unit is {} meters long", units.meters)))
        }
    }

    /// Shows the cages of smooth meshes, and not the surfaces that they stand for. That is
    /// how a file looks to programs that do not smooth.
    pub fn with_cages(mut self) -> Self {
        self.stage.pin_mut().show_cages();
        self
    }

    /// Goes to another frame of the animation, or between two.
    pub fn show_frame(&mut self, frame: f64) {
        self.stage.pin_mut().show_frame(frame);
    }

    /// Reads everything there is to draw. A part that cannot be read does not stop the
    /// rest. It is listed in [`Scene::missing`].
    pub fn read(&mut self) -> Result<Scene, Error> {
        let (mut following, mut plain) = (self.follow(), Plain::default());
        self.hand_on_changes(&mut following)?;
        following.update(&mut plain)?;
        let mut scene = following.scene(plain);
        scene.missing.splice(0..0, self.missing());
        Ok(scene)
    }

    /// What a person means when they grab the thing at `path`: the outermost instance
    /// around it, or without one the thing itself. Everything in an instance is shared
    /// with other copies, so only the whole instance can go somewhere by itself.
    ///
    /// `None` when there is nothing at the path.
    pub fn handle(&self, path: &str) -> Option<String> {
        let (instancer, copy) = path.split_at(path.find('[').unwrap_or(path.len()));
        let outermost = self.stage.outermost(instancer).ok()?;
        match copy.split_inclusive(']').next() {
            Some(number) if outermost == instancer => Some(outermost + number),
            _ => Some(outermost),
        }
    }

    /// Where something is: the transform from its own space to meters with Y up.
    pub fn place_of(&self, path: &str) -> Result<DAffine3, Error> {
        refuse_numbers(path)?;
        let to_world = self.stage.to_world(path);
        let to_world = to_world.map_err(|error| Error::place(path, error.to_string()))?;
        let to_world = affine(&to_world).map_err(|why| Error::place(path, why))?;
        Ok(self.to_ours() * to_world)
    }

    /// Puts something elsewhere in the world. The transform is of the same kind as the one
    /// from [`Self::place_of`]. From then on the thing keeps its place in whatever is
    /// around it, in all frames, so it goes along when that moves.
    ///
    /// Something inside an instance cannot move by itself, and neither can a copy that is
    /// only a number in the lists of a point instancer. [`Self::handle`] finds the
    /// instance.
    pub fn place(&mut self, path: &str, to_world: DAffine3) -> Result<(), Error> {
        refuse_numbers(path)?;
        let to_world = usable(to_world).map_err(|why| Error::place(path, why))?;
        let around = self.stage.parent_to_world(path);
        let around = around.map_err(|error| Error::place(path, error.to_string()))?;
        let around = affine(&around)
            .ok()
            .filter(|to_world| !shrinks_to_a_point(to_world));
        let around = around.ok_or_else(|| {
            Error::place(path, "the transform of what is around it cannot be undone")
        })?;
        let to_parent = (self.to_ours() * around).inverse() * to_world;
        let done = self.stage.set_to_parent(path, rows(to_parent));
        done.map_err(|error| Error::place(path, error.to_string()))
    }

    /// Lays a text in USD's own format over the file, in place of the last one.
    #[cfg(test)]
    pub(crate) fn overlay(&mut self, text: &str) {
        let text = format!("#usda 1.0\n{text}");
        self.stage.pin_mut().overlay(&text).unwrap();
    }

    /// The same file with the same changes, opened as if for the first time.
    #[cfg(test)]
    pub(crate) fn again(&self) -> Self {
        Self {
            stage: self.stage.again().unwrap(),
            units: self.units.clone(),
        }
    }

    fn to_ours(&self) -> DAffine3 {
        to_meters_y_up(self.units.meters, &self.units.up_axis)
    }

    /// Follows the scene from its beginning.
    pub(crate) fn follow<T: Target>(&self) -> Following<T> {
        Following::new(self.stage.hydra(), self.units.clone())
    }

    /// Lets somebody who follows the scene know what was changed.
    pub(crate) fn hand_on_changes<T: Target>(
        &mut self,
        to: &mut Following<T>,
    ) -> Result<(), Error> {
        to.turn_to(self.changed_hydra()?);
        Ok(())
    }

    /// The Hydra scene, which knows of all changes.
    pub(crate) fn changed_hydra(&mut self) -> Result<cxx::UniquePtr<bridge::Hydra>, Error> {
        let done = self.stage.pin_mut().hand_on_changes();
        done.map_err(|error| Error::Read {
            reason: error.to_string(),
        })?;
        Ok(self.stage.hydra())
    }

    /// What OpenUSD could not put together, such as a file that is not there.
    pub(crate) fn missing(&self) -> Vec<Missing> {
        let problems = self.stage.problems().into_iter();
        problems
            .map(|problem| Missing {
                path: problem.path,
                what: problem.text,
            })
            .collect()
    }
}

fn refuse_numbers(path: &str) -> Result<(), Error> {
    if path.contains('[') {
        let why =
            "it is only a number in the lists of a point instancer, and has no place of its own";
        return Err(Error::place(path, why));
    }
    Ok(())
}

impl fmt::Debug for Stage {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Stage").finish_non_exhaustive()
    }
}

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("cannot open {path}: {reason}")]
    Open { path: String, reason: String },
    #[error("cannot read the scene: {reason}")]
    Read { reason: String },
    /// Something cannot be put anywhere, or it is not clear where it is.
    #[error("{path}: {reason}")]
    Place { path: String, reason: String },
    /// The renderer cannot take anything more. What it refuses only about one thing is
    /// listed as missing instead.
    #[error(transparent)]
    Render(#[from] render::Error),
}

impl Error {
    fn place(path: &str, reason: impl Into<String>) -> Self {
        Self::Place {
            path: path.to_owned(),
            reason: reason.into(),
        }
    }
}

#[cfg(test)]
mod tests;
