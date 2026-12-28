//! Compares our pictures with Cycles.
//!
//! One USD file, two renderers. [`Cycles`] settles the view, [`Ours`] draws it, and Cycles
//! draws the reference. Then it draws again what it drew with other random numbers: that
//! difference is the floor, and nobody can be asked to be closer.
//!
//! [`watch`] looks at the other half of the question: how soon a window gets that close. And
//! [`play`] keeps what it shows, for people to look at.

mod blend;
mod brightness;
#[cfg(test)]
mod by_hand;
mod compare;
mod cycles;
mod error;
mod known;
mod live;
mod names;
mod noise;
mod ours;
mod picture;
mod sheet;
#[cfg(test)]
mod testing;
mod visible;
mod window;

pub use blend::run_blend;
pub use brightness::{BrightnessGoal, Measured, Ratio, Verdict};
pub use compare::{Comparison, Goals, JudgedSpot, Light, Numbers, OurError, WholePicture, compare};
pub use cycles::{Angle, Cycles, Drawing, Filter, How, Kind, Look, Note, Object, Request, View};
pub use error::Error;
pub use known::{Deviation, Known, KnownNumbers, compare_with_known};
pub use live::{Closeness, Film, FirstSeconds, Glance, Live, Play, WorstObject, play, watch};
pub use ours::{OurDrawing, Ours};
pub use picture::{Picture, luminance};
pub use sheet::Answer;
pub use visible::Spot;
