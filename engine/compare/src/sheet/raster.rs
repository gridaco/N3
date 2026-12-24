//! Pictures and maps on their way to the page: made to fit, cut out, given colors.

use image::{ImageBuffer, Rgb, RgbImage, imageops};

use super::page::Color;
use crate::Picture;
use crate::visible::screen_value;

type Values = ImageBuffer<Rgb<f32>, Vec<f32>>;

/// Values that are still numbers. They are averaged before they become colors, so that
/// a picture drawn smaller keeps its light.
///
/// All of them are from 0 to 1. The image library cuts off the rest whenever it resizes.
pub struct Raster(Values);

impl Raster {
    /// A picture, as bright as the screen will show it.
    pub fn of_picture(picture: &Picture, exposure: f64) -> Self {
        let shown = |v: f32| (v * exposure as f32).clamp(0.0, 1.0);
        Self::new(
            picture.size(),
            picture.pixels().iter().map(|p| p.map(shown)),
        )
    }

    /// One number from 0 to 1 for each pixel.
    pub fn of_map(map: impl Iterator<Item = f32>, size: [u32; 2]) -> Self {
        Self::new(size, map.map(|v| [v.clamp(0.0, 1.0); 3]))
    }

    fn new([width, height]: [u32; 2], values: impl Iterator<Item = [f32; 3]>) -> Self {
        let values = values.flatten().collect();
        Self(Values::from_raw(width, height, values).expect("one value for each pixel"))
    }

    /// As wide as `width` allows, and how many page pixels one of its pixels takes.
    /// Small pictures only grow by whole numbers, so that every pixel stays a square.
    pub fn fitted(&self, width: u32) -> (Self, f32) {
        let own = self.0.width();
        if own <= width {
            let times = width / own;
            return (self.larger(times), times as f32);
        }
        let scale = width as f32 / own as f32;
        let height = (self.0.height() as f32 * scale).round() as u32;
        let smaller = imageops::resize(&self.0, width, height, imageops::FilterType::Triangle);
        (Self(smaller), scale)
    }

    pub fn cut(&self, [left, top]: [u32; 2], side: u32, times: u32) -> Self {
        Self(imageops::crop_imm(&self.0, left, top, side, side).to_image()).larger(times)
    }

    fn larger(&self, times: u32) -> Self {
        let (width, height) = (self.0.width() * times, self.0.height() * times);
        Self(imageops::resize(
            &self.0,
            width,
            height,
            imageops::FilterType::Nearest,
        ))
    }

    /// The picture as a screen shows it.
    pub fn as_seen(&self) -> RgbImage {
        self.colored(|v| Color(screen(v[0]), screen(v[1]), screen(v[2])))
    }

    /// The first number of each pixel as a color.
    pub fn as_scale(&self, color: impl Fn(f32) -> Color) -> RgbImage {
        self.colored(|v| color(v[0]))
    }

    fn colored(&self, color: impl Fn([f32; 3]) -> Color) -> RgbImage {
        RgbImage::from_fn(self.0.width(), self.0.height(), |x, y| {
            let Color(r, g, b) = color(self.0.get_pixel(x, y).0);
            Rgb([r, g, b])
        })
    }
}

fn screen(value: f32) -> u8 {
    screen_value(value.into())
}
