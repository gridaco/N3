//! Reads a Hydra scene, hands it to the renderer and keeps it up to date.
//!
//! Hydra is the part of OpenUSD that tells renderers what there is to draw, and what has
//! changed. This crate asks it for a USD file. A [`Follower`] keeps a scene of the renderer
//! the same as the file, and only touches what is different. [`Stage::read`] gives
//! everything once, as plain data. Both are in meters, right-handed, with Y up, and list
//! what gets lost on the way, with the reason.
//!
//! Programs that show USD with Hydra have a scene of their own. A [`HostFollower`] keeps up
//! with that.
//!
//! ```no_run
//! # fn show(renderer: &n3_render::Renderer) -> Result<(), Box<dyn std::error::Error>> {
//! let stage = n3_hydra::Stage::open("room.usda")?;
//! let mut scene = renderer.new_scene()?;
//! let mut follower = n3_hydra::Follower::new(stage);
//! follower.update(&mut scene)?;
//!
//! // Later, one box moves. Everything else in the scene stays as it is.
//! let mut place = follower.stage().place_of("/Room/TallBox")?;
//! place.translation.x += 0.5;
//! follower.stage().place("/Room/TallBox", place)?;
//! follower.update(&mut scene)?;
//! # Ok(())
//! # }
//! ```

mod bridge;
mod brought;
mod cameras;
mod color;
mod copies;
mod difference;
mod fill;
mod fingerprint;
mod follow;
mod follower;
mod host;
mod lamps;
mod lights;
mod material;
mod materials;
mod mesh;
mod name;
mod networks;
mod pictures;
mod polygon;
mod read;
mod scene;
mod shared;
mod smooth;
mod solids;
mod split;
mod stage;
mod surfaces;
mod tangents;
mod target;
#[cfg(test)]
mod testing;
mod things;
mod units;
mod values;

/// The Hydra scene of another program. In C++, where it comes from, this is `n3::hydra::Hydra`.
pub use bridge::Hydra as HostScene;
pub use bridge::{Inspection, PrimInfo, Property};
pub use follow::Purposes;
pub use follower::Follower;
pub use host::HostFollower;
pub use scene::{
    Camera, Curves, DomeLight, Lens, Light, Material, Missing, NamedValues, Object, Projection,
    Scene, Settings, Shape, Values,
};
pub use stage::{Error, Placed, SourceMesh, Stage, Time};
