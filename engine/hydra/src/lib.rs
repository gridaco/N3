//! Reads a Hydra scene and hands it to the renderer.
//!
//! Hydra is the part of OpenUSD that tells renderers what there is to draw. This crate
//! asks it for a USD file and answers with plain data in meters, right-handed, with Y up.
//! [`Scene::fill`] puts that into a scene of the renderer. What gets lost on the way is
//! listed, with the reason.
//!
//! ```no_run
//! let scene = n3_hydra::Stage::open("room.usda")?.read()?;
//! for (index, object) in scene.objects.iter().enumerate() {
//!     let triangles = scene.shapes[object.shape as usize].triangles.len();
//!     println!("{}: {triangles} triangles", scene.object_path(index));
//! }
//! # Ok::<(), n3_hydra::Error>(())
//! ```

mod bridge;
mod cameras;
mod color;
mod copies;
mod fill;
mod lights;
mod mesh;
mod polygon;
mod read;
mod scene;
mod solids;
mod stage;
mod units;

pub use fill::Filled;
pub use scene::{
    Camera, DomeLight, Missing, Object, Projection, RectLight, Scene, Settings, Shape, Values,
};
pub use stage::{Error, Stage};
