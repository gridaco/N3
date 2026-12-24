//! Draws a view with our own renderer. The USD file goes through Hydra.

use std::time::Instant;

use glam::UVec2;
use n3_hydra::{Missing, Stage};
use n3_render::{Needs, RaySearch, Renderer};

use crate::{Note, OurError, Picture, View};

/// Our renderer, on the graphics card of this computer.
pub struct Ours {
    renderer: Renderer,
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
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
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
        })
    }

    pub fn draw(&mut self, view: &View) -> Result<OurDrawing, OurError> {
        let mut stage = Stage::open(&view.scene)?;
        stage.show_frame(view.frame);
        let read = stage.read()?;
        let camera = read.cameras.iter().find(|c| c.path == view.camera);
        let camera = camera.ok_or_else(|| format!("Hydra has no camera {}", view.camera))?;
        let mut scene = self.renderer.new_scene()?;
        let filled = read.fill(&mut scene)?;

        let size = UVec2::from(view.size);
        let seen = camera.for_renderer().for_picture(size);
        let mut picture = self.renderer.new_picture(size, seen)?;
        picture.set_bounces(view.bounces);
        let start = Instant::now();
        self.renderer
            .finish(&mut scene, &mut picture, view.samples)?;
        let seconds = start.elapsed().as_secs_f64();
        if picture.broken_samples() > 0 {
            return Err(format!("{} samples went wrong", picture.broken_samples()).into());
        }

        let colors = picture.read_color()?.into_iter();
        let exposed = colors.map(|color| (camera.exposure * color).to_array());
        Ok(OurDrawing {
            picture: Picture::new(view.size, exposed.collect())?,
            leaves_out: notes([read.missing, filled.missing].concat()),
            seconds,
        })
    }
}

/// One note for each reason.
fn notes(missing: Vec<Missing>) -> Vec<Note> {
    let mut notes: Vec<Note> = Vec::new();
    for Missing { path, what } in missing {
        match notes.iter_mut().find(|note| note.text == what) {
            Some(note) => note.paths.push(path),
            None => notes.push(Note {
                text: what,
                paths: vec![path],
            }),
        }
    }
    notes
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::*;

    fn view(file: &str, camera: &str, size: [u32; 2]) -> View {
        let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/usd");
        let mut view = View::made_up(size);
        view.scene = fixtures.join(file);
        view.camera = camera.into();
        view.samples = 16;
        view
    }

    /// All the way from the file to the numbers: a white ball under an even sky vanishes.
    #[test]
    fn the_white_ball_vanishes() {
        let view = view("n3/white-ball.usda", "/World/Camera", [64, 48]);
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
        let view = view("n3/white-ball.usda", "/World/Nobody", [8, 8]);
        let refused = Ours::open().unwrap().draw(&view).unwrap_err();
        assert!(refused.to_string().contains("/World/Nobody"), "{refused}");
    }

    #[test]
    fn what_is_missing_for_the_same_reason_shares_a_note() {
        let missing = [("/A", "No hair."), ("/B", "No fog."), ("/C", "No hair.")];
        let missing = missing.map(|(path, what)| Missing {
            path: path.into(),
            what: what.into(),
        });
        let notes = notes(missing.to_vec());
        assert_eq!(notes.len(), 2);
        assert_eq!((&*notes[0].text, notes[0].paths.len()), ("No hair.", 2));
        assert_eq!(notes[1].paths, ["/B"]);
    }
}
