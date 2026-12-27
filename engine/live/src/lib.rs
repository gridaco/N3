//! Pictures without noise: live ones for windows, and finished ones for whoever can wait.
//!
//! [`n3_render`] draws, [`n3_denoise`] takes the noise out, and neither knows the other. This
//! part decides who of them does what and when.

mod clean;
mod finished;

pub use clean::CleanPicture;
pub use finished::Cleaner;
pub use n3_denoise::Error as NoiseError;
