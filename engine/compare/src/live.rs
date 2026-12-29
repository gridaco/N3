//! What a window shows in the first seconds after a change, and how often it shows
//! something new while things move.
//!
//! The pictures are compared with our own finished ones. How close those are to Cycles is
//! a question for [`compare`](crate::compare()).

mod play;

use std::collections::HashMap;
use std::f64::consts::TAU;
use std::path::{Path, PathBuf};
use std::time::Instant;

use glam::UVec2;
use image::RgbImage;
use n3_render::Seen;
use serde::Serialize;

use crate::brightness::{self, Measured, Ratio, Verdict};
use crate::compare::{Goals, write_json};
use crate::ours::{OpenScene, patiently};
use crate::window::{Photo, Window};
use crate::{Drawing, Error, Kind, Note, Object, OurError, Ours, Picture, View, sheet, visible};

pub use play::{Film, Play, play};

/// When to look at the window, in seconds after a change.
const MOMENTS: [f64; 5] = [0.1, 0.5, 1.0, 2.0, 10.0];

/// Things move there and back in this many seconds.
const THERE_AND_BACK: f64 = 2.0;

/// So many new pictures a second look like movement.
pub(crate) const PICTURES_A_SECOND: f64 = 30.0;

/// What a window shows of a scene that changes.
#[derive(Serialize)]
pub struct Live {
    pub scene: String,
    pub camera: String,
    pub size: [u32; 2],
    pub bounces: u32,
    /// Everything goes from the first of these moments of the scene to the second.
    pub frames: [f64; 2],
    /// Samples for each pixel of the finished pictures that the window is compared with.
    pub samples: u32,
    /// What all pictures are multiplied with before they are shown and compared by eye.
    pub exposure: f64,
    /// How long it took to read the file and hand it to the renderer.
    pub seconds_to_open: f64,
    /// Right after that.
    pub opened: FirstSeconds,
    /// How often the window showed something new while things went there and back. They went a
    /// bit further each time it was ready for that.
    pub pictures_a_second: f64,
    /// Scene time in the picture taken near the middle of the way there. It depends on
    /// when the window was ready for the next change.
    pub on_the_way_frame: f64,
    /// Compared to a finished picture at exactly that time.
    pub on_the_way: Glance,
    /// Then everything jumped to its last place and stayed there.
    pub moved: FirstSeconds,
    /// What our pictures do not show, or not as the scene has it.
    pub leaves_out: Vec<Note>,
    /// See [`CleanPicture::problems`](n3_live::CleanPicture::problems).
    pub problems: Vec<String>,
    /// In the last place.
    #[serde(skip)]
    pub(crate) finished: Drawing,
    #[serde(skip)]
    pub(crate) finished_on_the_way: Picture,
}

/// What the window showed after a change.
#[derive(Serialize)]
pub struct FirstSeconds {
    /// Until the card had painted the first picture of what is new.
    pub until_first_picture: f64,
    pub glances: Vec<Glance>,
}

/// What the window showed at one moment.
#[derive(Serialize)]
pub struct Glance {
    /// Since the change.
    pub seconds: f64,
    /// For each pixel. None while the window still shows what was there before.
    pub samples: u32,
    /// The size it was drawn at. While things move, that is smaller than the window.
    pub drawn: [u32; 2],
    #[serde(flatten)]
    pub closeness: Closeness,
    #[serde(skip)]
    pub(crate) picture: Picture,
}

/// How close a picture is to the finished one.
#[derive(Clone, Debug, Serialize)]
pub struct Closeness {
    /// How visible the difference is, from 0 to 1.
    pub visible: f64,
    /// Column and row where the most visible spot begins.
    pub worst_spot: [usize; 2],
    /// The object whose brightness is farthest off, if one is large enough to tell.
    pub worst_object: Option<WorstObject>,
}

#[derive(Clone, Debug, Serialize)]
pub struct WorstObject {
    /// The USD path; none for the background.
    pub path: Option<String>,
    pub brightness: Ratio,
    pub verdict: Verdict,
}

impl Live {
    /// The window one second after things were in their last place.
    pub fn after_a_second(&self) -> &Glance {
        let glances = self.moved.glances.iter();
        let off = |glance: &&Glance| (glance.seconds - 1.0).abs();
        glances
            .min_by(|a, b| off(a).total_cmp(&off(b)))
            .expect("somebody looked at the window")
    }

    /// Writes `sheet.png`, `numbers.json` and the two full-size PNGs used to measure
    /// motion. `draft` is what a faster renderer makes of the last place.
    pub fn write(&self, draft: &Drawing, folder: &Path) -> Result<(), Error> {
        write_json("Ours", self, folder)?;
        // The sheet scales the pictures and marks a detail. Keep the exact
        // inputs to FLIP as well, so anyone can check the number independently.
        for (name, picture) in [
            ("moving.png", &self.on_the_way.picture),
            ("finished.png", &self.finished_on_the_way),
        ] {
            let path = folder.join(name);
            displayed(picture, self.exposure)
                .save(&path)
                .map_err(|why| Error::file(&path, why))?;
        }
        sheet::write_live(self, draft, &folder.join("sheet.png"))
    }
}

fn displayed(picture: &Picture, exposure: f64) -> RgbImage {
    let [width, height] = picture.size();
    let rgb = visible::on_screen(picture, exposure);
    RgbImage::from_raw(width, height, rgb).expect("three for each pixel")
}

/// Opens a scene in a window that nobody sees and moves everything in it to where it is at
/// another frame. The finished pictures get the samples that the view asks for.
pub fn watch(ours: &mut Ours, view: &View, last_frame: f64) -> Result<Live, Error> {
    let watched = patiently(|| Watcher::new(ours, view)?.watch(last_frame, &MOMENTS));
    watched.map_err(Error::Ours)
}

struct Watcher<'a> {
    ours: &'a mut Ours,
    view: &'a View,
    scene: OpenScene,
    seconds_to_open: f64,
    window: Window,
}

/// Photos of the window, each with the seconds since the change.
struct Photos {
    until_first_picture: f64,
    photos: Vec<(f64, Photo)>,
}

/// The window while things went there and back.
struct OnTheWay {
    pictures_a_second: f64,
    /// Where things were when the photo was taken.
    frame: f64,
    photo: (f64, Photo),
}

/// Where things are, and since when.
struct Pushed {
    frame: f64,
    since: Instant,
}

impl<'a> Watcher<'a> {
    fn new(ours: &'a mut Ours, view: &'a View) -> Result<Self, OurError> {
        let start = Instant::now();
        let scene = OpenScene::new(ours, view)?;
        let seconds_to_open = start.elapsed().as_secs_f64();
        let size = UVec2::from(view.size);
        let window = Window::open(ours, size, scene.camera(size), view.bounces)?;
        Ok(Self {
            ours,
            view,
            scene,
            seconds_to_open,
            window,
        })
    }

    fn watch(mut self, last_frame: f64, moments: &[f64]) -> Result<Live, OurError> {
        // First everything that needs a clock, then the finished pictures.
        let opened = self.look(Instant::now(), moments)?;
        let on_the_way = self.there_and_back(last_frame)?;
        let change = Instant::now();
        self.scene.show_frame(last_frame)?;
        let moved = self.look(change, moments)?;

        let finished = self.finish()?;
        let exposure = visible::exposure(&finished);
        let moved = self.judge_all(moved, &finished, exposure)?;
        self.scene.show_frame(on_the_way.frame)?;
        let halfway = self.finish()?;
        let goals = Goals::ON_THE_MOVE;
        let glance = self.judge(on_the_way.photo, &halfway, exposure, goals)?;
        self.scene.show_frame(self.view.frame)?;
        let before = self.finish()?;
        Ok(Live {
            scene: self.view.name.clone(),
            camera: self.view.camera.clone(),
            size: self.view.size,
            bounces: self.view.bounces,
            frames: [self.view.frame, last_frame],
            samples: self.view.samples,
            exposure,
            seconds_to_open: self.seconds_to_open,
            opened: self.judge_all(opened, &before, exposure)?,
            pictures_a_second: on_the_way.pictures_a_second,
            on_the_way_frame: on_the_way.frame,
            on_the_way: glance,
            moved,
            leaves_out: self.scene.leaves_out(),
            problems: self.window.problems(),
            finished,
            finished_on_the_way: halfway.picture,
        })
    }

    /// Looks at the window at each of the moments after a change.
    fn look(&mut self, change: Instant, moments: &[f64]) -> Result<Photos, OurError> {
        let mut until_first_picture = f64::INFINITY;
        let mut photos = Vec::new();
        for &moment in moments {
            while change.elapsed().as_secs_f64() < moment {
                self.next_frame()?;
                if until_first_picture.is_infinite() && self.window.is_up_to_date()? {
                    until_first_picture = change.elapsed().as_secs_f64();
                }
            }
            photos.push((change.elapsed().as_secs_f64(), self.window.photo(self.ours)));
        }
        Ok(Photos {
            until_first_picture,
            photos,
        })
    }

    /// Moves things to their last place and back again, as often as the window can show it.
    fn there_and_back(&mut self, last_frame: f64) -> Result<OnTheWay, OurError> {
        let (start, before) = (Instant::now(), self.window.pictures());
        // Halfway there they are fastest.
        let there = self.push(start, 0.25, last_frame)?;
        let seconds = there.since.elapsed().as_secs_f64();
        let photo = (seconds, self.window.photo(self.ours));
        self.push(start, 1.0, last_frame)?;
        let pictures = self.window.pictures() - before;
        Ok(OnTheWay {
            pictures_a_second: f64::from(pictures) / start.elapsed().as_secs_f64(),
            frame: there.frame,
            photo,
        })
    }

    /// Moves things until this part of the way there and back lies behind them.
    fn push(&mut self, start: Instant, part: f64, last_frame: f64) -> Result<Pushed, OurError> {
        let first_frame = self.view.frame;
        let mut pushed: Option<Pushed> = None;
        loop {
            if self.window.is_ready_for_changes() {
                let now = start.elapsed().as_secs_f64() / THERE_AND_BACK;
                if let Some(pushed) = pushed.take_if(|_| now >= part) {
                    return Ok(pushed);
                }
                // They start and stop gently, as when somebody pushes them.
                let along = 0.5 - 0.5 * (now * TAU).cos();
                let frame = first_frame + (last_frame - first_frame) * along;
                pushed = Some(Pushed {
                    frame,
                    since: Instant::now(),
                });
                self.scene.show_frame(frame)?;
            }
            self.next_frame()?;
        }
    }

    fn next_frame(&mut self) -> Result<(), OurError> {
        let camera = self.scene.camera(self.view.size.into());
        self.window.frame(self.ours, &mut self.scene.scene, camera)
    }

    /// The scene as it is now, with all the samples that the view asks for.
    fn finish(&mut self) -> Result<Drawing, OurError> {
        let (picture, _) = self.ours.finish(&mut self.scene, self.view)?;
        let hits = patiently(|| picture.read_first_hits())?;
        let mut objects = Vec::new();
        let mut numbers = HashMap::new();
        let shown = hits.iter().map(|hit| match hit.seen {
            None => 0,
            Some(seen) => *numbers.entry(seen).or_insert_with(|| {
                objects.push(self.object(seen));
                objects.len() as u32
            }),
        });
        Ok(Drawing {
            shown: shown.collect(),
            distance: hits.iter().map(|hit| hit.depth).collect(),
            picture: self.scene.exposed(&picture)?,
            objects,
            notes: Vec::new(),
            folder: PathBuf::new(),
        })
    }

    fn object(&self, seen: Seen) -> Object {
        Object {
            path: self.scene.path(seen),
            kind: match seen {
                Seen::Object(_) => Kind::Matte,
                Seen::Light(_) => Kind::Light,
            },
        }
    }

    fn judge_all(
        &self,
        photos: Photos,
        finished: &Drawing,
        exposure: f64,
    ) -> Result<FirstSeconds, OurError> {
        let goals = Goals::AFTER_A_SECOND;
        let glances = photos
            .photos
            .into_iter()
            .map(|photo| self.judge(photo, finished, exposure, goals));
        Ok(FirstSeconds {
            until_first_picture: photos.until_first_picture,
            glances: glances.collect::<Result<_, _>>()?,
        })
    }

    fn judge(
        &self,
        (seconds, photo): (f64, Photo),
        finished: &Drawing,
        exposure: f64,
        goals: Goals,
    ) -> Result<Glance, OurError> {
        let (samples, drawn) = (photo.samples, photo.drawn.into());
        let picture = photo.develop(self.scene.exposure())?;
        Ok(Glance {
            seconds,
            samples,
            drawn,
            closeness: closeness(&picture, finished, exposure, goals),
            picture,
        })
    }
}

pub(crate) fn closeness(
    picture: &Picture,
    finished: &Drawing,
    exposure: f64,
    goals: Goals,
) -> Closeness {
    let size = finished.picture.size();
    let [right, shown] = [&finished.picture, picture].map(|p| visible::on_screen(p, exposure));
    let difference = visible::difference(&right, &shown, size);
    let spots = visible::spots(&difference.map, size[0] as usize);
    let worst_spot = spots.max_by(|(_, a), (_, b)| a.total_cmp(b));
    let worst_object = objects(picture, finished, exposure, goals)
        .into_iter()
        .next();
    Closeness {
        visible: difference.mean,
        worst_spot: worst_spot.map_or([0, 0], |(corner, _)| corner),
        worst_object: worst_object.map(|object| WorstObject {
            path: object.path,
            brightness: object.ours,
            verdict: object.verdict,
        }),
    }
}

/// Every object that is large enough to tell how bright it is, the worst first.
pub(crate) fn objects(
    picture: &Picture,
    finished: &Drawing,
    exposure: f64,
    goals: Goals,
) -> Vec<Measured> {
    // Nothing excuses a difference here, because the finished picture is the truth.
    let known = true;
    let mut objects = brightness::by_object(
        picture,
        finished,
        &finished.picture,
        exposure,
        goals.brightness,
        known,
    );
    objects.retain(|object| object.verdict != Verdict::NotJudged);
    objects
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A box that is at another place in every frame from 1 to 24.
    fn box_that_moves() -> View {
        let mut view = View::made_up([192, 108]);
        view.scene = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/room-moves-dark.usda");
        view.camera = "/Room/Camera".into();
        view.frame = 1.0;
        view.samples = 64;
        view
    }

    /// When a scene changes faster than a window can show it, most changes are never seen.
    #[test]
    fn only_what_a_window_has_shown_counts() {
        let view = box_that_moves();
        let mut ours = Ours::open().unwrap();
        let mut watcher = Watcher::new(&mut ours, &view).unwrap();
        // Then all programs are ready.
        watcher.finish().unwrap();
        let show = |watcher: &mut Watcher| {
            watcher.next_frame().unwrap();
            while !watcher.window.is_up_to_date().unwrap() {
                watcher.next_frame().unwrap();
            }
            watcher.window.pictures()
        };
        assert_eq!(watcher.window.pictures(), 0);
        for picture in 1..=5 {
            for part in [0.0, 0.3, 0.6] {
                let frame = f64::from(picture) + part;
                watcher.scene.show_frame(frame).unwrap();
            }
            assert_eq!(show(&mut watcher), picture);
            // Now it only gets better.
            assert_eq!([show(&mut watcher), show(&mut watcher)], [picture; 2]);
        }
    }

    #[test]
    fn a_box_that_moves_is_followed() {
        let view = box_that_moves();
        let mut ours = Ours::open().unwrap();
        let watcher = Watcher::new(&mut ours, &view).unwrap();
        let live = watcher.watch(24.0, &[0.2, 1.0]).unwrap();

        // Every number is far from what this Mac reaches, so a busy one passes as well.
        assert!(live.pictures_a_second > 2.0, "{}", live.pictures_a_second);
        assert!(live.moved.until_first_picture < 0.5);
        assert!((view.frame..24.0).contains(&live.on_the_way_frame));
        assert!(live.on_the_way.samples > 0);
        let after = live.after_a_second();
        assert!(after.samples > 8, "{}", after.samples);
        assert!(after.closeness.visible < 0.1, "{:?}", after.closeness);
        // It is the box in its new place that it shows, and not in the old one.
        let goals = Goals::AFTER_A_SECOND;
        let before = &live.opened.glances[1].picture;
        let old = closeness(before, &live.finished, live.exposure, goals);
        let new = &after.closeness;
        assert!(new.visible < 0.7 * old.visible, "{new:?} {old:?}");

        let folder = std::env::temp_dir().join(format!("n3-live-{}", std::process::id()));
        live.write(&live.finished, &folder).unwrap();
        assert!(folder.join("sheet.png").exists() && folder.join("numbers.json").exists());
        let [reference, shown] = ["finished.png", "moving.png"].map(|name| {
            let image = image::open(folder.join(name)).unwrap().into_rgb8();
            assert_eq!(image.dimensions(), (view.size[0], view.size[1]));
            image
        });
        let measured = visible::difference(&reference, &shown, view.size);
        assert_eq!(measured.mean, live.on_the_way.closeness.visible);
        std::fs::remove_dir_all(&folder).unwrap();
    }
}
