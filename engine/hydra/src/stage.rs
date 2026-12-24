use std::fmt;
use std::path::Path;

use crate::bridge;
use crate::read::read;
use crate::scene::Scene;

/// A USD file that is open, together with everything it refers to.
pub struct Stage {
    hydra: cxx::UniquePtr<bridge::Scene>,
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
        let hydra = bridge::open(text).map_err(|error| failed(error.to_string()))?;
        let meters = hydra.meters_per_unit();
        if meters > 0.0 && meters.is_finite() {
            Ok(Self { hydra })
        } else {
            Err(failed(format!("its unit is {meters} meters long")))
        }
    }

    /// Goes to another frame of the animation, or between two.
    pub fn show_frame(&mut self, frame: f64) {
        self.hydra.show_frame(frame);
    }

    /// Reads everything there is to draw. A part that cannot be read does not stop the
    /// rest. It is listed in [`Scene::missing`].
    pub fn read(&self) -> Result<Scene, Error> {
        read(&self.hydra).map_err(|error| Error::Read {
            reason: error.to_string(),
        })
    }
}

impl fmt::Debug for Stage {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Stage").finish_non_exhaustive()
    }
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum Error {
    #[error("cannot open {path}: {reason}")]
    Open { path: String, reason: String },
    #[error("cannot read the scene: {reason}")]
    Read { reason: String },
}

#[cfg(test)]
mod tests;
