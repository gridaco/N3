//! Turns a material as USD describes it into one that the renderer can draw. Nothing in
//! here knows OpenUSD or needs a graphics card.

mod library;
mod network;
mod nodes;
mod pictures;
mod steps;
mod surface;
#[cfg(test)]
mod testing;
mod value;
mod walk;
mod wiring;
