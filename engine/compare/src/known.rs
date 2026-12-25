//! Scenes whose right picture is known without any renderer, like a white ball under an
//! even white sky, which must vanish. There Cycles is measured too, and not believed.

use std::path::Path;

use serde::Serialize;

use crate::brightness::{self, Measured, Verdict, reach_of_chance};
use crate::compare::{OurError, checked, write_json};
use crate::visible::{self, SPOT};
use crate::{Cycles, Drawing, Error, Goals, How, Look, Note, Picture, View, sheet};

/// Our picture of a scene that must have the same value everywhere.
pub struct Known {
    /// What the sheet calls our picture. "Ours", unless something stands in for it.
    pub name: String,
    pub ours: Picture,
    /// Cycles with as many samples.
    pub cycles: Drawing,
    pub numbers: KnownNumbers,
}

/// Everything measured, as it is written next to the sheet.
#[derive(Clone, Debug, Serialize)]
pub struct KnownNumbers {
    pub scene: String,
    pub camera: String,
    pub size: [u32; 2],
    pub frame: f64,
    pub samples: u32,
    pub bounces: u32,
    /// What every pixel must be.
    pub value: f32,
    pub goals: Goals,
    pub ours: Deviation,
    pub cycles: Deviation,
    /// Every object against the right value, the worst first. "Cycles again" is Cycles.
    pub objects: Vec<Measured>,
    /// See [`Numbers`](crate::Numbers).
    pub ours_leaves_out: Vec<Note>,
    pub cycles_leaves_out: Vec<Note>,
}

/// How far a picture is from the right value, as a share of it: 0.01 is one percent too
/// bright, -0.01 one percent too dark.
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct Deviation {
    /// The average. Below zero light got lost, above zero it was made up.
    pub mean: f64,
    /// How far a single pixel is off on average, no matter to which side.
    pub mean_of_pixels: f64,
    /// The pixel that is off the most, with its column and row.
    pub largest: f64,
    pub largest_at: [usize; 2],
    /// The square of 24 by 24 pixels that is off the most, with the column and row of its
    /// corner. Noise evens out in there, a mistake does not.
    pub largest_spot: f64,
    pub largest_spot_at: [usize; 2],
    /// How far noise alone moves the average of that square, in 95 of 100 cases.
    pub largest_spot_give_or_take: f64,
}

/// Compares our picture with the one value that every pixel must have.
pub fn compare_with_known(
    cycles: &Cycles,
    view: &View,
    value: f32,
    goals: Goals,
    ours: impl FnOnce(&View) -> Result<Picture, OurError>,
) -> Result<Known, Error> {
    let ours = checked(ours(view), view)?;
    let theirs = cycles.draw(view, How::new(Look::Fair, 0))?;
    Ok(measure(view, value, goals, ours, theirs))
}

fn measure(view: &View, value: f32, goals: Goals, ours: Picture, cycles: Drawing) -> Known {
    let right = Drawing {
        picture: Picture::plain(view.size, value),
        ..cycles.clone()
    };
    let numbers = KnownNumbers {
        scene: view.name.clone(),
        camera: view.camera.clone(),
        size: view.size,
        frame: view.frame,
        samples: view.samples,
        bounces: view.bounces,
        value,
        goals,
        ours: deviation(&ours, value),
        cycles: deviation(&cycles.picture, value),
        objects: brightness::by_object(&ours, &right, &cycles.picture, 1.0, goals.brightness, true),
        ours_leaves_out: Vec::new(),
        cycles_leaves_out: cycles.notes.clone(),
    };
    Known {
        name: "Ours".to_owned(),
        ours,
        cycles,
        numbers,
    }
}

impl Known {
    /// Writes `sheet.png` and `numbers.json` into a folder.
    pub fn write(&self, folder: &Path) -> Result<(), Error> {
        write_json(&self.name, &self.numbers, folder)?;
        sheet::write_known(self, &folder.join("sheet.png"))
    }
}

/// How far each pixel is off. Of its three colors, the one that is off the most.
pub(crate) fn deviations(picture: &Picture, value: f32) -> Vec<f32> {
    let off = |v: &f32| (v - value) / value;
    let most = |p: &[f32; 3]| p.iter().map(off).max_by(|a, b| a.abs().total_cmp(&b.abs()));
    picture.pixels().iter().filter_map(most).collect()
}

fn deviation(picture: &Picture, value: f32) -> Deviation {
    let width = picture.size()[0] as usize;
    let off = deviations(picture, value);
    let farthest = |(_, a): &(usize, f64), (_, b): &(usize, f64)| a.abs().total_cmp(&b.abs());
    let average =
        |f: fn(f64) -> f64| off.iter().map(|&v| f(v.into())).sum::<f64>() / off.len() as f64;
    let each = off.iter().map(|&v| f64::from(v)).enumerate();
    let (at, largest) = each.max_by(farthest).unwrap_or((0, 0.0));
    let spots = visible::spots(&off, width);
    let (corner, spot) = spots
        .max_by(|(_, a), (_, b)| a.abs().total_cmp(&b.abs()))
        .unwrap_or(([0, 0], 0.0));
    let inside: Vec<f64> = visible::pixels_of_spot(corner, picture.size())
        .map(|i| f64::from(off[i]))
        .collect();
    let count = inside.len() as f64;
    let scatter: f64 = inside.iter().map(|v| (v - spot).powi(2)).sum();
    Deviation {
        mean: average(|v| v),
        mean_of_pixels: average(f64::abs),
        largest,
        largest_at: [at % width, at / width],
        largest_spot: spot,
        largest_spot_at: corner,
        largest_spot_give_or_take: 2.0 * (scatter / (count - 1.0).max(1.0) / count).sqrt(),
    }
}

impl KnownNumbers {
    /// A spot can show any object, so it is held to the goal of the most forgiving one.
    pub(crate) fn spot_goal(&self) -> f64 {
        self.objects.iter().map(|m| m.goal).fold(0.0, f64::max)
    }

    /// Whether the worst spot is within its goal. It is the worst of many, so it must be
    /// surely off before that is a mistake and not chance.
    pub(crate) fn spot_verdict(&self) -> Verdict {
        let goal = self.spot_goal();
        let spots = (self.size[0] * self.size[1]) as usize / (SPOT * SPOT);
        let off = self.ours.largest_spot.abs();
        let chance = self.ours.largest_spot_give_or_take / 2.0 * reach_of_chance(spots.max(1));
        if off <= goal {
            Verdict::Good
        } else if off - chance <= goal {
            Verdict::Unclear
        } else {
            Verdict::Off
        }
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::Kind;
    use crate::testing::{Noise, drawing};

    #[test]
    fn the_right_picture_has_no_deviation() {
        let found = deviation(&Picture::plain([60, 40], 0.5), 0.5);
        assert_eq!((found.mean, found.mean_of_pixels), (0.0, 0.0));
        assert_eq!((found.largest, found.largest_spot), (0.0, 0.0));
    }

    /// Two balls that must vanish, each 40 by 40 pixels. `light` is what is left of theirs.
    fn balls(seed: u64, scatter: f64, light: [f64; 2]) -> Drawing {
        let mut noise = Noise::new(seed);
        let object = |i: usize| match (i % 120 / 40, i / 120) {
            (0, 10..50) => 1,
            (2, 10..50) => 2,
            _ => 0,
        };
        let shown: Vec<u32> = (0..120 * 60).map(object).collect();
        let pixels = shown.iter().map(|&number| match number {
            0 => [0.5; 3],
            n => [(0.5 * light[n as usize - 1] * noise.around_one(scatter)) as f32; 3],
        });
        let picture = Picture::new([120, 60], pixels.collect()).unwrap();
        drawing(
            picture,
            shown,
            &[("/Plain", Kind::Matte), ("/Coated", Kind::Shiny)],
        )
    }

    pub fn measured(scatter: f64, light: [f64; 2], theirs: [f64; 2]) -> Known {
        let (ours, theirs) = (balls(1, scatter, light), balls(2, scatter, theirs));
        let view = View::made_up([120, 60]);
        measure(&view, 0.5, Goals::FINISHED, ours.picture, theirs)
    }

    #[test]
    fn it_is_no_excuse_that_cycles_loses_light_too() {
        let known = measured(0.02, [1.0, 0.95], [1.0, 0.94]);
        let worst = &known.numbers.objects[0];
        assert_eq!(worst.path.as_deref(), Some("/Coated"));
        assert_eq!(worst.verdict, Verdict::Off);
        assert_eq!(known.numbers.spot_verdict(), Verdict::Off);
        assert!(
            known.numbers.objects[1..]
                .iter()
                .all(|m| m.verdict == Verdict::Good)
        );
    }

    #[test]
    fn noise_alone_is_no_mistake() {
        // A single pixel is off by 80%, and so the worst of all spots by 8% or so.
        let known = measured(0.8, [1.0, 1.0], [1.0, 1.0]);
        assert!(
            known.numbers.ours.largest_spot.abs() > 0.03,
            "{:?}",
            known.numbers.ours
        );
        assert_eq!(known.numbers.spot_verdict(), Verdict::Unclear);
        assert!(
            known
                .numbers
                .objects
                .iter()
                .all(|m| m.verdict != Verdict::Off)
        );
    }

    #[test]
    fn a_dark_corner_and_one_bright_pixel() {
        let mut pixels = vec![[0.5; 3]; 60 * 48];
        for row in 0..24 {
            pixels[row * 60..row * 60 + 24].fill([0.49; 3]);
        }
        pixels[47 * 60 + 59] = [0.5, 0.6, 0.5];
        let found = deviation(&Picture::new([60, 48], pixels).unwrap(), 0.5);
        assert!((found.largest - 0.2).abs() < 1e-6);
        assert_eq!(found.largest_at, [59, 47]);
        assert!((found.largest_spot + 0.02).abs() < 1e-6, "{found:?}");
        assert_eq!(found.largest_spot_at, [0, 0]);
        let expected = (-0.02 * 576.0 + 0.2) / (60.0 * 48.0);
        assert!((found.mean - expected).abs() < 1e-6);
    }
}
