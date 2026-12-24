//! A path tracing renderer for creative tools.
//!
//! It knows shapes, materials, lights and cameras, and draws with the graphics device its
//! caller already opened. It knows nothing about files, windows, time or who is calling.

mod camera;
mod error;
mod filter;
mod gpu;
mod live;
mod picture;
mod range;
mod renderer;
mod scene;
mod trace;

pub use camera::{Camera, Projection};
pub use error::{Error, SceneError};
pub use gpu::Needs;
pub use live::LivePicture;
pub use picture::{FirstHit, Picture, Seen};
pub use renderer::Renderer;
pub use scene::{
    BaseColor, Beam, Bounds, Light, LightForm, LightId, Material, MaterialId, Object, ObjectId,
    Scene, Shape, ShapeId, Sky, Values,
};
pub use trace::RaySearch;
// Their types are part of this interface, so callers need exactly these versions.
pub use {glam, wgpu};
