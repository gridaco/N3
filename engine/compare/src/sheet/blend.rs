//! Let the fixture describe the page. Use one fixed transform for every
//! linear input, including each intermediate compositor pass and crop.

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

use serde::Deserialize;
use serde_json::json;

use super::page::{BLUE, GRAY, INK, MARGIN, Page, WASH, WIDTH, bold, plain};
use super::raster::Raster;
use crate::{OurError, Picture, luminance};

#[derive(Deserialize)]
struct Layout {
    title: String,
    subtitle: String,
    rows: Vec<Row>,
    credit: String,
}

#[derive(Deserialize)]
struct Row {
    title: String,
    cells: Vec<(String, String)>,
    crop: Option<[u32; 3]>,
}

/// Same rectangle, in full-resolution pixels from the top left, in every column.
fn region(picture: &Picture, crop: Option<[u32; 3]>) -> Result<Vec<[f32; 3]>, OurError> {
    let [width, height] = picture.size();
    let Some([x, y, side]) = crop else {
        return Ok(picture.pixels().to_vec());
    };
    if side == 0 || x.saturating_add(side) > width || y.saturating_add(side) > height {
        return Err("crop outside the picture".into());
    }
    let mut pixels = Vec::new();
    for row in y..y + side {
        let at = (row * width + x) as usize;
        pixels.extend_from_slice(&picture.pixels()[at..at + side as usize]);
    }
    Ok(pixels)
}

pub(crate) fn write(dir: &Path) -> Result<(), OurError> {
    let layout: Layout = serde_json::from_slice(&fs::read(dir.join("layout.json"))?)?;
    let mut page = Page::new();
    let mut pictures = BTreeMap::new();
    let mut numbers = Vec::new();
    page.text(MARGIN, 62., &layout.title, bold(42.));
    page.text(MARGIN, 99., &layout.subtitle, plain(26., GRAY));
    page.y = 125.;
    for row in &layout.rows {
        if row.cells.is_empty() || row.cells.len() > 8 {
            return Err("a row needs one to eight columns".into());
        }
        page.rectangle([MARGIN, page.y, WIDTH as f32 - MARGIN, page.y + 2.], WASH);
        page.text(MARGIN, page.y + 39., &row.title, bold(29.));
        let n = row.cells.len() as u32;
        let width = (WIDTH - 2 * MARGIN as u32 - 12 * (n - 1)) / n;
        let mut high = 0;
        let mut first = None;
        let mut previous = None;
        let mut cells = Vec::new();
        for (i, (file, label)) in row.cells.iter().enumerate() {
            let x = MARGIN + i as f32 * (width + 12) as f32;
            let style = plain(24., INK);
            if page.width(label, style) > width as f32 {
                return Err(format!("label is too long for its column: {label}").into());
            }
            let path = dir.join(file);
            if !path.exists() {
                page.text(x, page.y + 74., label, style);
                page.text(x, page.y + 125., "No image", plain(24., GRAY));
                high = high.max(55);
                previous = None;
                continue;
            }
            if !pictures.contains_key(file) {
                let picture = Picture::read(&path)?;
                let raster = Raster::of_picture(&picture, 1.);
                raster.as_seen().save(path.with_extension("png"))?;
                pictures.insert(file, (picture, raster));
            }
            let (picture, raster) = &pictures[file];
            let pixels = region(picture, row.crop)?;
            let mean = pixels.iter().copied().map(luminance).sum::<f64>() / pixels.len() as f64;
            let change = |before: &Vec<[f32; 3]>| {
                before
                    .iter()
                    .flatten()
                    .zip(pixels.iter().flatten())
                    .map(|(a, b)| f64::from((a - b).abs()))
                    .sum::<f64>()
                    / (3 * pixels.len()) as f64
            };
            cells.push(json!({
                "image": file, "mean_luminance": mean,
                "mean_abs_rgb_change_from_previous": previous.as_ref().map(change),
                "mean_abs_rgb_change_from_first": first.as_ref().map(change),
            }));
            if previous
                .as_ref()
                .is_some_and(|old| old.len() != pixels.len())
            {
                return Err("inconsistent picture sizes in the same row".into());
            }
            if i == 0 {
                first = Some(pixels.clone());
            }
            previous = Some(pixels);
            let shown = if let Some([x, y, side]) = row.crop {
                raster.cut([x, y], side, 1).fitted(width).0
            } else {
                raster.fitted(width).0
            }
            .as_seen();
            high = high.max(shown.height());
            let left = x + (width - shown.width()) as f32 / 2.;
            page.text(
                left.min(x + width as f32 - page.width(label, style)),
                page.y + 74.,
                label,
                style,
            );
            page.picture(left, page.y + 90., &shown);
        }
        numbers.push(json!({"row":row.title,"crop":row.crop, "cells":cells}));
        page.y += 116. + high as f32;
    }
    page.rectangle([MARGIN, page.y, WIDTH as f32 - MARGIN, page.y + 2.], WASH);
    page.text(MARGIN, page.y + 36., &layout.credit, plain(23., GRAY));
    page.text_to(
        WIDTH as f32 - MARGIN,
        page.y + 36.,
        "N3    /    USD",
        plain(23., BLUE),
    );
    page.y += 40.;
    page.save(&dir.join("sheet.png"))?;
    fs::write(
        dir.join("measurements.json"),
        serde_json::to_vec_pretty(&numbers)?,
    )?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn comparisons_crop_the_same_original_pixels() {
        let picture = Picture::new([3, 2], (0..6).map(|i| [i as f32; 3]).collect()).unwrap();
        assert_eq!(
            region(&picture, Some([1, 0, 2])).unwrap(),
            [[1.; 3], [2.; 3], [4.; 3], [5.; 3]]
        );
        assert!(region(&picture, Some([0, 1, 2])).is_err());
    }
}
