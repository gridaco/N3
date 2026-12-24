//! A page that grows downward: text, plain shapes and pictures.

use std::path::Path;

use ab_glyph::{Font, FontRef, PxScale, ScaleFont, VariableFont, point};
use image::{Rgb, RgbImage};

use crate::Error;

pub const WIDTH: u32 = 2000;
pub const MARGIN: f32 = 28.0;

pub const PAPER: Color = Color(250, 250, 248);
pub const INK: Color = Color(25, 25, 25);
pub const GRAY: Color = Color(102, 102, 102);
pub const FAINT: Color = Color(194, 194, 194);
pub const WASH: Color = Color(231, 231, 231);
pub const BLUE: Color = Color(37, 125, 224);
pub const GREEN: Color = Color(0, 138, 23);
pub const AMBER: Color = Color(196, 125, 0);
pub const RED: Color = Color(200, 46, 48);

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Color(pub u8, pub u8, pub u8);

impl Color {
    /// This color with some of another one in it.
    pub fn toward(self, other: Self, amount: f32) -> Self {
        let mix =
            |a: u8, b: u8| (f32::from(a) + (f32::from(b) - f32::from(a)) * amount).round() as u8;
        Self(
            mix(self.0, other.0),
            mix(self.1, other.1),
            mix(self.2, other.2),
        )
    }
}

/// How text looks: the height of its letters' box in pixels, its color, and whether it is bold.
#[derive(Clone, Copy, Debug)]
pub struct Style {
    pub size: f32,
    pub color: Color,
    pub bold: bool,
}

pub const fn plain(size: f32, color: Color) -> Style {
    Style {
        size,
        color,
        bold: false,
    }
}

pub const fn bold(size: f32) -> Style {
    Style {
        size,
        color: INK,
        bold: true,
    }
}

pub struct Page {
    canvas: RgbImage,
    regular: FontRef<'static>,
    heavy: FontRef<'static>,
    /// How far down the page is filled.
    pub y: f32,
}

impl Page {
    pub fn new() -> Self {
        let font = |weight| {
            let bytes = include_bytes!("../../../../assets/fonts/inter/InterVariable.ttf");
            let mut font =
                FontRef::try_from_slice(bytes).expect("the font in the repository is whole");
            font.set_variation(b"wght", weight);
            font
        };
        let Color(r, g, b) = PAPER;
        Self {
            canvas: RgbImage::from_pixel(WIDTH, 1, Rgb([r, g, b])),
            regular: font(400.0),
            heavy: font(600.0),
            y: MARGIN,
        }
    }

    /// Writes the page as PNG, cut below its last line.
    pub fn save(mut self, path: &Path) -> Result<(), Error> {
        let bottom = self.y + MARGIN;
        self.reach(bottom);
        let page = image::imageops::crop_imm(&self.canvas, 0, 0, WIDTH, bottom as u32);
        page.to_image()
            .save(path)
            .map_err(|why| Error::file(path, why))
    }

    /// Makes the page at least this long.
    fn reach(&mut self, bottom: f32) {
        let bottom = bottom.ceil() as u32;
        if bottom > self.canvas.height() {
            let Color(r, g, b) = PAPER;
            let mut longer = RgbImage::from_pixel(WIDTH, bottom + 1000, Rgb([r, g, b]));
            image::imageops::replace(&mut longer, &self.canvas, 0, 0);
            self.canvas = longer;
        }
    }

    // --------------------------------------------------------------- text

    fn font(&self, style: Style) -> (&FontRef<'static>, PxScale) {
        let font = if style.bold {
            &self.heavy
        } else {
            &self.regular
        };
        // The library measures a font by its line, people by its letters.
        let per_letter = font.height_unscaled() / font.units_per_em().unwrap_or(1.0);
        (font, PxScale::from(style.size * per_letter))
    }

    pub fn width(&self, text: &str, style: Style) -> f32 {
        let (font, scale) = self.font(style);
        let font = font.as_scaled(scale);
        text.chars().map(|c| font.h_advance(font.glyph_id(c))).sum()
    }

    /// Writes one line. `y` is where the letters stand.
    pub fn text(&mut self, x: f32, y: f32, text: &str, style: Style) {
        self.reach(y + style.size);
        let (font, scale) = self.font(style);
        let (font, scaled) = (font.clone(), font.as_scaled(scale));
        let mut glyphs = Vec::new();
        let mut at = x;
        for c in text.chars() {
            let id = scaled.glyph_id(c);
            glyphs.push(id.with_scale_and_position(scale, point(at, y)));
            at += scaled.h_advance(id);
        }
        for outline in glyphs
            .into_iter()
            .filter_map(|glyph| font.outline_glyph(glyph))
        {
            let corner = outline.px_bounds().min;
            outline.draw(|dx, dy, cover| {
                self.blend(
                    corner.x as i64 + i64::from(dx),
                    corner.y as i64 + i64::from(dy),
                    style.color,
                    cover,
                );
            });
        }
    }

    /// Writes one line that ends at `x`.
    pub fn text_to(&mut self, x: f32, y: f32, text: &str, style: Style) {
        self.text(x - self.width(text, style), y, text, style);
    }

    /// Writes as many lines as it takes and returns where the last one stands.
    pub fn paragraph(&mut self, x: f32, y: f32, width: f32, text: &str, style: Style) -> f32 {
        let lines = self.wrapped(text, width, style);
        let step = style.size * 1.35;
        for (i, line) in lines.iter().enumerate() {
            self.text(x, y + step * i as f32, line, style);
        }
        y + step * (lines.len() as f32 - 1.0)
    }

    fn wrapped(&self, text: &str, width: f32, style: Style) -> Vec<String> {
        let mut lines = vec![String::new()];
        for word in text.split(' ') {
            let line = lines.last_mut().expect("there is always one");
            let longer = if line.is_empty() {
                word.to_owned()
            } else {
                format!("{line} {word}")
            };
            if line.is_empty() || self.width(&longer, style) <= width {
                *line = longer;
            } else {
                lines.push(word.to_owned());
            }
        }
        lines
    }

    /// The text, cut with dots when it is wider than `width`.
    pub fn fitted(&self, text: &str, width: f32, style: Style) -> String {
        if self.width(text, style) <= width {
            return text.to_owned();
        }
        let mut cut: String = text.to_owned();
        while !cut.is_empty() && self.width(&format!("{cut}…"), style) > width {
            cut.pop();
        }
        format!("{}…", cut.trim_end_matches([' ', ',']))
    }

    // -------------------------------------------------------------- shapes

    fn blend(&mut self, x: i64, y: i64, color: Color, cover: f32) {
        if x < 0 || y < 0 || x >= i64::from(WIDTH) || y >= i64::from(self.canvas.height()) {
            return;
        }
        let pixel = self.canvas.get_pixel_mut(x as u32, y as u32);
        let Color(r, g, b) =
            Color(pixel[0], pixel[1], pixel[2]).toward(color, cover.clamp(0.0, 1.0));
        *pixel = Rgb([r, g, b]);
    }

    /// Fills everything within a frame that `inside` says yes to, with smooth edges.
    fn fill(
        &mut self,
        [left, top, right, bottom]: [f32; 4],
        color: Color,
        inside: impl Fn(f32, f32) -> bool,
    ) {
        self.reach(bottom);
        for y in top.floor() as i64..bottom.ceil() as i64 {
            for x in left.floor() as i64..right.ceil() as i64 {
                let hits = (0..16).filter(|i| {
                    let (dx, dy) = ((i % 4) as f32 / 4.0 + 0.125, (i / 4) as f32 / 4.0 + 0.125);
                    inside(x as f32 + dx, y as f32 + dy)
                });
                let cover = hits.count() as f32 / 16.0;
                if cover > 0.0 {
                    self.blend(x, y, color, cover);
                }
            }
        }
    }

    pub fn rectangle(&mut self, area: [f32; 4], color: Color) {
        self.rounded(area, 0.0, color);
    }

    pub fn rounded(&mut self, area: [f32; 4], radius: f32, color: Color) {
        let [left, top, right, bottom] = area;
        self.fill(area, color, |x, y| {
            let dx = (left + radius - x).max(x - right + radius).max(0.0);
            let dy = (top + radius - y).max(y - bottom + radius).max(0.0);
            x >= left
                && x < right
                && y >= top
                && y < bottom
                && dx * dx + dy * dy <= radius * radius.max(1e-6)
        });
    }

    /// An empty frame around an area, drawn outside of it.
    pub fn frame(&mut self, [left, top, right, bottom]: [f32; 4], thick: f32, color: Color) {
        let (l, t, r, b) = (left - thick, top - thick, right + thick, bottom + thick);
        for side in [
            [l, t, r, top],
            [l, bottom, r, b],
            [l, top, left, bottom],
            [right, top, r, bottom],
        ] {
            self.rectangle(side, color);
        }
    }

    pub fn dot(&mut self, x: f32, y: f32, radius: f32, color: Color) {
        let area = [x - radius, y - radius, x + radius, y + radius];
        self.fill(area, color, |px, py| {
            (px - x).powi(2) + (py - y).powi(2) <= radius * radius
        });
    }

    /// A filled circle with one or two white letters in it.
    pub fn badge(&mut self, x: f32, y: f32, radius: f32, text: &str, color: Color) {
        self.dot(x, y, radius, color);
        let style = Style {
            size: radius * 1.3,
            color: Color(255, 255, 255),
            bold: true,
        };
        self.text(
            x - self.width(text, style) / 2.0,
            y + style.size * 0.36,
            text,
            style,
        );
    }

    pub fn picture(&mut self, x: f32, y: f32, picture: &RgbImage) {
        self.reach(y + picture.height() as f32);
        image::imageops::replace(&mut self.canvas, picture, x as i64, y as i64);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_letter_the_sheets_use_is_in_the_font() {
        let page = Page::new();
        for c in "aZ09.,:%+−±×–…“”’·✓✗≈?".chars() {
            assert_ne!(page.regular.glyph_id(c).0, 0, "{c} is missing");
            assert_ne!(page.heavy.glyph_id(c).0, 0, "{c} is missing");
        }
    }

    #[test]
    fn long_text_is_broken_between_words() {
        let page = Page::new();
        let style = plain(24.0, INK);
        let lines = page.wrapped("one two three four five six", 120.0, style);
        assert!(lines.len() > 1);
        assert!(lines.iter().all(|line| page.width(line, style) <= 120.0));
        assert_eq!(lines.join(" "), "one two three four five six");
        assert!(page.fitted("a very long name", 100.0, style).ends_with('…'));
    }

    #[test]
    fn bold_text_is_wider() {
        let page = Page::new();
        assert!(page.width("Cycles", bold(24.0)) > page.width("Cycles", plain(24.0, INK)));
    }
}
