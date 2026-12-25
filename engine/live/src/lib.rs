//! Live pictures without noise, for windows.
//!
//! [`n3_render`] draws, [`n3_denoise`] takes the noise out, and neither knows the other. This
//! part decides who of them does what and when.

mod clean;

pub use clean::CleanPicture;
