//! The sheet: one picture that shows a person at a glance how close ours is.
//!
//! The reader is not a programmer. Short sentences, no paths, and every number stands
//! next to its goal and next to what chance alone does.

mod known;
mod live;
mod page;
mod raster;

use std::path::Path;

use image::RgbImage;
pub(crate) use known::write_known;
pub(crate) use live::write_live;
use page::{
    AMBER, BLUE, Color, FAINT, GRAY, GREEN, INK, MARGIN, Page, RED, WASH, WIDTH, bold, plain,
};
use raster::Raster;

use crate::brightness::{Measured, Ratio, Verdict};
use crate::compare::{close_up, close_up_corner};
use crate::noise::NOISIER;
use crate::visible::SPOT;
use crate::{Comparison, Drawing, Error, Kind, Note, Numbers, names};

/// Width of a large picture. Two stand side by side.
const LARGE: u32 = 960;
const GAP: f32 = WIDTH as f32 - 2.0 * MARGIN - 2.0 * LARGE as f32;
/// The visible difference that gets the brightest color. Higher values hardly occur, and
/// a scale up to 1 would leave most differences black.
const FULL_COLOR: f32 = 0.5;
/// Page pixels for a close-up. Three of them side by side are a third of the page.
const CLOSE_UP: u32 = 200;
/// Where the last column starts, which says what a number means.
const RESULT: f32 = 1668.0;
/// Objects that get a line of their own.
const MOST_LINES: usize = 14;
/// Sentences in the box at the top.
const MOST_REASONS: usize = 5;
/// Kinds of things that ours leaves out and that get a line at the end.
const MOST_LEFT_OUT: usize = 10;

const HEADING: page::Style = bold(38.0);
const LABEL: page::Style = bold(27.0);
const TEXT: page::Style = plain(25.0, INK);
const NOTE: page::Style = plain(23.0, GRAY);

/// What a sheet says first.
#[derive(Clone, Debug, PartialEq)]
pub struct Answer {
    /// [`Good`](Verdict::Good) when everything is as it must be and nothing is left open.
    pub verdict: Verdict,
    /// The same in one sentence.
    pub headline: String,
    /// One sentence for each, the most important ones first.
    pub reasons: Vec<String>,
}

pub(crate) fn write(comparison: &Comparison, path: &Path) -> Result<(), Error> {
    let mut page = Page::new();
    let names = Names::new(&comparison.reference);
    head(&mut page, comparison, &names);
    pictures(&mut page, comparison);
    close_ups(&mut page, comparison, &names);
    numbers(&mut page, comparison, &names);
    let words = ["same as Cycles", "Cycles against itself"];
    objects(
        &mut page,
        &comparison.numbers.objects,
        &names,
        &comparison.name,
        words,
    );
    let limits = [
        "The edges of objects count for the visible difference, but not for their brightness.",
        "How long it took, and whether the picture is beautiful.",
    ];
    let numbers = &comparison.numbers;
    let left_out = [&numbers.ours_leaves_out, &numbers.cycles_leaves_out];
    not_compared(&mut page, &comparison.name, left_out, &limits);
    page.save(path)
}

/// What people call the objects of a drawing.
struct Names {
    paths: Vec<String>,
    names: Vec<String>,
}

impl Names {
    fn new(drawing: &Drawing) -> Self {
        let paths: Vec<String> = drawing.objects.iter().map(|o| o.path.clone()).collect();
        let names = names::short(&paths.iter().map(String::as_str).collect::<Vec<_>>());
        Self { paths, names }
    }

    fn of(&self, path: Option<&str>) -> &str {
        let at = self
            .paths
            .iter()
            .position(|known| Some(known.as_str()) == path);
        at.map_or("Background", |i| &self.names[i])
    }

    /// The one or two objects that fill most of a square.
    fn around(&self, drawing: &Drawing, [left, top]: [usize; 2], side: usize) -> Vec<&str> {
        let width = drawing.picture.size()[0] as usize;
        let mut counts = vec![0; self.names.len() + 1];
        for row in top..top + side {
            for &number in &drawing.shown[row * width + left..row * width + left + side] {
                counts[number as usize] += 1;
            }
        }
        let mut order: Vec<usize> = (0..counts.len())
            .filter(|&n| counts[n] * 10 > side * side)
            .collect();
        order.sort_by_key(|&n| std::cmp::Reverse(counts[n]));
        let name = |n: usize| match n {
            0 => "Background",
            n => &self.names[n - 1],
        };
        order.into_iter().take(2).map(name).collect()
    }
}

/// Between the names of two objects, because a name can have commas of its own.
const DOT: &str = "  ·  ";

// ------------------------------------------------------------------- the top

fn head(page: &mut Page, comparison: &Comparison, names: &Names) {
    let numbers = &comparison.numbers;
    let [width, height] = numbers.size;
    let about = format!(
        "Compared with Cycles, the renderer in Blender. {width} × {height} pixels, {} samples for each.",
        grouped(numbers.samples),
    );
    title(page, &numbers.scene, &about);
    verdict_box(page, answer(comparison, names));
}

fn title(page: &mut Page, scene: &str, about: &str) {
    let name = names::short(&[scene]).remove(0);
    page.text(MARGIN, page.y + 44.0, &name, bold(52.0));
    page.text(MARGIN, page.y + 90.0, about, plain(25.0, GRAY));
    page.y += 118.0;
}

impl Comparison {
    /// Whether ours matches Cycles, as the sheet says it.
    pub fn answer(&self) -> Answer {
        answer(self, &Names::new(&self.reference))
    }
}

fn answer(comparison: &Comparison, names: &Names) -> Answer {
    let (verdict, headline) = headline(&comparison.numbers);
    Answer {
        verdict,
        headline,
        reasons: findings(comparison, names, verdict),
    }
}

/// The answer in one sentence.
fn headline(numbers: &Numbers) -> (Verdict, String) {
    let objects = |verdict| {
        numbers
            .objects
            .iter()
            .filter(move |m| m.verdict == verdict)
            .count()
    };
    let spot_off = numbers
        .spots
        .iter()
        .any(|spot| spot.verdict == Verdict::Off);
    let whole_off = [numbers.visible.verdict, numbers.light.verdict].contains(&Verdict::Off);
    if objects(Verdict::Off) > 0 || spot_off || whole_off {
        return (
            Verdict::Off,
            "The picture does not match Cycles yet.".into(),
        );
    }
    if is_too_noisy(numbers) {
        return (Verdict::Unclear, unsure(objects(Verdict::Unclear)));
    }
    if !(numbers.ours_leaves_out.is_empty() && numbers.cycles_leaves_out.is_empty()) {
        return (Verdict::Unclear, NOT_ALL_COMPARED.into());
    }
    let says = match numbers.visible.verdict {
        Verdict::Good => "The picture matches Cycles.",
        _ => "The picture matches Cycles as well as noise lets anyone see.",
    };
    (Verdict::Good, says.into())
}

/// Whether noise hides if something is off.
fn is_too_noisy(numbers: &Numbers) -> bool {
    let mut verdicts = numbers.objects.iter().map(|m| m.verdict);
    numbers.light.verdict == Verdict::Unclear || verdicts.any(|v| v == Verdict::Unclear)
}

/// The answer when every number is good, but the numbers are not about everything.
const NOT_ALL_COMPARED: &str =
    "No mistake was found, but not everything in this scene could be compared.";

/// The answer when nothing is off, but not everything is sure.
fn unsure(objects: usize) -> String {
    let what = match objects {
        0 => "the picture is".to_owned(),
        1 => "one object is".to_owned(),
        n => format!("{n} objects are"),
    };
    format!("No mistake was found, but {what} too noisy to be sure.")
}

/// What helps then.
const MORE_SAMPLES: &str = "More samples for each pixel would tell.";

/// Everything that is off or open, one sentence each.
fn findings(comparison: &Comparison, names: &Names, verdict: Verdict) -> Vec<String> {
    let numbers = &comparison.numbers;
    // First, because it may explain the rest.
    let mut found: Vec<String> = Vec::new();
    found.extend(incomplete(&comparison.name, &numbers.ours_leaves_out));
    if !numbers.cycles_leaves_out.is_empty() {
        found.push(
            "Cycles does not draw everything as the scene has it. The end of this page lists it."
                .into(),
        );
    }
    for object in numbers.objects.iter().filter(|m| m.verdict == Verdict::Off) {
        let side = if object.ours.off() > 0.0 {
            "brighter"
        } else {
            "darker"
        };
        let lamp = match object.kind {
            Kind::Light => "The lamp ",
            _ => "",
        };
        found.push(format!(
            "{lamp}{} is {} {side} than in Cycles. Up to {} would be fine.",
            names.of(object.path.as_deref()),
            percent_near(object.ours.off().abs(), object.goal),
            percent(object.goal),
        ));
    }
    let off = |i: &usize| numbers.spots[*i].verdict == Verdict::Off;
    let spots: Vec<usize> = (0..numbers.spots.len()).filter(off).collect();
    if !spots.is_empty() {
        let mut shown: Vec<&str> = Vec::new();
        for &i in &spots {
            let corner = numbers.spots[i].spot.corner;
            for name in names.around(&comparison.reference, corner, SPOT) {
                if !shown.contains(&name) {
                    shown.push(name);
                }
            }
        }
        let places = match spots[..] {
            [i] => format!("close-up {}", i + 1),
            [i, j] => format!("close-ups {} and {}", i + 1, j + 1),
            _ => "all close-ups".to_owned(),
        };
        found.push(format!(
            "Something looks different in {places}: {}.",
            shown.join(DOT)
        ));
    }
    if numbers.light.verdict == Verdict::Off {
        let off = numbers.light.ours.off();
        let side = if off > 0.0 { "brighter" } else { "darker" };
        found.push(format!(
            "Everything together is {} {side}.",
            percent(off.abs())
        ));
    }
    if numbers.visible.verdict == Verdict::Off {
        found.push("The picture as a whole looks more different than chance explains.".into());
    }
    if verdict == Verdict::Unclear && is_too_noisy(numbers) {
        found.push(MORE_SAMPLES.into());
    }
    if numbers.times_as_noisy > NOISIER && verdict != Verdict::Good {
        found.push(format!(
            "{} has {:.1} times the noise of Cycles with as many samples. That alone can look different.",
            comparison.name, numbers.times_as_noisy
        ));
    }
    found
}

/// A sentence for the top when ours cannot show everything. Then a difference may be no
/// surprise.
fn incomplete(name: &str, left_out: &[Note]) -> Option<String> {
    let says = || {
        format!("{name} cannot show everything in this scene yet. The end of this page lists it.")
    };
    (!left_out.is_empty()).then(says)
}

/// The answer and its reasons, as many as a person reads before the pictures.
fn verdict_box(page: &mut Page, answer: Answer) {
    let Answer {
        verdict,
        headline,
        reasons: mut lines,
    } = answer;
    let more = lines.len().saturating_sub(MOST_REASONS);
    if more > 0 {
        lines.truncate(MOST_REASONS);
        lines.push(format!("And {more} more, listed below."));
    }
    let height = 74.0 + lines.len() as f32 * 36.0 + if lines.is_empty() { 0.0 } else { 10.0 };
    let (top, right) = (page.y, WIDTH as f32 - MARGIN);
    let color = mark_color(verdict);
    page.rounded(
        [MARGIN, top, right, top + height],
        10.0,
        page::PAPER.toward(color, 0.1),
    );
    mark(page, MARGIN + 40.0, top + 37.0, 19.0, verdict);
    page.text(MARGIN + 76.0, top + 48.0, &headline, bold(33.0));
    for (i, line) in lines.iter().enumerate() {
        page.text(MARGIN + 76.0, top + 92.0 + i as f32 * 36.0, line, TEXT);
    }
    page.y = top + height + 34.0;
}

fn mark_color(verdict: Verdict) -> Color {
    match verdict {
        Verdict::Good => GREEN,
        Verdict::Off => RED,
        Verdict::Unclear => AMBER,
        Verdict::Chance | Verdict::NotJudged => GRAY,
    }
}

/// A sign that says the same as its color.
fn mark(page: &mut Page, x: f32, y: f32, radius: f32, verdict: Verdict) {
    let sign = match verdict {
        Verdict::Good => "✓",
        Verdict::Off => "✗",
        Verdict::Unclear => "?",
        Verdict::Chance => "≈",
        Verdict::NotJudged => "–",
    };
    page.badge(x, y, radius, sign, mark_color(verdict));
}

// -------------------------------------------------------------- the pictures

/// Where a large picture is on the page, and how large one of its pixels is there.
#[derive(Clone, Copy)]
struct Panel {
    x: f32,
    y: f32,
    scale: f32,
}

fn pictures(page: &mut Page, comparison: &Comparison) {
    let numbers = &comparison.numbers;
    let seen = |picture| {
        let (raster, scale) = Raster::of_picture(picture, numbers.exposure).fitted(LARGE);
        (raster.as_seen(), scale)
    };
    let samples = |n: u32| format!("{} samples for each pixel", grouped(n));
    let (difference, scale) =
        Raster::of_map(comparison.difference.map.iter().copied(), numbers.size).fitted(LARGE);
    let match_this = samples(numbers.reference_samples);
    let first = row(
        page,
        [
            (
                &comparison.name,
                &samples(numbers.samples),
                seen(&comparison.ours),
            ),
            (
                "Cycles",
                &format!("the picture to match: {match_this}, no shortcuts"),
                seen(&comparison.reference.picture),
            ),
        ],
    );
    let second = row(
        page,
        [
            (
                "Difference",
                "what a person can see",
                (difference.as_scale(difference_color), scale),
            ),
            (
                "Cycles as artists use it",
                "only to look at: noise removed, very bright light cut",
                seen(&comparison.artist.picture),
            ),
        ],
    );
    let color = |share: f32| difference_color(share * FULL_COLOR);
    let shown = match numbers.exposure {
        1.0 => "Every picture is as bright as the scene says.".to_owned(),
        exposure => format!("Every picture is shown {exposure} times as bright as the scene says."),
    };
    page.text(second[1].x, page.y + 16.0, &shown, NOTE);
    scale_bar(
        page,
        second[0].x,
        color,
        &["none", &format!("{FULL_COLOR} or more")],
    );
    page.y += 16.0;
    let side = close_up(numbers.size);
    for (i, spot) in numbers.spots.iter().enumerate() {
        let corner = close_up_corner(spot.spot.corner, side, numbers.size);
        for panel in [first[0], first[1], second[0]] {
            let at = |k: usize, start: f32| start + corner[k] as f32 * panel.scale;
            let (x, y, long) = (at(0, panel.x), at(1, panel.y), side as f32 * panel.scale);
            page.frame([x, y, x + long, y + long], 3.0, Color(255, 255, 255));
            page.frame([x - 3.0, y - 3.0, x + long + 3.0, y + long + 3.0], 2.0, INK);
            page.badge(x + 14.0, y + 14.0, 16.0, &(i + 1).to_string(), INK);
        }
    }
}

/// Two large pictures side by side, each under its name and a few words about it. With
/// each picture comes how many page pixels one of its own takes.
fn row(page: &mut Page, contents: [(&str, &str, (RgbImage, f32)); 2]) -> [Panel; 2] {
    let top = page.y + 40.0;
    let mut bottom = top;
    let mut x = MARGIN;
    let panels = contents.map(|(title, about, (picture, scale))| {
        page.text(x, top - 14.0, title, LABEL);
        page.text(x + page.width(title, LABEL) + 14.0, top - 14.0, about, NOTE);
        page.picture(x, top, &picture);
        bottom = bottom.max(top + picture.height() as f32);
        let panel = Panel { x, y: top, scale };
        x += LARGE as f32 + GAP;
        panel
    });
    page.y = bottom + 22.0;
    panels
}

/// FLIP's own colors: black for none, over purple and orange to light yellow.
fn difference_color(value: f32) -> Color {
    use std::sync::LazyLock;
    static COLORS: LazyLock<Vec<u8>> = LazyLock::new(|| nv_flip::magma_lut().to_vec());
    let at = ((value / FULL_COLOR).clamp(0.0, 1.0) * 255.0).round() as usize * 3;
    Color(COLORS[at], COLORS[at + 1], COLORS[at + 2])
}

/// The colors of a map from left to right, with words below that are spread evenly.
/// `color` gets the share of the way.
fn scale_bar(page: &mut Page, x: f32, color: impl Fn(f32) -> Color, words: &[&str]) {
    let (width, steps) = (460.0, 115);
    let step = width / steps as f32;
    for i in 0..steps {
        let at = x + step * i as f32;
        let area = [at, page.y, at + step, page.y + 18.0];
        page.rectangle(area, color(i as f32 / (steps - 1) as f32));
    }
    for (i, word) in words.iter().enumerate() {
        let share = i as f32 / (words.len() - 1) as f32;
        page.text(
            x + (width - page.width(word, NOTE)) * share,
            page.y + 44.0,
            word,
            NOTE,
        );
    }
    page.y += 78.0;
}

fn close_ups(page: &mut Page, comparison: &Comparison, names: &Names) {
    let numbers = &comparison.numbers;
    if numbers.spots.is_empty() {
        return;
    }
    page.text(MARGIN, page.y + 30.0, "Where they differ most", HEADING);
    let side = close_up(numbers.size) as u32;
    let times = (CLOSE_UP / side).max(1);
    let size = match times {
        1 => "in real size".to_owned(),
        2 => "twice as large".to_owned(),
        n => format!("{n} times as large"),
    };
    let about = format!(
        "The numbered squares from above, {size}: {}, Cycles, difference.",
        comparison.name
    );
    page.text(MARGIN, page.y + 66.0, &about, NOTE);
    let rasters = [
        Raster::of_picture(&comparison.ours, numbers.exposure),
        Raster::of_picture(&comparison.reference.picture, numbers.exposure),
        Raster::of_map(comparison.difference.map.iter().copied(), numbers.size),
    ];
    let top = page.y + 122.0;
    let long = (side * times) as f32;
    for (i, judged) in numbers.spots.iter().enumerate() {
        let left = MARGIN + i as f32 * (WIDTH as f32 - 2.0 * MARGIN + 30.0) / 3.0;
        let spot = judged.spot;
        let corner = close_up_corner(spot.corner, side as usize, numbers.size).map(|v| v as u32);
        page.badge(left + 16.0, top - 23.0, 16.0, &(i + 1).to_string(), INK);
        let shown = names
            .around(&comparison.reference, spot.corner, SPOT)
            .join(DOT);
        let shown = page.fitted(&shown, 3.0 * long - 40.0, LABEL);
        page.text(left + 42.0, top - 14.0, &shown, LABEL);
        for (k, raster) in rasters.iter().enumerate() {
            let cut = raster.cut(corner, side, times);
            let picture = if k < 2 {
                cut.as_seen()
            } else {
                cut.as_scale(difference_color)
            };
            page.picture(left + k as f32 * (long + 6.0), top, &picture);
        }
        let below = top + long + 34.0;
        mark(page, left + 14.0, below - 8.0, 14.0, judged.verdict);
        let says = format!(
            "{:.2} here. Cycles against itself: {:.2}.",
            spot.ours, spot.cycles_again
        );
        page.text(left + 38.0, below, &says, TEXT);
    }
    page.y = top + long + 86.0;
}

// --------------------------------------------------------------- the numbers

fn numbers(page: &mut Page, comparison: &Comparison, names: &Names) {
    let numbers = &comparison.numbers;
    page.text(MARGIN, page.y + 30.0, "The numbers", HEADING);
    page.y += 84.0;
    let ratio = |r: Ratio, goal: f64| {
        let give_or_take = percent(r.give_or_take);
        format!("{} ± {give_or_take}", signed_near(r.off(), goal))
    };
    let visible = |value: f64| {
        let digits = digits(value, numbers.goals.visible, 3);
        format!("{value:.digits$}")
    };
    let worst_spot = numbers.spots.first();
    let worst = |kinds: &[Kind]| {
        let judged = |m: &&Measured| m.verdict != Verdict::NotJudged;
        let mut judged = numbers.objects.iter().filter(judged);
        judged.find(|m| kinds.contains(&m.kind))
    };
    let mut lines: Vec<Line> = vec![(
        "Visible difference, whole picture",
        "0 is none, 1 is total".into(),
        [
            visible(numbers.visible.ours),
            format!("{} or less", numbers.goals.visible),
            visible(numbers.visible.cycles_again),
        ],
        Some(seen(
            numbers.visible.verdict,
            [numbers.visible.ours, numbers.visible.cycles_again],
            numbers.times_as_noisy,
        )),
    )];
    if let Some(judged) = worst_spot {
        lines.push((
            "Visible difference, worst spot",
            "close-up 1".into(),
            [
                visible(judged.spot.ours),
                format!("{} or less", numbers.goals.visible),
                visible(judged.spot.cycles_again),
            ],
            Some(seen(
                judged.verdict,
                [judged.spot.ours, judged.spot.cycles_again],
                numbers.times_as_noisy,
            )),
        ));
    }
    for (label, kinds) in [
        ("Brightness, worst matte object", &[Kind::Matte][..]),
        (
            "Brightness, worst shiny object",
            &[Kind::Shiny, Kind::Glass],
        ),
        ("Brightness, worst lamp", &[Kind::Light]),
    ] {
        if let Some(object) = worst(kinds) {
            lines.push((
                label,
                names.of(object.path.as_deref()).to_owned(),
                [
                    ratio(object.ours, object.goal),
                    format!("within {}", percent(object.goal)),
                    signed(object.cycles_again.off()),
                ],
                Some(in_words(object.verdict, too(object.ours))),
            ));
        }
    }
    lines.push((
        "Brightness of everything together",
        "without the lights themselves".into(),
        [
            ratio(numbers.light.ours, numbers.light.goal),
            format!("within {}", percent(numbers.light.goal)),
            signed(numbers.light.cycles_again.off()),
        ],
        Some(in_words(numbers.light.verdict, too(numbers.light.ours))),
    ));
    lines.push((
        "Noise",
        "how much it changes from one pixel to the next".into(),
        [
            format!("{:.2} times that of Cycles", numbers.times_as_noisy),
            String::new(),
            String::new(),
        ],
        None,
    ));
    table(
        page,
        [&comparison.name, "Goal", "Cycles against itself"],
        &lines,
    );
    let says = "± says how far the number may be off, because every picture is made from random samples. \
        Cycles against itself is what chance alone does: Cycles drawn a second time, with as many samples.";
    let end = page.paragraph(
        MARGIN,
        page.y + 30.0,
        WIDTH as f32 - 2.0 * MARGIN,
        says,
        NOTE,
    );
    page.y = end + 64.0;
}

/// What a number is about, a few words more, the number with its goal and what to compare
/// it with, and what that means.
type Line = (
    &'static str,
    String,
    [String; 3],
    Option<(Verdict, &'static str)>,
);

fn table(page: &mut Page, head: [&str; 3], lines: &[Line]) {
    let columns = [840.0, 1140.0, 1390.0, RESULT];
    for (x, word) in columns.iter().zip(head) {
        page.text(*x, page.y, word, NOTE);
    }
    page.y += 16.0;
    for (label, about, values, verdict) in lines {
        page.rectangle([MARGIN, page.y, WIDTH as f32 - MARGIN, page.y + 1.0], WASH);
        let base = page.y + 40.0;
        page.text(MARGIN, base, label, TEXT);
        let after = MARGIN + page.width(label, TEXT) + 14.0;
        let about = page.fitted(about, columns[0] - after - 20.0, NOTE);
        page.text(after, base, &about, NOTE);
        for (x, value) in columns.iter().zip(values) {
            page.text(*x, base, value, TEXT);
        }
        if let Some((verdict, words)) = *verdict {
            result(page, base, verdict, words);
        }
        page.y += 60.0;
    }
}

/// What a visible difference means next to that of Cycles from itself, which is all noise.
fn seen(verdict: Verdict, [ours, noise]: [f64; 2], times_as_noisy: f64) -> (Verdict, &'static str) {
    let words = match verdict {
        Verdict::Chance if times_as_noisy > NOISIER => "ours is noisier",
        Verdict::Chance if ours > noise => "little more than noise",
        Verdict::Chance => "no more than noise",
        _ => return in_words(verdict, "too much"),
    };
    (verdict, words)
}

/// `off` is what to say when it is wrong.
fn in_words(verdict: Verdict, off: &'static str) -> (Verdict, &'static str) {
    let words = match verdict {
        Verdict::Good => "within the goal",
        Verdict::Off => off,
        Verdict::Chance => "could be chance",
        Verdict::Unclear => "not sure yet",
        Verdict::NotJudged => "not judged",
    };
    (verdict, words)
}

fn too(ours: Ratio) -> &'static str {
    if ours.off() > 0.0 {
        "too bright"
    } else {
        "too dark"
    }
}

/// What a number means, as a sign and a few words in the last column.
fn result(page: &mut Page, base: f32, verdict: Verdict, words: &str) {
    mark(page, RESULT + 14.0, base - 8.0, 14.0, verdict);
    page.text(RESULT + 40.0, base, words, TEXT);
}

/// One line for each object: how much brighter or darker it is, and how sure that is.
/// `same` is what the middle means, `gray` what the gray signs are.
fn objects(
    page: &mut Page,
    objects: &[Measured],
    names: &Names,
    name: &str,
    [same, gray]: [&str; 2],
) {
    let judged: Vec<&Measured> = objects
        .iter()
        .filter(|m| m.verdict != Verdict::NotJudged)
        .collect();
    page.text(MARGIN, page.y + 30.0, "Brightness of each object", HEADING);
    let (left, right) = (620.0, 1500.0);
    let middle = (left + right) / 2.0;
    let shown = &judged[..judged.len().min(MOST_LINES)];
    let goal = shown.iter().map(|m| m.goal).fold(0.0, f64::max);
    let farthest = shown
        .iter()
        .map(|m| m.ours.off().abs() + m.ours.give_or_take)
        .fold(0.0, f64::max);
    // Wide enough for the worst, but never so wide that the goal becomes a line.
    let range = (farthest * 1.05).clamp(goal * 1.6, goal * 6.0);
    let x_of = |off: f64| middle + (off / range).clamp(-1.0, 1.0) as f32 * (right - middle);

    // What the signs mean.
    let y = page.y + 70.0;
    let mut x = MARGIN;
    page.dot(x + 9.0, y - 8.0, 9.0, BLUE);
    x += 28.0;
    let says = format!("{name}, with a line as far as chance may reach");
    page.text(x, y, &says, NOTE);
    x += page.width(&says, NOTE) + 40.0;
    page.rectangle([x, y - 20.0, x + 4.0, y + 4.0], GRAY);
    page.text(x + 16.0, y, gray, NOTE);
    x += 16.0 + page.width(gray, NOTE) + 40.0;
    page.rectangle([x, y - 20.0, x + 34.0, y + 4.0], WASH);
    page.text(x + 46.0, y, "the goal", NOTE);
    page.y = y + 44.0;

    let words = [(-1.0, "darker"), (0.0, same), (1.0, "brighter")];
    for (side, word) in words {
        let at = x_of(side * range) - page.width(word, NOTE) * (side as f32 + 1.0) / 2.0;
        page.text(at, page.y, word, NOTE);
    }
    page.y += 32.0;
    let mut goals: Vec<f64> = shown.iter().map(|m| m.goal).collect();
    goals.sort_by(|a, b| b.total_cmp(a));
    goals.dedup();
    let mut free = f32::INFINITY;
    for goal in goals {
        // A smaller goal gets no label where it would touch that of a larger one.
        let words = [-goal, goal].map(signed);
        let wide = page.width(&words[1], NOTE);
        if x_of(goal) + wide < free {
            for (side, word) in [-goal, goal].into_iter().zip(&words) {
                page.text(x_of(side) - wide / 2.0, page.y, word, NOTE);
            }
            free = x_of(goal) - wide / 2.0;
        }
    }
    page.y += 12.0;
    for object in shown {
        let base = page.y + 31.0;
        let y = page.y + 22.0;
        let label = page.fitted(names.of(object.path.as_deref()), left - MARGIN - 30.0, TEXT);
        page.text(MARGIN, base, &label, TEXT);
        page.rectangle(
            [
                x_of(-object.goal),
                page.y + 3.0,
                x_of(object.goal),
                page.y + 41.0,
            ],
            WASH,
        );
        page.rectangle([middle - 0.5, page.y, middle + 0.5, page.y + 44.0], FAINT);
        let again = x_of(object.cycles_again.off());
        page.rectangle([again - 2.0, y - 13.0, again + 2.0, y + 13.0], GRAY);
        let color = if object.verdict == Verdict::Off {
            RED
        } else {
            BLUE
        };
        let ours = object.ours;
        let reach = [
            ours.off() - ours.give_or_take,
            ours.off() + ours.give_or_take,
        ]
        .map(x_of);
        page.rectangle([reach[0], y - 1.5, reach[1], y + 1.5], color);
        page.dot(x_of(ours.off()), y, 9.0, color);
        let off = signed_near(ours.off(), object.goal);
        page.text_to(right + 150.0, base, &off, TEXT);
        let (verdict, words) = in_words(object.verdict, too(object.ours));
        result(page, base, verdict, words);
        page.y += 44.0;
    }
    let mut rest = Vec::new();
    match judged.len() - shown.len() {
        0 => {}
        1 => rest.push("One more object is closer than these.".to_owned()),
        n => rest.push(format!(
            "{} more objects are closer than these.",
            grouped(n as u32)
        )),
    }
    match objects.len() - judged.len() {
        0 => {}
        1 => rest.push("One object is too small or too dark to judge.".to_owned()),
        n => rest.push(format!(
            "{} objects are too small or too dark to judge.",
            grouped(n as u32)
        )),
    }
    if !rest.is_empty() {
        page.text(MARGIN, page.y + 34.0, &rest.join(" "), NOTE);
        page.y += 34.0;
    }
    page.y += 48.0;
}

// ------------------------------------------------------------------- the end

/// What the numbers leave out: what ours does not show yet, where Cycles itself is not
/// right, and then `limits`.
fn not_compared(page: &mut Page, name: &str, [ours, cycles]: [&Vec<Note>; 2], limits: &[&str]) {
    page.text(MARGIN, page.y + 30.0, "What is not compared", HEADING);
    page.y += 66.0;
    cannot_show(page, name, ours);
    let about = match cycles.is_empty() {
        true => "Cycles draws everything that is in this scene.",
        false => {
            "Here the Cycles picture itself does not follow the scene, so a difference may be no mistake."
        }
    };
    page.text(MARGIN, page.y, about, NOTE);
    page.y += 44.0;
    let notes = cycles.iter().map(|note| {
        let text = note.text.trim_end_matches('.');
        match note.paths.len() {
            1 => format!("{text} (one place)."),
            n => format!("{text} ({} places).", grouped(n as u32)),
        }
    });
    bullets(page, notes);
    page.text(MARGIN, page.y + 14.0, "And in every scene:", NOTE);
    page.y += 56.0;
    bullets(page, limits.iter().map(|limit| (*limit).to_owned()));
    page.y -= 30.0;
}

fn cannot_show(page: &mut Page, name: &str, notes: &[Note]) {
    if notes.is_empty() {
        return;
    }
    let about = format!("{name} cannot show these things yet, so they may look different:");
    page.text(MARGIN, page.y, &about, NOTE);
    page.y += 44.0;
    bullets(page, left_out(notes).into_iter());
    page.y += 14.0;
}

/// One line for each kind of thing that ours leaves out, the most frequent first.
fn left_out(notes: &[Note]) -> Vec<String> {
    let mut kinds: Vec<(&str, Vec<&str>)> = Vec::new();
    for note in notes {
        let paths = note.paths.iter().map(String::as_str);
        match kinds.iter_mut().find(|(text, _)| *text == note.text) {
            Some((_, known)) => known.extend(paths),
            None => kinds.push((&note.text, paths.collect())),
        }
    }
    kinds.sort_by_key(|(_, paths)| std::cmp::Reverse(paths.len()));
    let line = |(text, paths): &(&str, Vec<&str>)| {
        let names = names::short(paths);
        match names.as_slice() {
            [] => (*text).to_owned(),
            [name] => format!("{name}: {text}"),
            [name, _] => format!("{name} and one more: {text}"),
            [name, others @ ..] => {
                format!("{name} and {} more: {text}", grouped(others.len() as u32))
            }
        }
    };
    let mut lines: Vec<String> = kinds.iter().take(MOST_LEFT_OUT).map(line).collect();
    let more = kinds.len() - lines.len();
    if more > 0 {
        lines.push(format!(
            "And {more} more kinds. The file with the numbers lists them all."
        ));
    }
    lines
}

fn bullets(page: &mut Page, lines: impl Iterator<Item = String>) {
    for line in lines {
        page.dot(MARGIN + 8.0, page.y - 8.0, 4.0, GRAY);
        let width = WIDTH as f32 - 2.0 * MARGIN - 28.0;
        page.y = page.paragraph(MARGIN + 28.0, page.y, width, &line, TEXT) + 42.0;
    }
}

// -------------------------------------------------------------------- words

/// 0.0123 as "1.2%". Small numbers keep a second digit.
fn percent(share: f64) -> String {
    let value = share * 100.0;
    match value.abs() {
        0.0 => "0%".to_owned(),
        ..0.005 => "under 0.01%".to_owned(),
        ..0.095 => format!("{value:.2}%"),
        ..9.95 => {
            let text = format!("{value:.1}");
            format!("{}%", text.strip_suffix(".0").unwrap_or(&text))
        }
        _ => format!("{value:.0}%"),
    }
}

/// `percent` for a number that stands next to its goal: nobody should read that something is
/// 1% off, may be 1% off, and is wrong.
fn percent_near(share: f64, goal: f64) -> String {
    let text = percent(share);
    if text != percent(goal) {
        return text;
    }
    let (share, goal) = (share * 100.0, goal * 100.0);
    format!("{share:.*}%", digits(share, goal, 2))
}

/// How many digits after the point a number needs so that it does not read like its goal.
fn digits(value: f64, goal: f64, fewest: usize) -> usize {
    let differ = |digits: &usize| {
        let digits = *digits;
        format!("{value:.digits$}") != format!("{goal:.digits$}")
    };
    (fewest..fewest + 4).find(differ).unwrap_or(fewest)
}

fn signed(share: f64) -> String {
    with_sign(share, percent(share.abs()))
}

fn signed_near(share: f64, goal: f64) -> String {
    with_sign(share, percent_near(share.abs(), goal))
}

fn with_sign(share: f64, size: String) -> String {
    match share {
        _ if share.abs() < 0.000_05 => "0%".to_owned(),
        s if s > 0.0 => format!("+{size}"),
        _ => format!("−{size}"),
    }
}

/// 2048 as "2,048".
fn grouped(number: u32) -> String {
    match number {
        0..1000 => number.to_string(),
        _ => format!("{},{:03}", grouped(number / 1000), number % 1000),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::compared;

    fn note(text: &str, path: &str) -> Note {
        Note {
            text: text.to_owned(),
            paths: vec![path.to_owned()],
        }
    }

    #[test]
    fn a_sheet_is_content_only_when_nothing_is_wrong_or_left_open() {
        use Verdict::{Good, Off, Unclear};
        /// One thing that is wrong while everything else is good.
        type Flaw = fn(&mut Numbers);
        fn the_box(numbers: &mut Numbers) -> &mut Measured {
            let mut objects = numbers.objects.iter_mut();
            objects.find(|o| o.path.as_deref() == Some("/Box")).unwrap()
        }
        fn curves() -> Vec<Note> {
            vec![note("Curves are not drawn.", "/Hair")]
        }
        let flaws: [(Flaw, Verdict, &str); 9] = [
            (|n| the_box(n).verdict = Off, Off, "Box is"),
            (|n| n.spots[2].verdict = Off, Off, "Something looks"),
            (|n| n.light.verdict = Off, Off, "Everything together is"),
            (|n| n.visible.verdict = Off, Off, "The picture as a whole"),
            (|n| the_box(n).verdict = Unclear, Unclear, "More samples"),
            (|n| n.light.verdict = Unclear, Unclear, "More samples"),
            (|n| n.ours_leaves_out = curves(), Unclear, "Ours cannot"),
            (|n| n.cycles_leaves_out = curves(), Unclear, "Cycles does"),
            (|n| n.times_as_noisy = 2.0, Good, ""),
        ];
        for (i, (make, verdict, reason)) in flaws.into_iter().enumerate() {
            let mut comparison = compared(0.1, 220.0);
            assert_eq!(comparison.answer().verdict, Good);
            assert_eq!(comparison.answer().reasons, [""; 0]);
            make(&mut comparison.numbers);
            let answer = comparison.answer();
            assert_eq!(answer.verdict, verdict, "flaw {i}: {answer:?}");
            let first = answer.reasons.first().map_or("", String::as_str);
            assert!(first.starts_with(reason), "flaw {i}: {answer:?}");
        }
    }

    #[test]
    fn numbers_read_well() {
        assert_eq!(
            [0.0304, 0.01, 0.0004, 0.254].map(percent),
            ["3%", "1%", "0.04%", "25%"]
        );
        assert_eq!([0.0, 0.000_01].map(percent), ["0%", "under 0.01%"]);
        assert_eq!(
            [0.0304, -0.0123, 0.000_01].map(signed),
            ["+3%", "−1.2%", "0%"]
        );
        assert_eq!(
            [256, 2048, 1_000_005].map(grouped),
            ["256", "2,048", "1,000,005"]
        );
    }

    #[test]
    fn what_ours_leaves_out_gets_one_line_for_each_kind() {
        let color = "It is a material. Shapes have their own color instead.";
        let mut notes = vec![
            note("It is a `points`.", "/Room/Dust"),
            note(color, "/Room/Paints/DeepBlue"),
            note(color, "/Room/Paints/Red"),
        ];
        let blue = format!("Deep blue and one more: {color}");
        assert_eq!(left_out(&notes), [&blue, "Dust: It is a `points`."]);
        notes.extend((0..20).map(|i| note(&format!("Reason {i}."), "/Room/Lamp")));
        let lines = left_out(&notes);
        assert_eq!(lines.len(), MOST_LEFT_OUT + 1);
        assert!(lines[MOST_LEFT_OUT].starts_with("And 12 more kinds."));
    }

    #[test]
    fn a_number_that_is_beyond_its_goal_never_reads_like_it() {
        assert_eq!(
            [0.0104, 0.010_04, 0.03].map(|v| percent_near(v, 0.01)),
            ["1.04%", "1.004%", "3%"]
        );
        assert_eq!(signed_near(-0.0304, 0.03), "−3.04%");
        assert_eq!(signed_near(0.000_01, 0.03), "0%");
        assert_eq!(digits(0.0204, 0.02, 3), 4);
        assert_eq!(digits(0.0299, 0.02, 3), 3);
    }
}
