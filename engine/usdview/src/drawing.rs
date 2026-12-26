use std::collections::HashSet;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::time::{Duration, Instant};

use cxx::UniquePtr;
use glam::{DAffine3, UVec2, Vec4, uvec2};
use n3_hydra::{HostFollower, HostScene, Purposes};
use n3_live::CleanPicture;
use n3_render::{Camera, Needs, Projection, RaySearch, Renderer, Scene, wgpu};

use crate::bridge::ffi::View;
use crate::handover::Handover;
use crate::view;

/// A Hydra scene, and the picture of it that is being made.
pub struct Drawing {
    device: wgpu::Device,
    queue: wgpu::Queue,
    renderer: Renderer,
    scene: Scene,
    follower: HostFollower,
    canvas: Option<Canvas>,
    /// What the picture shows, or will show soon.
    asked: Option<View>,
    /// Why there is no picture of that, and will not be one.
    why_nothing: Option<String>,
    /// How often the card has lost work without anything new to show for it.
    losses: u32,
    /// The scene has changed since somebody looked at what is missing.
    has_news: bool,
    told: HashSet<String>,
}

struct Canvas {
    picture: CleanPicture,
    handover: Handover,
    /// The host can copy what the picture shows now.
    is_handed_over: bool,
}

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("there is no graphics card that can do this: {0}")]
    NoCard(String),
    #[error(transparent)]
    Read(#[from] n3_hydra::Error),
    #[error(transparent)]
    Render(#[from] n3_render::Error),
    #[error("this is a mistake in N3: {0}")]
    Panic(String),
}

/// A host with new buffers has nothing to show in them. So this long the first picture may take.
const FIRST_PICTURE: Duration = Duration::from_millis(500);

/// The card loses work when any program makes the system restart it. That is no reason to give up,
/// unless it happens every time.
const MOST_LOSSES: u32 = 20;

/// Follows the scene from now on.
pub fn begin(scene: UniquePtr<HostScene>) -> Result<Box<Drawing>, Error> {
    guarded(|| open(scene))
}

/// The host goes on when we make a mistake. What we did until then has to be thrown away.
fn guarded<T>(work: impl FnOnce() -> Result<T, Error>) -> Result<T, Error> {
    catch_unwind(AssertUnwindSafe(work)).unwrap_or_else(|panic| {
        let text = panic.downcast_ref::<&str>().map(|text| text.to_string());
        let text = text.or_else(|| panic.downcast_ref::<String>().cloned());
        Err(Error::Panic(text.unwrap_or_default()))
    })
}

const SEARCH: RaySearch = RaySearch::Software;

/// We bring a device of our own, because the host's belongs to another library.
pub fn open_card() -> Result<(wgpu::Device, wgpu::Queue), Error> {
    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor {
        flags: Needs::flags(),
        ..wgpu::InstanceDescriptor::new_without_display_handle()
    });
    let adapter = pollster::block_on(instance.request_adapter(&Default::default()));
    let adapter = adapter.map_err(|error| Error::NoCard(error.to_string()))?;
    let needs = Needs::of(&adapter, SEARCH);
    let device = adapter.request_device(&wgpu::DeviceDescriptor {
        required_features: needs.features,
        required_limits: needs.limits,
        ..Default::default()
    });
    pollster::block_on(device).map_err(|error| Error::NoCard(error.to_string()))
}

fn open(scene: UniquePtr<HostScene>) -> Result<Box<Drawing>, Error> {
    let (device, queue) = open_card()?;
    let renderer = Renderer::new(&device, &queue, SEARCH)?;
    Ok(Box::new(Drawing {
        scene: renderer.new_scene()?,
        device,
        queue,
        renderer,
        follower: HostFollower::new(scene),
        canvas: None,
        asked: None,
        why_nothing: None,
        losses: 0,
        has_news: false,
        told: HashSet::new(),
    }))
}

impl Drawing {
    /// Goes on for a moment. False when the host has everything already. After an error, this has to
    /// be made again.
    pub fn draw(&mut self, view: &View) -> Result<bool, Error> {
        guarded(|| self.try_to_draw(view))
    }

    fn try_to_draw(&mut self, view: &View) -> Result<bool, Error> {
        let size = uvec2(view.width, view.height);
        let widest = self.device.limits().max_texture_dimension_2d;
        if size.min_element() == 0 || size.max_element() > widest {
            self.canvas = None;
            let UVec2 { x, y } = size;
            let why = format!("this graphics card cannot make a picture of {x} by {y} pixels");
            return Ok(self.show_nothing(view, why));
        }
        let is_new = self
            .canvas
            .as_ref()
            .is_none_or(|canvas| canvas.handover.size != size);
        if is_new {
            self.canvas = Some(self.new_canvas(size)?);
        }
        let started = Instant::now();
        loop {
            let is_there = match self.go_on(view) {
                Err(Error::Render(n3_render::Error::LostWork)) if self.losses < MOST_LOSSES => {
                    self.losses += 1;
                    false
                }
                other => other?,
            };
            if is_there {
                self.losses = 0;
            }
            let is_worth_it = is_new && self.why_nothing.is_none();
            if is_there || !is_worth_it || started.elapsed() > FIRST_PICTURE {
                return Ok(is_there);
            }
        }
    }

    fn new_canvas(&self, size: UVec2) -> Result<Canvas, Error> {
        let nowhere = Camera::centered(DAffine3::IDENTITY, Projection::Perspective, 1.0, 1.0);
        let live = self.renderer.new_live_picture(size, nowhere)?;
        let intel = CleanPicture::intel();
        Ok(Canvas {
            picture: CleanPicture::new(&self.device, &self.queue, live, &intel)?,
            handover: Handover::new(&self.device, &self.queue, size),
            is_handed_over: false,
        })
    }

    fn go_on(&mut self, view: &View) -> Result<bool, Error> {
        let Some(canvas) = &mut self.canvas else {
            return Ok(false);
        };
        let is_done = canvas.is_finished(view);
        let picture = &mut canvas.picture;
        let mut is_same = self.asked.as_ref() == Some(view);
        // In the middle of a picture, a change would throw away what is there of it.
        if picture.live().is_ready_for_changes() {
            self.follower.show(Purposes {
                render: view.shows_render,
                proxy: view.shows_proxy,
                guide: view.shows_guide,
            });
            let is_different = self.follower.update(&mut self.scene)?;
            self.has_news |= is_different;
            is_same &= !is_different;
        }
        if is_same && is_done {
            return Ok(false);
        }
        let mut cameras = self.follower.cameras().iter();
        let known = cameras.find(|camera| camera.path == view.camera);
        let Some(camera) = view.through(known) else {
            let why = "nothing can be seen through this camera".to_owned();
            return Ok(self.show_nothing(view, why));
        };
        let exposure = known.map_or(1.0, |camera| camera.exposure);
        self.asked = Some(view.clone());
        self.why_nothing = None;
        picture.show_noise(!view.removes_noise);
        picture.live_mut().set_camera(camera);
        let budget = picture.live().usual_budget(&self.scene);
        picture.advance(&mut self.renderer, &mut self.scene, budget)?;
        let background = Vec4::from(view.background);
        let handover = &mut canvas.handover;
        let depth = view::depth(&camera);
        canvas.is_handed_over =
            handover.take(&mut self.renderer, picture, background, exposure, depth);
        Ok(canvas.is_handed_over)
    }

    /// Until the host asks for something else. False when it knows that already.
    fn show_nothing(&mut self, view: &View, why: String) -> bool {
        self.asked = Some(view.clone());
        let is_new = self.why_nothing.as_ref() != Some(&why);
        self.has_news |= is_new;
        self.why_nothing = Some(why);
        is_new
    }

    /// False when there is nothing to see.
    pub fn copy_colors(&self, to: &mut [u8]) -> bool {
        let shown = self.shown();
        shown.is_some_and(|canvas| canvas.handover.copy_colors(to))
    }

    pub fn copy_depths(&self, to: &mut [u8]) -> bool {
        let shown = self.shown();
        shown.is_some_and(|canvas| canvas.handover.copy_depths(to))
    }

    fn shown(&self) -> Option<&Canvas> {
        self.canvas.as_ref().filter(|_| self.why_nothing.is_none())
    }

    pub fn samples(&self) -> u32 {
        let best = self
            .canvas
            .as_ref()
            .and_then(|canvas| canvas.picture.live().best());
        best.map_or(0, |picture| picture.samples())
    }

    /// Whether the picture that was asked for last has all its samples, or there is nothing to see.
    pub fn is_finished(&self) -> bool {
        let is_done = |canvas: &Canvas| {
            let asked = self.asked.as_ref();
            asked.is_some_and(|asked| canvas.is_finished(asked))
        };
        self.why_nothing.is_some() || self.canvas.as_ref().is_some_and(is_done)
    }

    /// What is not shown, or not as the scene has it, as far as nobody was told yet.
    pub fn news(&mut self) -> Vec<String> {
        if !std::mem::take(&mut self.has_news) {
            return Vec::new();
        }
        let canvas = self.canvas.iter();
        let noise = canvas.flat_map(|canvas| canvas.picture.problems());
        let missing = self.follower.missing().into_iter();
        let missing = missing.map(|missing| format!("{}: {}", missing.path, missing.what));
        let nothing = self.why_nothing.clone();
        let news: Vec<_> = missing.chain(noise).chain(nothing).collect();
        let is_new = |text: &String| self.told.insert(text.clone());
        news.into_iter().filter(is_new).collect()
    }
}

impl Canvas {
    /// Whether the host has the picture with all the samples that it wants.
    fn is_finished(&self, view: &View) -> bool {
        let has_all = if view.removes_noise {
            self.picture.is_finished(view.samples)
        } else {
            let full = self.picture.live().full();
            full.is_some_and(|full| full.samples() >= view.samples && !full.is_provisional())
        };
        has_all && self.is_handed_over
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mistakes_do_not_reach_the_host() {
        assert_eq!(guarded(|| Ok(7)).unwrap(), 7);
        let nothing: Vec<u32> = Vec::new();
        let said = guarded(|| Ok(nothing[0])).unwrap_err().to_string();
        assert!(said.contains("the len is 0 but the index is 0"), "{said}");
        let said = guarded::<()>(|| panic!("word for word")).unwrap_err();
        assert!(said.to_string().ends_with(": word for word"), "{said}");
    }
}
