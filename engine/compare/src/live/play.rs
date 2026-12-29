//! A scene that plays in a window nobody sees, and what that shows.

use std::path::Path;
use std::sync::mpsc;
use std::thread;
use std::time::{Duration, Instant};

use image::RgbImage;
use serde::Serialize;

use super::Watcher;
use crate::compare::write_json;
use crate::ours::{OpenScene, patiently};
use crate::visible::{self, screen_value};
use crate::window::Photo;
use crate::{Error, Note, OurError, Ours, View};

/// Of each second, so many pictures are kept, like in a video.
const PICTURES_A_SECOND: u32 = 30;

/// Before things move and after that, they stand still for so many seconds.
const AT_REST: f64 = 1.0;

/// How to play a scene.
#[derive(Clone, Copy, Debug)]
pub struct Play {
    /// From the frame of the view to this one.
    pub last_frame: f64,
    /// That takes so many seconds.
    pub seconds: f64,
    /// Whether the noise stays in the pictures.
    pub shows_noise: bool,
}

/// What a window showed while a scene played in it.
#[derive(Serialize)]
pub struct Film {
    pub scene: String,
    pub camera: String,
    pub size: [u32; 2],
    pub bounces: u32,
    /// It played from the first of these moments of the scene to the second.
    pub frames: [f64; 2],
    /// The scene time actually on screen for each numbered picture. Empty until the first
    /// picture arrives. A slow window can show the same frame for several pictures.
    pub shown_frames: Vec<Option<f64>>,
    /// For each pixel of the finished pictures, including the one that sets the exposure.
    pub samples: u32,
    /// How long that took.
    pub seconds: f64,
    /// How often the window showed something new in that time.
    pub new_pictures_a_second: f64,
    /// So many pictures were kept of each second, new ones or not.
    pub kept_a_second: u32,
    /// What the pictures are multiplied with.
    pub exposure: f64,
    /// What our pictures do not show, or not as the scene has it.
    pub leaves_out: Vec<Note>,
    /// Whether the noise was to stay in the pictures.
    pub shows_noise: bool,
    /// See [`CleanPicture::problems`](n3_live::CleanPicture::problems).
    pub problems: Vec<String>,
    #[serde(skip)]
    pictures: Vec<RgbImage>,
    #[serde(skip)]
    view: View,
}

/// One pair of numbered PNGs. There is no comparison before the window's first picture.
#[derive(Serialize)]
struct Pair {
    number: usize,
    frame: Option<f64>,
    visible: Option<f64>,
}

impl Film {
    /// Writes `0001.png` and so on, and `numbers.json`, into a folder.
    pub fn write(&self, folder: &Path) -> Result<(), Error> {
        write_json("Ours", self, folder)?;
        for (picture, number) in self.pictures.iter().zip(1..) {
            let path = folder.join(format!("{number:04}.png"));
            let saved = picture.save(&path);
            saved.map_err(|why| Error::file(&path, why))?;
        }
        Ok(())
    }

    /// Writes the finished counterpart of each numbered picture, at the same exposure.
    /// The accompanying `numbers.json` records FLIP for each pair of PNGs.
    /// This happens after playback, so it cannot change the speed or poses in the film.
    pub fn write_finished(&self, ours: &mut Ours, folder: &Path) -> Result<(), Error> {
        std::fs::create_dir_all(folder).map_err(|why| Error::file(folder, why))?;
        let mut scene = OpenScene::new(ours, &self.view).map_err(Error::Ours)?;
        let [width, height] = self.size;
        let mut previous = None;
        let mut picture = RgbImage::new(width, height);
        let mut scores = Vec::with_capacity(self.shown_frames.len());
        for (index, (&frame, shown)) in self.shown_frames.iter().zip(&self.pictures).enumerate() {
            let number = index + 1;
            let path = folder.join(format!("{number:04}.png"));
            if previous == Some(frame) {
                let last = folder.join(format!("{index:04}.png"));
                std::fs::copy(last, &path).map_err(|why| Error::file(&path, why))?;
            } else {
                if let Some(frame) = frame {
                    scene.show_frame(frame).map_err(Error::Ours)?;
                    let (finished, _) = ours.finish(&mut scene, &self.view).map_err(Error::Ours)?;
                    let exposed = scene.exposed(&finished).map_err(Error::Ours)?;
                    picture = super::displayed(&exposed, self.exposure);
                }
                picture.save(&path).map_err(|why| Error::file(&path, why))?;
                previous = Some(frame);
            }
            // At rest the window can get better each time it shows the same pose.
            let visible = frame.map(|_| visible::difference(&picture, shown, self.size).mean);
            scores.push(Pair {
                number,
                frame,
                visible,
            });
        }
        #[derive(Serialize)]
        struct Comparison {
            samples: u32,
            pairs: Vec<Pair>,
        }
        let comparison = Comparison {
            samples: self.samples,
            pairs: scores,
        };
        write_json("Ours", &comparison, folder)
    }
}

/// Plays a scene in a window that nobody sees and keeps what that shows.
pub fn play(ours: &mut Ours, view: &View, how: Play) -> Result<Film, Error> {
    let film = patiently(|| Watcher::new(ours, view)?.play(how));
    film.map_err(Error::Ours)
}

/// What becomes of a photo.
struct Shot {
    /// Index in the film, independent of when the read completes.
    first: u32,
    exposure: f32,
    /// For how many pictures of the film it stands. When the window was late, for more than one.
    pictures: u32,
}

fn develop(photos: mpsc::Receiver<(Photo, Shot)>) -> Result<Vec<RgbImage>, OurError> {
    let screen = Screen::new();
    let mut film = Vec::new();
    for (photo, shot) in photos {
        let picture = photo.read(shot.exposure)?;
        let [width, height] = picture.size();
        let values = picture.pixels().iter().flatten();
        let values = values.map(|&light| screen.value(light)).collect();
        let picture = RgbImage::from_raw(width, height, values).expect("three for each pixel");
        film.push((shot.first, picture, shot.pictures));
    }
    film.sort_unstable_by_key(|&(first, _, _)| first);
    Ok(film
        .into_iter()
        .flat_map(|(_, picture, count)| std::iter::repeat_n(picture, count as usize))
        .collect())
}

/// What [`visible::screen_value`] says for many amounts of light. Looking there is so much faster
/// that one thread keeps up with a window.
struct Screen(Vec<u8>);

impl Screen {
    const LAST: u16 = u16::MAX;

    /// More of them for dark places, where the eye sees more.
    fn new() -> Self {
        let light = |i| (f64::from(i) / f64::from(Self::LAST)).powi(2);
        Self((0..=Self::LAST).map(light).map(screen_value).collect())
    }

    fn value(&self, light: f32) -> u8 {
        let place = light.clamp(0.0, 1.0).sqrt() * f32::from(Self::LAST);
        self.0[place.round() as usize]
    }
}

impl Watcher<'_> {
    fn play(mut self, how: Play) -> Result<Film, OurError> {
        let Play {
            last_frame,
            seconds,
            shows_noise,
        } = how;
        self.window.show_noise(shows_noise);
        let first_frame = self.view.frame;
        self.scene.show_frame(last_frame)?;
        let exposure = visible::exposure(&self.finish()?);
        self.scene.show_frame(first_frame)?;

        // The photos are large, so each one is made smaller as soon as it is there. That must not
        // keep the window waiting.
        let (hand_over, shots) = mpsc::channel();
        let developing = thread::spawn(move || develop(shots));
        // The window gets a second to show something at all.
        let start = Instant::now() + Duration::from_secs(1);
        let (mut shown, mut kept) = (first_frame, 0);
        let pictures_by = |seconds: f64| (seconds * f64::from(PICTURES_A_SECOND)) as u32;
        // The film has all of them, also when the window is late at its end.
        let all = pictures_by(AT_REST + seconds + AT_REST);
        // How many pictures the window had shown before things moved.
        let mut before = None;
        let mut displayed = None;
        let mut camera_exposure = self.scene.exposure();
        let mut shown_frames = Vec::with_capacity(all as usize);
        while kept < all {
            let now = start.elapsed().as_secs_f64();
            let along = ((now - AT_REST) / seconds).clamp(0.0, 1.0);
            let frame = first_frame + (last_frame - first_frame) * along;
            if frame != shown && self.window.is_ready_for_changes() {
                before.get_or_insert(self.window.pictures());
                self.scene.show_frame(frame)?;
                shown = frame;
            }
            self.next_frame()?;
            // Keep the previous time until this pose is ready. An exposure
            // change alone can use the same picture with a new multiplier.
            if self.window.is_ready_for_changes() {
                displayed = Some(shown);
                camera_exposure = self.scene.exposure();
            }
            let due = pictures_by(start.elapsed().as_secs_f64()).min(all);
            if due > kept {
                let shot = Shot {
                    first: kept,
                    exposure: camera_exposure * exposure as f32,
                    pictures: due - kept,
                };
                shown_frames.extend(std::iter::repeat_n(displayed, shot.pictures as usize));
                let hand_over = hand_over.clone();
                // Nobody takes it when something went wrong with another one. That is told below.
                let send = move |photo| drop(hand_over.send((photo, shot)));
                self.window.photo(self.ours).when_taken(send);
                kept = due;
            }
        }
        let new_pictures = self.window.pictures() - before.unwrap_or(self.window.pictures());
        drop(hand_over);
        self.ours.device.poll(wgpu::PollType::wait_indefinitely())?;
        let pictures = developing.join().expect("developing does not fail")?;
        if pictures.len() != kept as usize {
            return Err(n3_render::Error::LostWork.into());
        }
        Ok(Film {
            scene: self.view.name.clone(),
            camera: self.view.camera.clone(),
            size: self.view.size,
            bounces: self.view.bounces,
            frames: [first_frame, last_frame],
            samples: self.view.samples,
            view: self.view.clone(),
            shown_frames,
            seconds,
            new_pictures_a_second: f64::from(new_pictures) / seconds,
            kept_a_second: PICTURES_A_SECOND,
            exposure,
            leaves_out: self.scene.leaves_out(),
            shows_noise,
            problems: self.window.problems(),
            pictures,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_screen_shows_what_was_computed() {
        let screen = Screen::new();
        for i in 0..=1000 {
            let light = (i as f32 / 900.0).powi(3);
            let right = screen_value(f64::from(light));
            assert!(screen.value(light).abs_diff(right) <= 1, "{light}");
        }
        assert_eq!(
            [-1.0, 0.0, 1.0, 9.0].map(|light| screen.value(light)),
            [0, 0, 255, 255]
        );
    }

    /// Changing just camera exposure need not create another quick picture.
    /// The light on the wall stays the same from frame 1 to frame 5.
    #[test]
    fn the_picture_can_get_brighter_without_moving() {
        let mut view = View::made_up([96, 48]);
        view.scene = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/corner.usda");
        view.camera = "/Scene/Camera".into();
        view.frame = 1.0;
        view.samples = 16;
        let mut ours = Ours::open().unwrap();
        let how = Play {
            last_frame: 5.0,
            seconds: 0.5,
            shows_noise: false,
        };
        let film = play(&mut ours, &view, how).unwrap();
        assert_eq!(film.shown_frames[25], Some(view.frame));
        assert!(
            film.shown_frames
                .iter()
                .flatten()
                .any(|&time| time > 1.0 && time < 5.0)
        );
        assert_eq!(film.shown_frames.last(), Some(&Some(how.last_frame)));
        let light = |image: &RgbImage| image.pixels().map(|p| u32::from(p[1])).sum::<u32>();
        assert!(light(film.pictures.last().unwrap()) > light(&film.pictures[25]));
    }

    /// The box of the scene goes from one place to another. It stands still for a second before
    /// that and after it.
    #[test]
    fn a_film_has_all_of_the_way() {
        let mut view = View::made_up([96, 54]);
        view.scene = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/room-moves-dark.usda");
        view.camera = "/Room/Camera".into();
        view.frame = 1.0;
        view.samples = 16;
        let mut ours = Ours::open().unwrap();
        let how = Play {
            last_frame: 24.0,
            seconds: 1.0,
            shows_noise: false,
        };
        let film = play(&mut ours, &view, how).unwrap();
        assert!(
            film.new_pictures_a_second > 2.0,
            "{}",
            film.new_pictures_a_second
        );
        let count = film.pictures.len();
        assert_eq!(count, 90, "three seconds, however busy this Mac is");

        assert_eq!(film.shown_frames.len(), count);
        assert_eq!(film.shown_frames[25], Some(view.frame));
        assert_eq!(film.shown_frames[count - 1], Some(how.last_frame));
        assert!((view.frame..how.last_frame).contains(&film.shown_frames[45].unwrap()));
        assert!(film.shown_frames.is_sorted());
        let off = |a: usize, b: usize| {
            let pixels = std::iter::zip(film.pictures[a].as_raw(), film.pictures[b].as_raw());
            pixels.map(|(a, b)| u64::from(a.abs_diff(*b))).sum::<u64>()
        };
        let (noise, way) = (off(count - 2, count - 1), off(25, count - 1));
        assert!(way > 4 * noise, "{way} {noise}");
        let halfway = off(45, 25).min(off(45, count - 1));
        assert!(halfway > 2 * noise, "{halfway} {noise}");

        let folder = std::env::temp_dir().join(format!("n3-film-{}", std::process::id()));
        film.write(&folder).unwrap();
        assert!(folder.join(format!("{count:04}.png")).exists());
        assert!(folder.join("numbers.json").exists());
        let finished = folder.join("finished");
        film.write_finished(&mut ours, &finished).unwrap();
        let pixels = |number| std::fs::read(finished.join(format!("{number:04}.png"))).unwrap();
        assert_eq!(pixels(25), pixels(26));
        assert_ne!(pixels(26), pixels(46));
        assert_ne!(pixels(46), pixels(count));

        let numbers = std::fs::read(finished.join("numbers.json")).unwrap();
        let comparison: serde_json::Value = serde_json::from_slice(&numbers).unwrap();
        let pairs = comparison["pairs"].as_array().unwrap();
        assert_eq!(pairs.len(), count);
        let middle = &pairs[45];
        assert_eq!(middle["number"], 46);
        let shown = film.shown_frames[45].unwrap();
        let reported = middle["frame"].as_f64().unwrap();
        assert!((shown - reported).abs() <= f64::EPSILON * shown.abs());
        let right = image::load_from_memory(&pixels(46)).unwrap().into_rgb8();
        let measured = visible::difference(&right, &film.pictures[45], view.size);
        let score = middle["visible"].as_f64().unwrap();
        assert!((score - measured.mean).abs() <= f64::EPSILON);
        std::fs::remove_dir_all(&folder).unwrap();
    }
}
