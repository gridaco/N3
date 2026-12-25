//! What a material wants to know about its pictures. Whoever has the files answers.

use std::sync::Arc;

use glam::UVec2;

use super::value::File;

pub trait Pictures {
    /// Finds a picture and keeps it for the material. A gray one becomes a color when its
    /// pixels have no room for so many numbers. The error is a sentence for people.
    fn find(&mut self, file: &File, colors: Colors, room: usize) -> Result<Picture, String>;
}

/// What the numbers in a picture mean.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Colors {
    /// Nothing but numbers, or light that is ready to use.
    Plain,
    /// Made for screens, as most pictures of colors are.
    Srgb,
    /// By USD's rule: whatever the file says, or else sRGB for colors with 8 bits.
    Auto,
    /// Another color space, by its name in OpenUSD.
    Named(Arc<str>),
}

impl Colors {
    pub fn named(space: &str) -> Self {
        match space {
            "" | "raw" | "Raw" | "data" | "none" | "identity" | "lin_rec709" | "lin_srgb"
            | "lin_rec709_scene" => Self::Plain,
            "sRGB" | "srgb_texture" | "srgb_rec709_scene" => Self::Srgb,
            "auto" => Self::Auto,
            other => Self::Named(other.into()),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Picture {
    /// What the owner of the pictures calls it.
    pub number: u32,
    pub size: UVec2,
    /// How many numbers a pixel has: one is gray, two are gray and alpha, three are a color,
    /// four are a color and alpha.
    pub channels: usize,
    /// For a picture that is made of several.
    pub tiles: Option<Tiles>,
}

/// How the tiles of a picture lie. Each of them is a square of places from one whole number
/// to the next.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Tiles {
    /// The lower left corner of all of them.
    pub first: UVec2,
    /// How many lie side by side and above each other.
    pub count: UVec2,
}
