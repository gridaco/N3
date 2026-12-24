//! Our picture against Cycles, and Cycles against itself.

use std::path::Path;

use serde::Serialize;

use crate::brightness::{self, BrightnessGoal, Measured, Ratio, Verdict};
use crate::visible::{self, Spot, Visible};
use crate::{Cycles, Drawing, Error, How, Look, Note, Picture, View, noise, sheet};

/// The random numbers of each Cycles picture. They must differ, or the floor would be zero.
const REFERENCE: u32 = 0;
const AGAIN: u32 = 1;

/// How close is close enough.
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct Goals {
    pub brightness: BrightnessGoal,
    /// The visible difference (FLIP) of the whole picture: 0 is none, 1 is total.
    pub visible: f64,
}

impl Goals {
    /// For a finished picture without noise removal.
    pub const FINISHED: Self = Self {
        brightness: BrightnessGoal {
            matte: 0.01,
            shiny_or_glass: 0.03,
        },
        visible: 0.02,
    };

    /// For what a window shows one second after a change.
    pub const AFTER_A_SECOND: Self = Self::quick(0.05);

    /// For what it shows while things move.
    pub const ON_THE_MOVE: Self = Self::quick(0.1);

    const fn quick(goal: f64) -> Self {
        Self {
            brightness: BrightnessGoal {
                matte: goal,
                shiny_or_glass: goal,
            },
            visible: goal,
        }
    }
}

/// What went wrong inside our own renderer.
pub type OurError = Box<dyn std::error::Error + Send + Sync>;

/// The pictures of one view and everything measured on them.
pub struct Comparison {
    /// What the sheet calls our picture. "Ours", unless something stands in for it.
    pub name: String,
    pub view: View,
    pub ours: Picture,
    /// Cycles without its shortcuts and with many samples.
    pub reference: Drawing,
    /// The same with as many samples as ours and other random numbers: the floor.
    pub again: Drawing,
    /// Cycles the way artists use it, only to look at.
    pub artist: Drawing,
    pub numbers: Numbers,
    pub(crate) difference: Visible,
}

/// Everything measured, as it is written next to the sheet.
#[derive(Clone, Debug, Serialize)]
pub struct Numbers {
    pub scene: String,
    pub camera: String,
    pub size: [u32; 2],
    pub frame: f64,
    pub samples: u32,
    pub bounces: u32,
    pub reference_samples: u32,
    /// What all pictures were multiplied with before they were shown and compared by eye.
    pub exposure: f64,
    pub goals: Goals,
    /// How many times as noisy ours is as Cycles with as many samples.
    pub times_as_noisy: f64,
    pub visible: WholePicture,
    /// The places where ours differs most, the worst first.
    pub spots: Vec<JudgedSpot>,
    /// All light in the picture, except the lights themselves.
    pub light: Light,
    /// Every object in the picture, the worst first.
    pub objects: Vec<Measured>,
    /// What ours does not show, or not as the scene has it. Only who drew it can know, so
    /// this is empty until the caller fills it in.
    pub ours_leaves_out: Vec<Note>,
    /// The same for Cycles.
    pub cycles_leaves_out: Vec<Note>,
}

/// The visible difference between whole pictures, averaged.
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct WholePicture {
    pub ours: f64,
    pub cycles_again: f64,
    pub verdict: Verdict,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct JudgedSpot {
    #[serde(flatten)]
    pub spot: Spot,
    pub verdict: Verdict,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct Light {
    pub ours: Ratio,
    pub cycles_again: Ratio,
    /// The goal of the most forgiving object in the picture.
    pub goal: f64,
    pub verdict: Verdict,
}

/// Compares our picture of a view with Cycles. `ours` gets the view and returns the
/// picture. It must draw exactly the scene file, camera, size, samples and bounces it
/// finds there, without noise removal, and multiply the light with the exposure of the
/// camera, as USD asks.
pub fn compare(
    cycles: &Cycles,
    view: &View,
    reference_samples: u32,
    goals: Goals,
    ours: impl FnOnce(&View) -> Result<Picture, OurError>,
) -> Result<Comparison, Error> {
    let ours = checked(ours(view), view)?;
    let mut many = view.clone();
    many.samples = reference_samples;
    let reference = cycles.draw(&many, How::new(Look::Fair, REFERENCE))?;
    let again = cycles.draw(view, How::new(Look::Fair, AGAIN))?;
    let artist = cycles.draw(view, How::new(Look::Artist, REFERENCE))?;
    let drawings = Drawings {
        reference,
        again,
        artist,
    };
    Ok(measure(view, reference_samples, goals, ours, drawings))
}

/// What Cycles made of one view.
pub(crate) struct Drawings {
    pub reference: Drawing,
    pub again: Drawing,
    pub artist: Drawing,
}

pub(crate) fn measure(
    view: &View,
    reference_samples: u32,
    goals: Goals,
    ours: Picture,
    drawings: Drawings,
) -> Comparison {
    let Drawings {
        reference,
        again,
        artist,
    } = drawings;
    let exposure = visible::exposure(&reference);
    let [shown, ours_shown, again_shown] = [&reference.picture, &ours, &again.picture]
        .map(|picture| visible::on_screen(picture, exposure));
    let width = view.size[0] as usize;
    let [difference, floor] =
        [&ours_shown, &again_shown].map(|p| visible::difference(&shown, p, view.size));
    let objects = brightness::by_object(
        &ours,
        &reference,
        &again.picture,
        exposure,
        goals.brightness,
        false,
    );
    let light = {
        let (ours, cycles_again) = (
            brightness::of_all(&ours, &reference),
            brightness::of_all(&again.picture, &reference),
        );
        let goal = objects
            .iter()
            .map(|m| m.goal)
            .fold(goals.brightness.matte, f64::max);
        Light {
            ours,
            cycles_again,
            goal,
            verdict: brightness::judge(ours, Some(cycles_again), goal, 1),
        }
    };
    let (spots, chance_at_a_spot) =
        visible::worst_spots(&difference, &floor, width, 3, close_up(view.size));
    let numbers = Numbers {
        scene: view.name.clone(),
        camera: view.camera.clone(),
        size: view.size,
        frame: view.frame,
        samples: view.samples,
        bounces: view.bounces,
        reference_samples,
        exposure,
        goals,
        times_as_noisy: noise::times_as_noisy(
            [&shown, &ours_shown, &again_shown],
            &reference.shown,
            width,
        ),
        visible: WholePicture {
            ours: difference.mean,
            cycles_again: floor.mean,
            verdict: judge_whole(difference.mean, floor.mean, goals.visible),
        },
        spots: spots
            .into_iter()
            .map(|spot| judged_spot(spot, goals.visible, chance_at_a_spot))
            .collect(),
        light,
        objects,
        ours_leaves_out: Vec::new(),
        cycles_leaves_out: reference.notes.clone(),
    };
    Comparison {
        name: "Ours".to_owned(),
        view: view.clone(),
        ours,
        reference,
        again,
        artist,
        numbers,
        difference,
    }
}

pub(crate) fn checked(ours: Result<Picture, OurError>, view: &View) -> Result<Picture, Error> {
    let ours = ours.map_err(Error::Ours)?;
    if ours.size() != view.size {
        return Err(Error::Size {
            ours: ours.size(),
            asked: view.size,
        });
    }
    Ok(ours)
}

/// Side of the part that a close-up shows, in pixels of the picture.
pub(crate) fn close_up(size: [u32; 2]) -> usize {
    let [width, height] = size.map(|side| side as usize);
    (width / 10)
        .clamp(visible::SPOT, 200)
        .min(width)
        .min(height)
}

/// Where that part begins: around the spot, but never past an edge.
pub(crate) fn close_up_corner(spot: [usize; 2], side: usize, size: [u32; 2]) -> [usize; 2] {
    [0, 1].map(|i| {
        let wanted = (spot[i] + visible::SPOT / 2).saturating_sub(side / 2);
        wanted.min(size[i] as usize - side)
    })
}

/// What chance does to the whole picture. Eighteen drawings of three scenes, which differed
/// only in their random numbers, were at most 1.6% apart in their visible difference from
/// the reference.
const CHANCE: f64 = 1.05;

fn judge_whole(ours: f64, again: f64, goal: f64) -> Verdict {
    if ours <= goal {
        Verdict::Good
    } else if ours <= again * CHANCE {
        Verdict::Chance
    } else {
        Verdict::Off
    }
}

fn judged_spot(spot: Spot, goal: f64, chance: f64) -> JudgedSpot {
    let verdict = match spot.stands_out(goal, chance) {
        true => Verdict::Off,
        false if spot.ours <= goal => Verdict::Good,
        false => Verdict::Chance,
    };
    JudgedSpot { spot, verdict }
}

impl Comparison {
    /// Writes `sheet.png` and `numbers.json` into a folder.
    pub fn write(&self, folder: &Path) -> Result<(), Error> {
        write_json(&self.name, &self.numbers, folder)?;
        sheet::write(self, &folder.join("sheet.png"))
    }
}

/// Writes the numbers and whose they are.
pub(crate) fn write_json(name: &str, numbers: &impl Serialize, folder: &Path) -> Result<(), Error> {
    #[derive(Serialize)]
    struct Named<'a, T> {
        picture: &'a str,
        #[serde(flatten)]
        numbers: &'a T,
    }
    std::fs::create_dir_all(folder).map_err(|why| Error::file(folder, why))?;
    let path = folder.join("numbers.json");
    let named = Named {
        picture: name,
        numbers,
    };
    let text = serde_json::to_string_pretty(&named).expect("plain data can always be written");
    std::fs::write(&path, text).map_err(|why| Error::file(&path, why))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{Noise, drawing};
    use crate::{Kind, View};

    const SIZE: [usize; 2] = [320, 200];

    /// A gray wall with a dark box and a bright ball in front, noisy like a real picture.
    fn scene(seed: u64, scatter: f64, box_light: f64, ball_at: f64) -> (Picture, Vec<u32>) {
        let mut noise = Noise::new(seed);
        let pixels = (0..SIZE[0] * SIZE[1]).map(|i| {
            let (x, y) = ((i % SIZE[0]) as f64, (i / SIZE[0]) as f64);
            let (light, number) = if (x - ball_at).hypot(y - 100.0) < 40.0 {
                (0.6, 2)
            } else if (40.0..110.0).contains(&x) && (60.0..150.0).contains(&y) {
                (box_light, 1)
            } else {
                (0.3, 3)
            };
            // Many samples: single pixels scatter a little and evenly.
            let sum: f64 = (0..16).map(|_| noise.around_one(scatter * 4.0)).sum();
            ([(light * sum / 16.0) as f32; 3], number)
        });
        let (colors, shown): (Vec<_>, Vec<_>) = pixels.unzip();
        let size = SIZE.map(|side| side as u32);
        (Picture::new(size, colors).unwrap(), shown)
    }

    fn compared(box_light: f64, ball_at: f64) -> Comparison {
        compared_with_noise(box_light, ball_at, 0.05)
    }

    fn compared_with_noise(box_light: f64, ball_at: f64, ours: f64) -> Comparison {
        let objects = [
            ("/Box", Kind::Matte),
            ("/Ball", Kind::Matte),
            ("/Wall", Kind::Matte),
        ];
        let drawn = |seed, scatter| {
            let (picture, shown) = scene(seed, scatter, 0.1, 220.0);
            drawing(picture, shown, &objects)
        };
        let drawings = Drawings {
            reference: drawn(1, 0.02),
            again: drawn(2, 0.05),
            artist: drawn(1, 0.0),
        };
        let (ours, _) = scene(3, ours, box_light, ball_at);
        let view = View::made_up(SIZE.map(|side| side as u32));
        measure(&view, 2048, Goals::FINISHED, ours, drawings)
    }

    fn verdicts(comparison: &Comparison) -> Vec<(&str, Verdict)> {
        let objects = comparison.numbers.objects.iter();
        objects
            .map(|m| (m.path.as_deref().unwrap_or("nothing"), m.verdict))
            .collect()
    }

    #[test]
    fn a_close_up_stays_inside_the_picture() {
        assert_eq!(close_up_corner([0, 0], 96, [960, 540]), [0, 0]);
        assert_eq!(close_up_corner([936, 516], 96, [960, 540]), [864, 444]);
        assert_eq!(close_up_corner([300, 200], 96, [960, 540]), [264, 164]);
        assert_eq!(close_up([1000, 60]), 60);
    }

    #[test]
    fn the_same_scene_with_other_noise_has_no_findings() {
        let comparison = compared(0.1, 220.0);
        assert!(
            verdicts(&comparison)
                .iter()
                .all(|(_, v)| *v == Verdict::Good)
        );
        assert_ne!(comparison.numbers.visible.verdict, Verdict::Off);
        assert!(
            comparison
                .numbers
                .spots
                .iter()
                .all(|spot| spot.verdict != Verdict::Off)
        );
    }

    #[test]
    fn a_noisier_picture_differs_more_but_no_object_is_named() {
        let numbers = compared_with_noise(0.1, 220.0, 0.1).numbers;
        assert!((1.7..2.1).contains(&numbers.times_as_noisy), "{numbers:?}");
        assert_eq!(numbers.visible.verdict, Verdict::Off);
        assert!(numbers.objects.iter().all(|m| m.verdict != Verdict::Off));
    }

    #[test]
    fn a_box_that_is_three_percent_brighter_is_caught() {
        let comparison = compared(0.103, 220.0);
        assert_eq!(verdicts(&comparison)[0], ("/Box", Verdict::Off));
        assert!(
            verdicts(&comparison)[1..]
                .iter()
                .all(|(_, v)| *v == Verdict::Good)
        );
        let off = comparison.numbers.objects[0].ours.off();
        assert!((off - 0.03).abs() < 0.005, "{off}");
    }

    #[test]
    fn a_ball_that_moved_two_pixels_is_caught() {
        let comparison = compared(0.1, 222.0);
        let worst = comparison.numbers.spots[0];
        assert_eq!(worst.verdict, Verdict::Off, "{worst:?}");
        // The spot is at the left or right end of the ball, not on the box or the wall.
        let [x, y] = worst
            .spot
            .corner
            .map(|c| c as f64 + visible::SPOT as f64 / 2.0);
        assert!(
            ((x - 221.0).hypot(y - 100.0) - 40.0).abs() < 20.0,
            "{worst:?}"
        );
    }
}
