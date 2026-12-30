//! A path tracing renderer for creative tools.
//!
//! It knows shapes, materials, lights and cameras, and draws with the graphics device its
//! caller already opened. It knows nothing about files, windows, time or who is calling.
//!
//! Programs that mix its pictures with drawings of their own find what they need at [`Role`],
//! [`Material::artwork`], [`Sky::backdrop`] and [`Renderer::paint_layer`]. `examples/host.rs` is a
//! small one that does all of it.
//!
//! Preparing large scenes is work for all processor cores, by the threads of `rayon`. Programs that
//! want to keep some for themselves give it fewer, or set `RAYON_NUM_THREADS`. The thread that calls
//! only waits for the others, which can take long on a busy computer. It works along when the program
//! makes it one of them, with `ThreadPoolBuilder::use_current_thread`.

mod camera;
mod error;
mod filter;
mod gpu;
mod live;
mod marks;
mod openpbr;
mod picture;
mod range;
mod renderer;
mod scene;
mod threads;
mod trace;

pub use camera::{Camera, Lens, Projection};
pub use error::{Error, SceneError};
pub use gpu::Needs;
pub use live::LivePicture;
pub use picture::{FirstHit, Guide, Guides, Picture, Seen};
pub use renderer::{
    Grid, Inspection, InspectionStyle, InspectionView, PointMap, Renderer, Shading,
};
pub use scene::{
    Beam, Beyond, Binary, Bounds, Curves, Encoding, Layer, Light, LightForm, LightId, Material,
    MaterialId, NamedValues, Network, Object, ObjectId, OpenPbr, Rays, Role, Scene, Setting, Shape,
    ShapeId, Sky, Space, Step, Tangents, Texture, TextureId, Unary, Values, Wire,
};
pub use trace::RaySearch;
// Their types are part of this interface, so callers need exactly these versions.
pub use {glam, wgpu};
