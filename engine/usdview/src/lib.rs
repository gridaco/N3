//! The renderer as a plug-in for programs that show USD with Hydra, such as Pixar's `usdview`.
//!
//! The program brings the scene, the camera, and the buffers that the picture goes into. The C++
//! part speaks with Hydra. Whenever that asks for a picture, it lets a `Drawing` go on for a moment,
//! and copies what that has.

mod bridge;
mod drawing;
mod handover;
mod view;
