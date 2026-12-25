//! How bright each object is in our picture, compared with the reference.
//!
//! Averages hide noise but not mistakes: a lamp that is 2% too strong shows up here long
//! before anyone sees it. Every number says how far noise alone could have moved it.

use serde::Serialize;

use crate::{Drawing, Kind, Picture, luminance};

/// Fewer pixels than this say too little about how much they scatter.
const FEWEST_PIXELS: usize = 64;

/// What a screen shows as its first step above black. Twice nothing is still nothing,
/// so objects that both pictures show darker than this are not judged.
pub(crate) const BLACK: f64 = 1.0 / 255.0 / 12.92;

/// Our brightness divided by theirs.
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct Ratio {
    /// 1 is the same, 1.01 is one percent brighter.
    pub value: f64,
    /// Both pictures drawn again with other random numbers would move the value by less
    /// than this in 95 of 100 cases. This holds while every pixel has noise of its own. After
    /// noise removal neighbors share theirs, and the value is less sure than this says.
    pub give_or_take: f64,
}

impl Ratio {
    /// How far from the same: 0.01 is one percent brighter, -0.01 one percent darker.
    pub fn off(&self) -> f64 {
        self.value - 1.0
    }
}

/// How a number compares with its goal, given the noise.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Verdict {
    /// Beyond the goal, and noise cannot explain it.
    Off,
    /// Noise alone could have carried it over the goal.
    Unclear,
    /// Beyond the goal, but Cycles drawn again is as far off. That is noise and no mistake.
    Chance,
    /// Within the goal, noise included.
    Good,
    /// Too small or too dark to say anything.
    NotJudged,
}

/// One object's brightness in our picture.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Measured {
    /// The USD path; none for the background.
    pub path: Option<String>,
    pub kind: Kind,
    /// Only pixels whose eight neighbors show the same object count, so edges do not.
    pub pixels: usize,
    pub ours: Ratio,
    /// The same number for Cycles drawn again with other random numbers.
    pub cycles_again: Ratio,
    /// Red, green and blue of our picture, each divided by the reference's.
    pub ours_by_color: [f64; 3],
    /// How far the brightness may be off.
    pub goal: f64,
    pub verdict: Verdict,
}

/// How far an object's brightness may be off, by what it is made of.
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct BrightnessGoal {
    pub matte: f64,
    pub shiny_or_glass: f64,
}

impl BrightnessGoal {
    fn of(&self, kind: Kind) -> f64 {
        match kind {
            Kind::Matte | Kind::Light => self.matte,
            Kind::Shiny | Kind::Glass => self.shiny_or_glass,
        }
    }
}

/// Compares every object and the background, mistakes first and the largest of them on top.
///
/// `exposure` is what the pictures are multiplied with on a screen; it decides what counts as
/// black. `known` says that the reference is the truth itself and no picture by Cycles. Then
/// it is no excuse that Cycles is as far off.
pub fn by_object(
    ours: &Picture,
    reference: &Drawing,
    again: &Picture,
    exposure: f64,
    goal: BrightnessGoal,
    known: bool,
) -> Vec<Measured> {
    let black = BLACK / exposure;
    let mut all: Vec<Measured> = insides(reference)
        .into_iter()
        .enumerate()
        .filter(|(_, pixels)| !pixels.is_empty())
        .map(|(number, pixels)| {
            // Nothing is behind the background, so it has no noise and is held to the stricter goal.
            let object = number.checked_sub(1).map(|i| &reference.objects[i]);
            let kind = object.map_or(Kind::Matte, |object| object.kind);
            let compared = |picture: &Picture, weigh: fn([f32; 3]) -> f64| {
                ratio(picture, &reference.picture, &pixels, black, weigh)
            };
            let (mine, theirs) = (compared(ours, luminance), compared(again, luminance));
            let dark = |p: &Picture| mean(p, &pixels, luminance) < black;
            let goal = goal.of(kind);
            Measured {
                path: object.map(|object| object.path.clone()),
                kind,
                pixels: pixels.len(),
                ours: mine,
                cycles_again: theirs,
                ours_by_color: [
                    compared(ours, |c| c[0].into()).value,
                    compared(ours, |c| c[1].into()).value,
                    compared(ours, |c| c[2].into()).value,
                ],
                goal,
                verdict: if pixels.len() < FEWEST_PIXELS || dark(ours) && dark(&reference.picture) {
                    Verdict::NotJudged
                } else {
                    Verdict::Unclear // until all that can be judged are known
                },
            }
        })
        .collect();
    let judged = |m: &&mut Measured| m.verdict != Verdict::NotJudged;
    let together = all.iter_mut().filter(judged).count();
    for object in all.iter_mut().filter(judged) {
        let excuse = (!known).then_some(object.cycles_again);
        object.verdict = judge(object.ours, excuse, object.goal, together);
    }
    let share_of_goal = |m: &Measured| m.ours.off().abs() / m.goal;
    all.sort_by(|a, b| {
        a.verdict
            .cmp(&b.verdict)
            .then(share_of_goal(b).total_cmp(&share_of_goal(a)))
    });
    all
}

/// All light in the picture together, without the lights themselves: they outshine the rest.
/// A small mistake on a thousand small objects shows here and nowhere else.
pub fn of_all(ours: &Picture, reference: &Drawing) -> Ratio {
    let is_light =
        |&number: &u32| number > 0 && reference.objects[number as usize - 1].kind == Kind::Light;
    let shown = reference.shown.iter().enumerate();
    let pixels: Vec<usize> = shown
        .filter(|(_, n)| !is_light(n))
        .map(|(i, _)| i)
        .collect();
    ratio(
        ours,
        &reference.picture,
        &pixels,
        f64::MIN_POSITIVE,
        luminance,
    )
}

/// Whether a difference is real and too large. It is not when `again`, Cycles drawn a second
/// time, differs from itself by as much.
///
/// `together` is how many numbers of one picture are judged. Of three hundred noisy objects
/// some fifteen are farther off than their "give or take" by chance alone, so a mistake must
/// be surer the more there are.
pub(crate) fn judge(ours: Ratio, again: Option<Ratio>, goal: f64, together: usize) -> Verdict {
    let off = ours.off().abs();
    if off + ours.give_or_take <= goal {
        Verdict::Good
    } else if off - ours.give_or_take / 2.0 * reach_of_chance(together) <= goal {
        Verdict::Unclear
    } else if again.is_some_and(|again| off <= again.off().abs()) {
        Verdict::Chance
    } else {
        Verdict::Off
    }
}

/// How many times their usual error the farthest of `count` numbers may be off by chance.
/// Of 100 pictures without a mistake at most 5 have one beyond it: a normal error is beyond
/// `z` times its usual size in at most exp(-z²/2) of all cases.
pub(crate) fn reach_of_chance(count: usize) -> f64 {
    (2.0 * (count as f64 / 0.05).ln()).sqrt()
}

/// The mean of ours divided by the mean of theirs. A reference darker than `black`
/// counts as that, so that light where there should be none gives a large number
/// instead of an infinite one.
fn ratio(
    ours: &Picture,
    reference: &Picture,
    pixels: &[usize],
    black: f64,
    weigh: impl Fn([f32; 3]) -> f64,
) -> Ratio {
    let count = pixels.len() as f64;
    let theirs = mean(reference, pixels, &weigh).max(black);
    let value = mean(ours, pixels, &weigh) / theirs;
    // How much single pixels scatter around that one ratio, in both pictures together.
    let scatter = pixels
        .iter()
        .map(|&i| (weigh(ours.pixels()[i]) - value * weigh(reference.pixels()[i])).powi(2));
    let one_pixel = (scatter.sum::<f64>() / (count - 1.0).max(1.0)).sqrt();
    Ratio {
        value,
        give_or_take: 2.0 * one_pixel / count.sqrt() / theirs,
    }
}

fn mean(picture: &Picture, pixels: &[usize], weigh: impl Fn([f32; 3]) -> f64) -> f64 {
    let sum: f64 = pixels.iter().map(|&i| weigh(picture.pixels()[i])).sum();
    sum / pixels.len() as f64
}

/// For the background and then for each object, the pixels that show nothing else: those
/// whose eight neighbors all show the same.
fn insides(drawing: &Drawing) -> Vec<Vec<usize>> {
    let [width, height] = drawing.picture.size().map(|side| side as usize);
    let shown = &drawing.shown;
    let mut insides = vec![Vec::new(); drawing.objects.len() + 1];
    for row in 1..height.saturating_sub(1) {
        for column in 1..width.saturating_sub(1) {
            let middle = row * width + column;
            let same = [middle - width, middle, middle + width]
                .iter()
                .all(|&i| shown[i - 1..=i + 1].iter().all(|&n| n == shown[middle]));
            if same {
                insides[shown[middle] as usize].push(middle);
            }
        }
    }
    insides
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{Noise, drawing};

    const GOAL: BrightnessGoal = BrightnessGoal {
        matte: 0.01,
        shiny_or_glass: 0.03,
    };

    /// 90 by 60 pixels in three equal columns: nothing, "/Left" and "/Right".
    fn scene(noise: &mut Noise, scatter: f64, light: [f64; 3]) -> Picture {
        let pixels = (0..90 * 60).map(|i| {
            let level = light[i % 90 / 30];
            [(level * noise.around_one(scatter)) as f32; 3]
        });
        Picture::new([90, 60], pixels.collect()).unwrap()
    }

    fn measured(scatter: f64, light: [f64; 3], ours: [f64; 3]) -> Vec<Measured> {
        let mut noise = Noise::new(7);
        let shown = (0..90 * 60).map(|i| (i % 90 / 30) as u32).collect();
        let kinds = [("/Left", Kind::Matte), ("/Right", Kind::Shiny)];
        let reference = drawing(scene(&mut noise, scatter / 3.0, light), shown, &kinds);
        let again = scene(&mut noise, scatter, light);
        by_object(
            &scene(&mut noise, scatter, ours),
            &reference,
            &again,
            1.0,
            GOAL,
            false,
        )
    }

    fn of<'a>(all: &'a [Measured], path: &str) -> &'a Measured {
        all.iter()
            .find(|m| m.path.as_deref() == Some(path))
            .unwrap()
    }

    #[test]
    fn the_same_light_is_good_and_edges_do_not_count() {
        let all = measured(0.05, [0.0, 0.5, 0.2], [0.0, 0.5, 0.2]);
        for path in ["/Left", "/Right"] {
            let object = of(&all, path);
            assert_eq!(object.verdict, Verdict::Good, "{object:?}");
            // 60 rows without the first and the last, 30 columns without the two at the sides.
            assert_eq!(object.pixels, 58 * 28);
        }
    }

    #[test]
    fn three_percent_more_is_found_on_the_right_object() {
        let all = measured(0.05, [0.0, 0.5, 0.2], [0.0, 0.515, 0.2]);
        assert_eq!(
            all[0].path.as_deref(),
            Some("/Left"),
            "the worst comes first"
        );
        assert_eq!(all[0].verdict, Verdict::Off);
        assert!((all[0].ours.off() - 0.03).abs() < all[0].ours.give_or_take);
        assert_eq!(of(&all, "/Right").verdict, Verdict::Good);
    }

    #[test]
    fn a_shiny_object_may_be_off_by_more() {
        let all = measured(0.05, [0.0, 0.5, 0.2], [0.0, 0.5, 0.204]);
        assert_eq!(of(&all, "/Right").verdict, Verdict::Good);
        let all = measured(0.05, [0.0, 0.5, 0.2], [0.0, 0.5, 0.21]);
        assert_eq!(of(&all, "/Right").verdict, Verdict::Off);
    }

    #[test]
    fn only_what_shines_or_is_clear_may_be_off_by_more() {
        let kinds = [Kind::Matte, Kind::Light, Kind::Shiny, Kind::Glass];
        assert_eq!(kinds.map(|kind| GOAL.of(kind)), [0.01, 0.01, 0.03, 0.03]);
    }

    #[test]
    fn strong_noise_is_called_noise() {
        // Every pixel is off by about its own brightness; 1624 of them cannot settle one percent.
        let all = measured(1.0, [0.0, 0.5, 0.2], [0.0, 0.5, 0.2]);
        assert_eq!(of(&all, "/Left").verdict, Verdict::Unclear);
    }

    #[test]
    fn many_noisy_objects_together_raise_no_alarm() {
        // Twenty pictures of 300 objects with 14 by 14 pixels inside, each off by 5% or so.
        const SIDE: usize = 16;
        const ACROSS: usize = 20;
        const SIZE: [usize; 2] = [SIDE * ACROSS, SIDE * 15];
        let count = SIZE[0] * SIZE[1];
        let noisy = |noise: &mut Noise, scatter| {
            let pixels = (0..count).map(|_| [(0.3 * noise.around_one(scatter)) as f32; 3]);
            Picture::new(SIZE.map(|side| side as u32), pixels.collect()).unwrap()
        };
        let object = |i: usize| i / SIZE[0] / SIDE * ACROSS + i % SIZE[0] / SIDE + 1;
        let shown: Vec<u32> = (0..count).map(|i| object(i) as u32).collect();
        let mut noise = Noise::new(11);
        let (mut beyond, mut alarms) = (0, 0);
        for _ in 0..20 {
            let picture = noisy(&mut noise, 0.2);
            let reference = drawing(picture, shown.clone(), &[("/Tile", Kind::Matte); 300]);
            let (ours, again) = (noisy(&mut noise, 0.7), noisy(&mut noise, 0.7));
            let all = by_object(&ours, &reference, &again, 1.0, GOAL, false);
            beyond += all
                .iter()
                .filter(|m| m.ours.off().abs() > m.ours.give_or_take)
                .count();
            alarms += usize::from(all.iter().any(|m| m.verdict == Verdict::Off));
        }
        assert!(
            (200..400).contains(&beyond),
            "one in twenty of 6000, not {beyond}"
        );
        assert!(alarms <= 1, "false alarms in {alarms} of 20 pictures");
    }

    #[test]
    fn what_a_screen_shows_as_black_is_not_judged() {
        let all = measured(0.05, [0.0, 0.5, 1e-5], [0.0, 0.5, 2e-5]);
        assert_eq!(of(&all, "/Right").verdict, Verdict::NotJudged);
    }

    #[test]
    fn light_where_there_should_be_none_is_found() {
        let all = measured(0.05, [0.0, 0.5, 0.0], [0.0, 0.5, 0.1]);
        let right = of(&all, "/Right");
        assert_eq!(right.verdict, Verdict::Off);
        assert!(right.ours.value.is_finite() && right.ours.value > 100.0);
    }

    #[test]
    fn a_handful_of_pixels_is_not_judged() {
        // Those at the edges do not count.
        let mut shown = vec![0; 90 * 60];
        for row in 10..18 {
            shown[row * 90 + 10..row * 90 + 18].fill(1);
        }
        for row in 10..20 {
            shown[row * 90 + 30..row * 90 + 40].fill(2);
        }
        let reference = drawing(
            Picture::plain([90, 60], 0.5),
            shown,
            &[("/Dot", Kind::Matte), ("/Button", Kind::Matte)],
        );
        let ours = Picture::plain([90, 60], 0.6);
        let all = by_object(&ours, &reference, &reference.picture, 1.0, GOAL, false);
        let judged = |path| (of(&all, path).pixels, of(&all, path).verdict);
        assert_eq!(judged("/Dot"), (6 * 6, Verdict::NotJudged));
        assert_eq!(judged("/Button"), (8 * 8, Verdict::Off));
    }

    #[test]
    fn the_give_or_take_is_honest() {
        // Two hundred pairs of the same light: about 95 of 100 must land within what is promised.
        let shown: Vec<u32> = vec![1; 40 * 40];
        let noisy = |seed| {
            let mut noise = Noise::new(seed);
            let pixels = (0..40 * 40).map(|_| [(0.3 * noise.around_one(0.4)) as f32; 3]);
            Picture::new([40, 40], pixels.collect()).unwrap()
        };
        let inside = (0..200).filter(|&k| {
            let reference = drawing(noisy(2 * k), shown.clone(), &[("/All", Kind::Matte)]);
            let all = by_object(
                &noisy(2 * k + 1),
                &reference,
                &reference.picture,
                1.0,
                GOAL,
                false,
            );
            all[0].ours.off().abs() <= all[0].ours.give_or_take
        });
        let inside = inside.count();
        assert!((180..=199).contains(&inside), "{inside} of 200");
    }
}
