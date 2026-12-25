//! The sheet for a scene whose right picture is known.

use std::path::Path;

use super::page::{BLUE, Color, MARGIN, Page, RED, WASH};
use super::raster::Raster;
use super::{
    Answer, DOT, LARGE, MORE_SAMPLES, NOT_ALL_COMPARED, Names, grouped, in_words, incomplete,
    not_compared, objects, percent, percent_near, row, scale_bar, signed, signed_near, table,
    title, unsure, verdict_box,
};
use crate::brightness::Verdict;
use crate::known::{Deviation, deviations};
use crate::visible::SPOT;
use crate::{Error, Known, Picture};

pub(crate) fn write_known(known: &Known, path: &Path) -> Result<(), Error> {
    let numbers = &known.numbers;
    let mut page = Page::new();
    let names = Names::new(&known.cycles);
    let [width, height] = numbers.size;
    let about = format!(
        "The right picture is known: every pixel is {}. {width} × {height} pixels, {} samples for each.",
        numbers.value, numbers.samples,
    );
    title(&mut page, &numbers.scene, &about);
    verdict_box(&mut page, answer(known, &names));
    pictures(&mut page, known);

    page.y += 24.0;
    page.text(MARGIN, page.y + 30.0, "The numbers", super::HEADING);
    page.y += 84.0;
    let goal = numbers.spot_goal();
    let both = |f: fn(&Deviation) -> f64, goal: String| {
        [signed(f(&numbers.ours)), goal, signed(f(&numbers.cycles))]
    };
    let lines = [
        (
            "The whole picture",
            "below zero, light got lost".to_owned(),
            both(|d| d.mean, "–".into()),
            None,
        ),
        (
            "The worst spot",
            "24 by 24 pixels, where noise evens out".to_owned(),
            [
                signed_near(numbers.ours.largest_spot, goal),
                format!("within {}", percent(goal)),
                signed_near(numbers.cycles.largest_spot, goal),
            ],
            Some(in_words(numbers.spot_verdict(), "too much")),
        ),
        (
            "The worst single pixel",
            "mostly noise".to_owned(),
            both(|d| d.largest, "–".into()),
            None,
        ),
        (
            "A usual pixel",
            "how far it is off, to either side".to_owned(),
            [
                percent(numbers.ours.mean_of_pixels),
                "–".into(),
                percent(numbers.cycles.mean_of_pixels),
            ],
            None,
        ),
    ];
    table(&mut page, [&known.name, "Goal", "Cycles"], &lines);
    page.y += 44.0;
    let words = ["as it must be", "Cycles"];
    objects(&mut page, &numbers.objects, &names, &known.name, words);
    let limits = [
        "The edges of objects do not count for their brightness. The pictures show them.",
        "How long it took.",
    ];
    let left_out = [&numbers.ours_leaves_out, &numbers.cycles_leaves_out];
    not_compared(&mut page, &known.name, left_out, &limits);
    page.save(path)
}

impl Known {
    /// Whether ours is right, as the sheet says it.
    pub fn answer(&self) -> Answer {
        answer(self, &Names::new(&self.cycles))
    }
}

fn answer(known: &Known, names: &Names) -> Answer {
    let numbers = &known.numbers;
    let with = |verdict| numbers.objects.iter().filter(move |m| m.verdict == verdict);
    let mut reasons: Vec<String> = Vec::new();
    for object in with(Verdict::Off) {
        let side = if object.ours.off() > 0.0 {
            "bright"
        } else {
            "dark"
        };
        let name = names.of(object.path.as_deref());
        reasons.push(format!(
            "{name} is {} too {side}.",
            percent_near(object.ours.off().abs(), object.goal)
        ));
    }
    if numbers.spot_verdict() == Verdict::Off {
        let off = numbers.ours.largest_spot;
        let side = if off > 0.0 { "bright" } else { "dark" };
        let shows = names
            .around(&known.cycles, numbers.ours.largest_spot_at, SPOT)
            .join(DOT);
        reasons.push(format!(
            "One spot is {} too {side}: {shows}.",
            percent_near(off.abs(), numbers.spot_goal())
        ));
    }
    let unclear = with(Verdict::Unclear).count();
    let (verdict, headline) = if !reasons.is_empty() {
        (Verdict::Off, "The picture is not right yet.".into())
    } else if unclear > 0 || numbers.spot_verdict() == Verdict::Unclear {
        reasons.push(MORE_SAMPLES.into());
        (Verdict::Unclear, unsure(unclear))
    } else if !numbers.ours_leaves_out.is_empty() {
        // Something that must vanish is also not to be seen when nobody draws it.
        (Verdict::Unclear, NOT_ALL_COMPARED.into())
    } else {
        (Verdict::Good, "The picture is right.".into())
    };
    // First, because it may explain the rest.
    reasons.splice(0..0, incomplete(&known.name, &numbers.ours_leaves_out));
    Answer {
        verdict,
        headline,
        reasons,
    }
}

fn pictures(page: &mut Page, known: &Known) {
    let numbers = &known.numbers;
    let samples = format!("{} samples for each pixel", grouped(numbers.samples));
    let seen = |picture: &Picture| {
        let (raster, scale) = Raster::of_picture(picture, 1.0).fitted(LARGE);
        (raster.as_seen(), scale)
    };
    row(
        page,
        [
            (&known.name, &samples, seen(&known.ours)),
            ("Cycles", &samples, seen(&known.cycles.picture)),
        ],
    );
    let off = [&known.ours, &known.cycles.picture].map(|p| deviations(p, numbers.value));
    let full = full_color(&off);
    let strong = |map: &Vec<f32>| {
        let (raster, scale) = strong_map(map, full, numbers.size).fitted(LARGE);
        (raster.as_scale(deviation_color), scale)
    };
    let names = [&known.name, "Cycles"].map(|name| format!("{name}, mistakes made strong"));
    row(
        page,
        [
            (&names[0], "gray is right", strong(&off[0])),
            (&names[1], "gray is right", strong(&off[1])),
        ],
    );
    let far = percent(full.into());
    let words = [
        format!("{far} too dark"),
        "right".to_owned(),
        format!("{far} too bright"),
    ];
    scale_bar(
        page,
        MARGIN,
        deviation_color,
        &words.each_ref().map(String::as_str),
    );
}

/// The deviation that gets the full color: the next tidy step above what all but the
/// farthest hundredth of the pixels have.
fn full_color(maps: &[Vec<f32>; 2]) -> f32 {
    let mut sizes: Vec<f32> = maps.iter().flatten().map(|v| v.abs()).collect();
    sizes.sort_by(f32::total_cmp);
    let usual = sizes[(sizes.len() - 1) * 99 / 100];
    let steps = [0.001, 0.002, 0.005, 0.01, 0.02, 0.05, 0.1, 0.2, 0.5];
    steps.into_iter().find(|&step| usual <= step).unwrap_or(1.0)
}

/// Deviations up to `full` as a share of the way from too dark over right to too bright.
fn strong_map(deviations: &[f32], full: f32, size: [u32; 2]) -> Raster {
    Raster::of_map(deviations.iter().map(|v| (v / full + 1.0) / 2.0), size)
}

/// Blue for too dark at 0, gray for right in the middle, red for too bright at 1.
fn deviation_color(share: f32) -> Color {
    let off = share * 2.0 - 1.0;
    WASH.toward(if off < 0.0 { BLUE } else { RED }, off.abs())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Something that must vanish is also not to be seen when nobody draws it.
    #[test]
    fn a_picture_is_right_only_when_everything_is_in_it() {
        let mut known = crate::known::tests::measured(0.02, [1.0, 1.0], [1.0, 1.0]);
        assert_eq!(known.answer().verdict, Verdict::Good);
        // Cycles is measured as well here, and not believed.
        known.numbers.cycles_leaves_out = vec![crate::Note {
            text: "Curves are not drawn.".into(),
            paths: vec!["/Hair".into()],
        }];
        assert_eq!(known.answer().verdict, Verdict::Good);
        known.numbers.ours_leaves_out = known.numbers.cycles_leaves_out.clone();
        let answer = known.answer();
        assert_eq!(answer.verdict, Verdict::Unclear);
        assert!(answer.reasons[0].starts_with("Ours cannot"), "{answer:?}");

        let known = crate::known::tests::measured(0.02, [1.0, 0.95], [1.0, 0.94]);
        let answer = known.answer();
        assert_eq!(answer.verdict, Verdict::Off);
        assert!(answer.reasons[0].starts_with("Coated is"), "{answer:?}");
    }

    #[test]
    fn too_dark_stays_blue_at_every_size() {
        // The left half lost light, the right half has too much.
        for width in [480, 960, 1440] {
            let size = [width, 4];
            let map: Vec<f32> = (0..width * 4)
                .map(|i| if i % width < width / 2 { -0.03 } else { 0.03 })
                .collect();
            let (raster, _) = strong_map(&map, 0.05, size).fitted(LARGE);
            let shown = raster.as_scale(deviation_color);
            let [left, right] = [100, 860].map(|x| shown.get_pixel(x, 1).0);
            assert!(left[2] > left[0] + 50, "{width}: {left:?} is not blue");
            assert!(right[0] > right[2] + 50, "{width}: {right:?} is not red");
        }
    }
}
