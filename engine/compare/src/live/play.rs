//! A scene that plays in a window nobody sees, and what that shows.

use std::path::Path;
use std::sync::mpsc;
use std::thread;
use std::time::{Duration, Instant};

use image::RgbImage;
use serde::Serialize;

use super::Watcher;
use crate::compare::write_json;
use crate::ours::patiently;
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
}

/// Plays a scene in a window that nobody sees and keeps what that shows.
pub fn play(ours: &mut Ours, view: &View, how: Play) -> Result<Film, Error> {
    let film = patiently(|| Watcher::new(ours, view)?.play(how));
    film.map_err(Error::Ours)
}

/// What becomes of a photo.
struct Shot {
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
        film.extend(std::iter::repeat_n(picture, shot.pictures as usize));
    }
    Ok(film)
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
            let due = pictures_by(start.elapsed().as_secs_f64()).min(all);
            if due > kept {
                let shot = Shot {
                    exposure: self.scene.exposure() * exposure as f32,
                    pictures: due - kept,
                };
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
        std::fs::remove_dir_all(&folder).unwrap();
    }
}
