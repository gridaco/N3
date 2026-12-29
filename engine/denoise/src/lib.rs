//! Takes the noise out of pictures that a path tracer has not finished yet.
//!
//! [`Still`] is for a picture that stands still, [`Moving`] for pictures in motion.
//!
//! It works on Macs with Apple silicon only, with the caller's `wgpu` device.

mod error;
mod layer;
mod metal;
mod moving;
mod still;
#[cfg(test)]
mod testing;

pub use error::Error;
pub use layer::Layer;
pub use moving::{Frame, Moving, Optics};
pub use still::{Quality, Still};
// Their types are part of this interface, so callers need exactly these versions.
pub use wgpu;
