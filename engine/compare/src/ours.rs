//! Draws a view with our own renderer. The USD file goes through Hydra.

use std::time::Instant;

use glam::UVec2;
use n3_hydra::{Follower, Missing, Stage};
use n3_render::{Camera, Needs, RaySearch, Renderer, Seen};

use crate::{Note, OurError, Picture, View};

/// Our renderer, on the graphics card of this computer.
pub struct Ours {
    pub(crate) device: wgpu::Device,
    pub(crate) queue: wgpu::Queue,
    pub(crate) renderer: Renderer,
}

/// Our picture of a view.
#[derive(Clone, Debug)]
pub struct OurDrawing {
    pub picture: Picture,
    /// What it does not show, or not as the scene has it.
    pub leaves_out: Vec<Note>,
    /// How long the graphics card took. Reading the scene does not count.
    pub seconds: f64,
}

impl Ours {
    pub fn open() -> Result<Self, OurError> {
        let search = RaySearch::default();
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor {
            flags: Needs::flags(),
            ..wgpu::InstanceDescriptor::new_without_display_handle()
        });
        let options = wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::HighPerformance,
            ..Default::default()
        };
        let adapter = pollster::block_on(instance.request_adapter(&options))?;
        let needs = Needs::of(&adapter, search);
        let (device, queue) =
            pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
                label: Some("comparison"),
                required_features: needs.features,
                required_limits: needs.limits,
                ..Default::default()
            }))?;
        Ok(Self {
            renderer: Renderer::new(&device, &queue, search)?,
            device,
            queue,
        })
    }

    pub fn draw(&mut self, view: &View) -> Result<OurDrawing, OurError> {
        let mut scene = OpenScene::new(self, view)?;
        let (picture, seconds) = self.finish(&mut scene, view)?;
        Ok(OurDrawing {
            picture: scene.exposed(&picture)?,
            leaves_out: scene.leaves_out(),
            seconds,
        })
    }

    /// Draws a scene as it is now, with all samples that the view asks for. Returns how many
    /// seconds that took, too.
    pub(crate) fn finish(
        &mut self,
        scene: &mut OpenScene,
        view: &View,
    ) -> Result<(n3_render::Picture, f64), OurError> {
        let size = UVec2::from(view.size);
        let mut picture = self.renderer.new_picture(size, scene.camera(size))?;
        picture.set_bounces(view.bounces);
        let seconds = patiently(|| {
            let start = Instant::now();
            self.renderer
                .finish(&mut scene.scene, &mut picture, view.samples)?;
            Ok::<_, n3_render::Error>(start.elapsed().as_secs_f64())
        })?;
        match picture.broken_samples() {
            0 => Ok((picture, seconds)),
            broken => Err(format!("{broken} samples went wrong").into()),
        }
    }
}

/// Asks again when the graphics card was restarted, which any program on the computer can
/// cause. When that happens too often, the cause may be this one, and it gives up.
pub(crate) fn patiently<T, E: Into<OurError>>(
    mut ask: impl FnMut() -> Result<T, E>,
) -> Result<T, OurError> {
    for _ in 0..3 {
        let error = match ask() {
            Ok(answer) => return Ok(answer),
            Err(error) => error.into(),
        };
        if !matches!(error.downcast_ref(), Some(n3_render::Error::LostWork)) {
            return Err(error);
        }
        eprintln!("{error}, so once more");
    }
    ask().map_err(Into::into)
}

/// An open scene at one of its frames, and the renderer's copy of it.
pub(crate) struct OpenScene {
    pub scene: n3_render::Scene,
    follower: Follower,
    /// The one of the view, as it is at this frame.
    camera: n3_hydra::Camera,
}

impl OpenScene {
    /// The scene of a view, at its frame.
    pub fn new(ours: &Ours, view: &View) -> Result<Self, OurError> {
        let mut stage = Stage::open(&view.scene)?;
        stage.show_frame(view.frame);
        let mut follower = Follower::new(stage);
        let mut scene = ours.renderer.new_scene()?;
        follower.update(&mut scene)?;
        Ok(Self {
            camera: camera(&follower, &view.camera)?,
            scene,
            follower,
        })
    }

    pub fn show_frame(&mut self, frame: f64) -> Result<(), OurError> {
        self.follower.stage().show_frame(frame);
        self.follower.update(&mut self.scene)?;
        self.camera = camera(&self.follower, &self.camera.path)?;
        Ok(())
    }

    /// The view's camera for a picture of this size.
    pub fn camera(&self, size: UVec2) -> Camera {
        self.camera.for_renderer().for_picture(size)
    }

    /// What the camera multiplies the light with.
    pub fn exposure(&self) -> f32 {
        self.camera.exposure
    }

    /// What a picture has, as the camera shows it.
    pub fn exposed(&self, picture: &n3_render::Picture) -> Result<Picture, OurError> {
        let colors = patiently(|| picture.read_color())?.into_iter();
        let exposed = colors.map(|color| (self.exposure() * color).to_array());
        Ok(Picture::new(picture.size().into(), exposed.collect())?)
    }

    /// The USD path of something in a picture of it.
    pub fn path(&self, seen: Seen) -> String {
        let path = self.follower.path(seen);
        path.expect("everything in the scene comes from the file")
    }

    pub fn leaves_out(&self) -> Vec<Note> {
        notes(&self.follower.missing())
    }
}

fn camera(follower: &Follower, path: &str) -> Result<n3_hydra::Camera, OurError> {
    let mut cameras = follower.cameras().iter();
    let camera = cameras.find(|camera| camera.path == path);
    Ok(camera
        .cloned()
        .ok_or_else(|| format!("Hydra has no camera {path}"))?)
}

/// One note for each reason.
fn notes<'a>(missing: impl IntoIterator<Item = &'a Missing>) -> Vec<Note> {
    let mut notes: Vec<Note> = Vec::new();
    for Missing { path, what } in missing {
        match notes.iter_mut().find(|note| note.text == *what) {
            Some(note) => note.paths.push(path.clone()),
            None => notes.push(Note {
                text: what.clone(),
                paths: vec![path.clone()],
            }),
        }
    }
    notes
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::*;

    const WHITE_BALL: &str = "../../fixtures/usd/n3/white-ball.usda";

    fn view(scene: &str, camera: &str, size: [u32; 2]) -> View {
        let mut view = View::made_up(size);
        view.scene = Path::new(env!("CARGO_MANIFEST_DIR")).join(scene);
        view.camera = camera.into();
        view.samples = 16;
        view
    }

    /// All the way from the file to the numbers: a white ball under an even sky vanishes.
    #[test]
    fn the_white_ball_vanishes() {
        let view = view(WHITE_BALL, "/World/Camera", [64, 48]);
        let drawing = Ours::open().unwrap().draw(&view).unwrap();
        assert_eq!(drawing.leaves_out, []);
        assert_eq!(drawing.picture.size(), [64, 48]);
        // The ball is shaded smooth but made of triangles. Now and then light would leave
        // it into one of them and is dropped, in Cycles as well. So a pixel may be darker,
        // but none is brighter, and all of them together hardly change.
        let values = drawing.picture.pixels().iter().flatten();
        assert!(values.clone().all(|value| *value < 0.5001));
        let light = values.clone().sum::<f32>() / values.count() as f32;
        assert!((light / 0.5 - 1.0).abs() < 1e-3, "{light}");
    }

    #[test]
    fn a_camera_that_is_not_there_is_named() {
        let view = view(WHITE_BALL, "/World/Nobody", [8, 8]);
        let refused = Ours::open().unwrap().draw(&view).unwrap_err();
        assert!(refused.to_string().contains("/World/Nobody"), "{refused}");
    }

    /// Such samples are not in the picture, so it could look right and be too dark.
    #[test]
    fn a_picture_with_broken_samples_is_refused() {
        let mut view = view("tests/corner.usda", "/Scene/Camera", [8, 4]);
        view.frame = 9.0;
        let refused = Ours::open().unwrap().draw(&view).unwrap_err();
        assert!(refused.to_string().contains("went wrong"), "{refused}");
    }

    #[test]
    fn what_is_missing_for_the_same_reason_shares_a_note() {
        let missing = [("/A", "No hair."), ("/B", "No fog."), ("/C", "No hair.")];
        let missing = missing.map(|(path, what)| Missing {
            path: path.into(),
            what: what.into(),
        });
        let notes = notes(&missing);
        assert_eq!(notes.len(), 2);
        assert_eq!((&*notes[0].text, notes[0].paths.len()), ("No hair.", 2));
        assert_eq!(notes[1].paths, ["/B"]);
    }
}
