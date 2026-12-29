//! The sheet for a window that somebody works in: what it shows, and how soon.

use std::path::Path;

use super::page::{Color, INK, MARGIN, Page, WIDTH};
use super::raster::Raster;
use super::{
    Answer, HEADING, LABEL, Line, NOTE, Names, bullets, cannot_show, grouped, in_words, incomplete,
    percent, percent_near, signed_near, table, title, too, verdict_box,
};
use crate::brightness::{Measured, Ratio, Verdict};
use crate::compare::{Goals, close_up_corner};
use crate::live::{Closeness, FirstSeconds, Glance, Live, PICTURES_A_SECOND, closeness, objects};
use crate::{Drawing, Error, Picture};

/// Between two pictures that stand side by side.
const GAP: f32 = 12.0;

pub(crate) fn write_live(live: &Live, draft: &Drawing, path: &Path) -> Result<(), Error> {
    let mut page = Page::new();
    let names = Names::new(&live.finished);
    let [width, height] = live.size;
    let about = format!(
        "What a window of {width} × {height} pixels shows while somebody works in it. The finished pictures have {} samples for each pixel.",
        grouped(live.samples),
    );
    title(&mut page, &live.scene, &about);
    verdict_box(&mut page, answer(live, &names));

    let goals = Goals::AFTER_A_SECOND;
    let draft_is = closeness(&draft.picture, &live.finished, live.exposure, goals);
    let after = live.after_a_second();
    let look = Look {
        exposure: live.exposure,
        spot: after.closeness.worst_spot,
    };
    look.row(
        &mut page,
        "One second after everything jumped to another place",
        3,
        &[
            column("Ours".into(), about_glance(after), &after.picture),
            column(
                "EEVEE, Blender's fast renderer".into(),
                format!("its finished picture, difference {}", short(&draft_is)),
                &draft.picture,
            ),
            column(
                "What it must become".into(),
                "ours, finished".into(),
                &live.finished.picture,
            ),
        ],
    );
    look.first_seconds(&mut page, "The first seconds after that jump", &live.moved);
    look.row(
        &mut page,
        "While things move",
        3,
        &[
            column(
                "Ours, on the way".into(),
                about_glance(&live.on_the_way),
                &live.on_the_way.picture,
            ),
            column(
                "What it must become".into(),
                "ours, finished".into(),
                &live.finished_on_the_way,
            ),
        ],
    );
    look.first_seconds(
        &mut page,
        "The first seconds after opening the scene",
        &live.opened,
    );

    page.text(MARGIN, page.y + 30.0, "The numbers", HEADING);
    page.y += 84.0;
    let head = ["Ours", "Goal", "EEVEE, finished"];
    let draft_objects = objects(&draft.picture, &live.finished, live.exposure, goals);
    let draft_is = (&draft_is, &draft_objects[..]);
    table(&mut page, head, &numbers(live, draft_is, &names));
    page.y += 44.0;
    page.text(MARGIN, page.y + 30.0, "What this page leaves out", HEADING);
    page.y += 66.0;
    cannot_show(&mut page, "Ours", &live.leaves_out);
    let limits = [
        "How close the finished pictures are to Cycles. The sheet that compares the scene with Cycles shows that.",
        "What else the computer had to do. When other programs are busy, everything here takes longer.",
    ];
    let limits = limits.map(str::to_owned).into_iter();
    bullets(&mut page, live.problems.iter().cloned().chain(limits));
    page.save(path)
}

impl Live {
    /// Whether the window keeps up, as the sheet says it.
    pub fn answer(&self) -> Answer {
        answer(self, &Names::new(&self.finished))
    }
}

fn answer(live: &Live, names: &Names) -> Answer {
    let missed = missed(live, names);
    let (verdict, headline) = match missed.is_empty() {
        true => (Verdict::Good, "It keeps up with somebody who works in it."),
        false => (Verdict::Off, "It does not keep up yet."),
    };
    let mut reasons = Vec::from_iter(incomplete("Ours", &live.leaves_out));
    if !live.problems.is_empty() {
        reasons.push(
            "Something is wrong with the pictures. The end of this page says what.".to_owned(),
        );
    }
    reasons.extend(missed);
    Answer {
        verdict,
        headline: headline.to_owned(),
        reasons,
    }
}

/// One of several pictures side by side.
struct Column<'a> {
    title: String,
    about: String,
    picture: &'a Picture,
}

fn column(title: String, about: String, picture: &Picture) -> Column<'_> {
    Column {
        title,
        about,
        picture,
    }
}

/// How all pictures are shown.
struct Look {
    exposure: f64,
    /// The place that is shown larger, where a spot begins.
    spot: [usize; 2],
}

impl Look {
    fn first_seconds(&self, page: &mut Page, heading: &str, seconds: &FirstSeconds) {
        let glances = seconds.glances.iter();
        let columns: Vec<Column> = glances
            .map(|glance| {
                let after = format!("After {:.1} s", glance.seconds);
                column(after, about_glance(glance), &glance.picture)
            })
            .collect();
        self.row(page, heading, columns.len(), &columns);
    }

    /// Pictures side by side, and below each a piece of it, twice as large as on a screen.
    /// There is room for `most` of them.
    fn row(&self, page: &mut Page, heading: &str, most: usize, columns: &[Column]) {
        page.text(MARGIN, page.y + 30.0, heading, HEADING);
        let all = WIDTH as f32 - 2.0 * MARGIN + GAP;
        let width = (all / most as f32 - GAP).floor();
        let top = page.y + 118.0;
        let mut bottom = top;
        for (i, column) in columns.iter().enumerate() {
            let x = MARGIN + i as f32 * (width + GAP);
            page.text(x, top - 44.0, &column.title, LABEL);
            let about = page.fitted(&column.about, width, NOTE);
            page.text(x, top - 14.0, &about, NOTE);
            let raster = Raster::of_picture(column.picture, self.exposure);
            let (small, scale) = raster.fitted(width as u32);
            let small = small.as_seen();
            page.picture(x, top, &small);

            let size = column.picture.size();
            let side = (width as u32 / 2).min(size[0]).min(size[1]);
            let corner = close_up_corner(self.spot, side as usize, size);
            let [left, above] = corner.map(|v| v as f32 * scale);
            let long = side as f32 * scale;
            let place = [x + left, top + above, x + left + long, top + above + long];
            page.frame(place, 2.0, Color(255, 255, 255));
            page.frame(place, 1.0, INK);
            let below = top + small.height() as f32 + GAP;
            let piece = raster.cut(corner.map(|v| v as u32), side, width as u32 / side);
            page.picture(x, below, &piece.as_seen());
            bottom = below + (side * (width as u32 / side)) as f32;
        }
        page.y = bottom + 44.0;
    }
}

fn about_glance(glance: &Glance) -> String {
    match glance.samples {
        0 => "nothing new yet".to_owned(),
        1 => format!("1 sample, difference {}", short(&glance.closeness)),
        n => format!(
            "{} samples, difference {}",
            grouped(n),
            short(&glance.closeness)
        ),
    }
}

fn short(closeness: &Closeness) -> String {
    format!("{:.2}", closeness.visible)
}

/// What a closeness must be, and when.
const STATES: [(&str, Goals); 2] = [
    ("One second after a change", Goals::AFTER_A_SECOND),
    ("While things move", Goals::ON_THE_MOVE),
];

fn states(live: &Live) -> [&Closeness; 2] {
    [&live.after_a_second().closeness, &live.on_the_way.closeness]
}

/// Every goal that is missed, one sentence each.
fn missed(live: &Live, names: &Names) -> Vec<String> {
    let mut missed = Vec::new();
    let many = live.pictures_a_second;
    if many < PICTURES_A_SECOND {
        missed.push(format!(
            "While things move, only {many:.0} new pictures appear in a second. It should be {PICTURES_A_SECOND}."
        ));
    }
    for ((when, goals), closeness) in STATES.iter().zip(states(live)) {
        if closeness.visible > goals.visible {
            missed.push(format!(
                "{when}, the visible difference is {:.3}. It should be {} at most.",
                closeness.visible, goals.visible
            ));
        }
        let goal = goals.brightness.matte;
        let worst = closeness.worst_object.as_ref();
        if let Some(object) = worst.filter(|object| object.verdict == Verdict::Off) {
            missed.push(format!(
                "{when}, {} is {} {}. Up to {} would be fine.",
                names.of(object.path.as_deref()),
                percent_near(object.brightness.off().abs(), goal),
                too(object.brightness),
                percent(goal),
            ));
        }
    }
    missed
}

/// `draft` is what a faster renderer reaches one second after a change: how close it is, and
/// how bright its objects are.
fn numbers(live: &Live, draft: (&Closeness, &[Measured]), names: &Names) -> Vec<Line> {
    let judged = |is_good: bool, off: &'static str| {
        let verdict = if is_good { Verdict::Good } else { Verdict::Off };
        Some(in_words(verdict, off))
    };
    let none = String::new;
    let mut lines: Vec<Line> = vec![
        (
            "Until the first new picture",
            "after everything jumped to another place".into(),
            [milliseconds(live.moved.until_first_picture), none(), none()],
            None,
        ),
        (
            "New pictures in a second",
            "while things move".into(),
            [
                format!("{:.0}", live.pictures_a_second),
                format!("{PICTURES_A_SECOND} or more"),
                none(),
            ],
            judged(live.pictures_a_second >= PICTURES_A_SECOND, "too few"),
        ),
    ];
    let drafts = [Some(draft), None];
    for (((when, goals), ours), draft) in STATES.into_iter().zip(states(live)).zip(drafts) {
        lines.push((
            when,
            "visible difference, 0 is none, 1 is total".into(),
            [
                format!("{:.3}", ours.visible),
                format!("{} or less", goals.visible),
                draft.map_or_else(none, |(is, _)| format!("{:.3}", is.visible)),
            ],
            judged(ours.visible <= goals.visible, "too much"),
        ));
        let Some(object) = &ours.worst_object else {
            continue;
        };
        let goal = goals.brightness.matte;
        let off = |brightness: Ratio| signed_near(brightness.off(), goal);
        // The line names one object, so this is not the worst one of the other renderer.
        let same = |(_, objects): (_, &[Measured])| {
            let same = objects.iter().find(|other| other.path == object.path);
            same.map(|same| off(same.ours))
        };
        lines.push((
            when,
            format!("worst object: {}", names.of(object.path.as_deref())),
            [
                off(object.brightness),
                format!("within {}", percent(goal)),
                draft.and_then(same).unwrap_or_default(),
            ],
            Some(in_words(object.verdict, too(object.brightness))),
        ));
    }
    lines.push((
        "Opening the scene",
        "reading the file and handing it to the renderer".into(),
        [milliseconds(live.seconds_to_open), none(), none()],
        None,
    ));
    lines
}

fn milliseconds(seconds: f64) -> String {
    format!("{} ms", grouped((seconds * 1000.0).round() as u32))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Kind;
    use crate::testing::drawing;

    const SIZE: [u32; 2] = [64, 48];

    /// A ball on the left and a wall on the right, as bright as this.
    fn picture(ball: f32, wall: f32) -> Picture {
        let pixels = (0..64 * 48).map(|i| [if i % 64 < 32 { ball } else { wall }; 3]);
        Picture::new(SIZE, pixels.collect()).unwrap()
    }

    fn finished() -> Drawing {
        let shown = (0..64 * 48).map(|i| if i % 64 < 32 { 1 } else { 2 });
        let kinds = [("/Ball", Kind::Matte), ("/Wall", Kind::Matte)];
        drawing(picture(0.5, 0.3), shown.collect(), &kinds)
    }

    /// `pictures` are what the window shows after a second and on the way.
    fn live(pictures_a_second: f64, pictures: [Picture; 2]) -> Live {
        let states = [Goals::AFTER_A_SECOND, Goals::ON_THE_MOVE].into_iter();
        let glance = |(goals, picture): (Goals, Picture)| Glance {
            seconds: 1.0,
            samples: 4,
            drawn: SIZE,
            closeness: closeness(&picture, &finished(), 1.0, goals),
            picture,
        };
        let mut glances = states.zip(pictures).map(glance);
        let seconds = |glances| FirstSeconds {
            until_first_picture: 0.02,
            glances,
        };
        Live {
            scene: "made-up".into(),
            camera: "/Camera".into(),
            size: SIZE,
            bounces: 16,
            frames: [1.0, 24.0],
            samples: 1024,
            exposure: 1.0,
            seconds_to_open: 0.1,
            opened: seconds(Vec::new()),
            moved: seconds(glances.next().into_iter().collect()),
            on_the_way_frame: 12.5,
            on_the_way: glances.next().unwrap(),
            pictures_a_second,
            leaves_out: Vec::new(),
            problems: Vec::new(),
            finished: finished(),
            finished_on_the_way: finished().picture,
        }
    }

    #[test]
    fn a_window_keeps_up_only_when_it_reaches_every_goal() {
        let right = || picture(0.5, 0.3);
        assert_eq!(
            live(60.0, [right(), right()]).answer().verdict,
            Verdict::Good
        );
        for (live, reason) in [
            (live(10.0, [right(), right()]), "While things move, only 10"),
            (
                live(60.0, [picture(0.47, 0.3), right()]),
                "One second after a change, Ball is 6%",
            ),
            (
                live(60.0, [right(), picture(0.5, 0.26)]),
                "While things move, Wall is 13%",
            ),
        ] {
            let answer = live.answer();
            assert_eq!(answer.verdict, Verdict::Off, "{answer:?}");
            let mut reasons = answer.reasons.iter();
            assert!(reasons.any(|text| text.starts_with(reason)), "{answer:?}");
        }
    }

    #[test]
    fn problems_are_no_secret() {
        let mut live = live(60.0, [picture(0.5, 0.3), picture(0.5, 0.3)]);
        assert_eq!(live.answer().reasons, [""; 0]);
        live.problems = vec!["Pictures in motion keep their noise.".to_owned()];
        let answer = live.answer();
        assert_eq!(answer.verdict, Verdict::Good);
        let reason = &answer.reasons[0];
        assert!(reason.starts_with("Something is wrong"), "{answer:?}");
    }

    #[test]
    fn both_renderers_are_asked_about_the_same_object() {
        let live = live(60.0, [picture(0.4, 0.3), picture(0.5, 0.3)]);
        let goals = Goals::AFTER_A_SECOND;
        // Its worst object is the wall.
        let draft = picture(0.51, 0.2);
        let close = closeness(&draft, &live.finished, 1.0, goals);
        let objects = objects(&draft, &live.finished, 1.0, goals);
        let lines = numbers(&live, (&close, &objects), &Names::new(&live.finished));
        let mut lines = lines.iter();
        let line = lines.find(|(_, about, ..)| about == "worst object: Ball");
        let (_, _, [ours, _, draft], _) = line.expect("the ball is too dark");
        assert_eq!((ours.as_str(), draft.as_str()), ("−20%", "+2%"));
    }
}
