//! Turns a scene that moves into a film: one finished picture after the other, each with the blur
//! of what moves while the shutter is open.

mod print;
mod reel;
#[cfg(test)]
mod tests;
mod times;

use std::collections::HashSet;
use std::path::PathBuf;

use glam::UVec2;
use n3_live::{CleanPicture, Cleaner};
use n3_render::{Bounds, Camera, Guides, Picture, RaySearch, Renderer};

use crate::canvas::fitting_exposure;
use crate::view::View;
use crate::world::{Reason, World, stops};
use crate::{Error, card};
use print::Printer;
use reel::Reel;
use times::Times;

/// What somebody wants to have as a film. What it leaves open, the file decides.
#[derive(Debug, Clone, PartialEq)]
pub struct Order {
    pub scene: PathBuf,
    /// A file that ends in `.mp4`, or a folder for numbered pictures.
    pub film: PathBuf,
    /// Its path in the file.
    pub camera: Option<String>,
    pub size: Option<UVec2>,
    pub first_frame: Option<f64>,
    pub last_frame: Option<f64>,
    pub pictures_a_second: Option<f64>,
    /// Which part of the time between two pictures the shutter is open.
    pub shutter: Option<f64>,
    /// How many paths of light go through each pixel.
    pub samples: u32,
    /// In stops, on top of what the camera does.
    pub exposure: Option<f32>,
}

/// What there is to tell while a film is made.
#[derive(Debug, Clone, PartialEq)]
pub enum News {
    /// The file has no light that could be shown, so the film has a plain one.
    OwnLight,
    /// The file has this, and the film does not show it.
    Missing(Reason),
    /// So many pictures are done, of so many.
    Done(u32, u32),
}

/// When a file asks for nothing else.
const SIZE: UVec2 = UVec2::new(1920, 1080);

/// The card loses work when any program makes the system restart it. When that happens more often
/// to the same picture, there is another reason.
const MOST_LOSSES: u32 = 3;

/// Makes the film. That takes seconds for each picture.
pub fn make(order: &Order, tell: &mut dyn FnMut(News)) -> Result<(), Error> {
    let (_, device, queue) = card::open(&card::instance(), None)?;
    let mut studio = Studio::open(order, &device, &queue)?;
    // Before the first picture, because this may find that nothing can be written there.
    let mut reel = Reel::open(&order.film, studio.size, studio.times.pictures_a_second)?;
    if studio.world.has_own_light() {
        tell(News::OwnLight);
    }
    studio
        .new_missing()
        .into_iter()
        .for_each(|reason| tell(News::Missing(reason)));
    let count = studio.times.count;
    for number in 0..count {
        reel.add(&studio.picture(number)?)?;
        // Some things are only there for a while.
        studio
            .new_missing()
            .into_iter()
            .for_each(|reason| tell(News::Missing(reason)));
        tell(News::Done(number + 1, count));
    }
    reel.finish()
}

/// All that makes pictures of a scene.
struct Studio {
    renderer: Renderer,
    cleaner: Cleaner,
    printer: Printer,
    world: World,
    view: Looks,
    times: Times,
    size: UVec2,
    samples: u32,
    /// Unknown until a picture shows how bright everything is. Some films begin in the dark.
    exposure: Option<f32>,
    /// What somebody already knows to be missing, and where.
    told: HashSet<(String, String)>,
}

/// From where the film sees the scene.
enum Looks {
    /// Through the camera with this path in the file, wherever that goes.
    Through(String),
    From(View),
}

impl Studio {
    fn open(order: &Order, device: &wgpu::Device, queue: &wgpu::Queue) -> Result<Self, Error> {
        let renderer = Renderer::new(device, queue, RaySearch::Software)?;
        let cleaner = Cleaner::new(device, queue, &CleanPicture::intel())?;
        let mut world = World::open(&order.scene, &renderer)?;
        let camera = match &order.camera {
            Some(path) => Some(world.camera(path).ok_or_else(|| {
                Error::NoCamera {
                    path: path.clone(),
                    others: world
                        .cameras()
                        .iter()
                        .map(|other| other.path.clone())
                        .collect(),
                }
            })?),
            None => world.first_camera(),
        };
        // Who sets the exposure of a camera knows how bright the picture should be.
        let is_set = camera.is_some_and(|camera| stops(camera) != 0.0);
        let times = Times::new(order, world.time(), camera.map(|camera| camera.shutter))?;
        let view = match camera.map(|camera| camera.path.clone()) {
            Some(path) => Looks::Through(path),
            None => Looks::From(View::of_everything(everything(&mut world, &times)?)),
        };
        Ok(Self {
            printer: Printer::new(device, queue),
            size: order.size.or(world.picture_size()).unwrap_or(SIZE),
            exposure: order.exposure.or(is_set.then_some(0.0)),
            samples: order.samples,
            told: HashSet::new(),
            renderer,
            cleaner,
            world,
            view,
            times,
        })
    }

    /// What the film does not show at this moment, unless it was already told.
    fn new_missing(&mut self) -> Vec<Reason> {
        self.world.look_again();
        let mut new = Vec::new();
        for Reason { what, paths } in self.world.missing() {
            let is_new = |path: &&String| self.told.insert((what.clone(), (*path).clone()));
            let paths: Vec<_> = paths.iter().filter(is_new).cloned().collect();
            // It does show what moves while the shutter is open.
            if !paths.is_empty() && what != n3_hydra::Camera::SHARP {
                let what = what.clone();
                new.push(Reason { what, paths });
            }
        }
        new
    }

    /// One picture of the film, ready for a screen: red, green, blue and nothing for every pixel.
    fn picture(&mut self, number: u32) -> Result<Vec<u8>, Error> {
        let mut losses = 0;
        loop {
            match self.try_to_draw(number) {
                Err(Error::Draw(n3_render::Error::LostWork)) if losses < MOST_LOSSES => losses += 1,
                done => return done,
            }
        }
    }

    fn try_to_draw(&mut self, number: u32) -> Result<Vec<u8>, Error> {
        let (camera, stops) = self.go_to(self.times.of(number))?;
        let mut picture = self.renderer.new_picture(self.size, camera)?;
        picture.set_guides(Guides::Still)?;
        // Each path of light gets a moment of its own.
        for moment in self.times.moments(number, self.samples) {
            let (camera, _) = self.go_to(moment)?;
            let scene = &mut self.world.scene;
            self.renderer.expose(scene, &mut picture, camera, 1)?;
        }
        if self.exposure.is_none() {
            self.exposure = fitting(&picture)?;
        }
        let stops = stops + self.exposure.unwrap_or(0.0);
        let clean = self.cleaner.clean(&mut self.renderer, &picture)?;
        Ok(self.printer.print(&clean, stops)?)
    }

    /// Shows everything as it is at this frame. What it gives back is the camera there, and that
    /// one's own exposure.
    fn go_to(&mut self, frame: f64) -> Result<(Camera, f32), Error> {
        self.world.show_frame(frame);
        self.world.follow()?;
        Ok(match &self.view {
            Looks::Through(path) => {
                let camera = self.world.camera(path).ok_or_else(|| Error::NoPicture {
                    camera: path.clone(),
                    frame,
                })?;
                (camera.for_renderer().for_picture(self.size), stops(camera))
            }
            Looks::From(view) => (view.camera(self.size), 0.0),
        })
    }
}

/// The exposure that a window would choose for the same picture. `None` when all of it is black.
fn fitting(picture: &Picture) -> Result<Option<f32>, Error> {
    let seen = picture.read_first_hits()?;
    Ok(fitting_exposure(
        &picture.read_color()?,
        &seen,
        picture.size(),
    ))
}

/// The box around everything there is while the film goes on.
fn everything(world: &mut World, times: &Times) -> Result<Bounds, Error> {
    // Enough to see where things go. Between two of these they do not go far.
    const LOOKS: u32 = 32;
    let mut all: Option<Bounds> = None;
    for look in 0..=LOOKS {
        world.show_frame(times.of(look * (times.count - 1) / LOOKS));
        world.follow()?;
        let bounds = world.scene.bounds().into_iter();
        all = bounds.chain(all).reduce(Bounds::and);
    }
    all.ok_or(Error::NothingToSee)
}
