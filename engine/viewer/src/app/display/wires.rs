//! Source edges for the camera's scope. Keep the work bounded even when
//! the file places a single prototype a million times.

use std::collections::BTreeMap;
use std::time::{Duration, Instant};

use glam::DAffine3;
use n3_render::{Inspection, InspectionStyle, Picture, Renderer, Seen};

use super::World;

// Each distinct placement needs a projection and a draw. Bound both the
// number of submissions and the additional projected vertex storage. Large
// groups can be narrowed with Local View without changing the scene.
const PARTS: usize = 512;
const POINTS: usize = 2_000_000;

#[derive(Debug, Default)]
pub(in crate::app) struct Wires {
    remaining: BTreeMap<String, DAffine3>,
    ready: Vec<(String, DAffine3, Inspection)>,
    points: usize,
    skipped: usize,
    reason: Option<String>,
    pub paused: bool,
    pub frame: Option<f64>,
}

impl Wires {
    pub(super) fn new(world: &World, picture: &Picture, moving: bool) -> Self {
        let mut wires = Self {
            frame: world.frame(),
            ..Default::default()
        };
        if moving {
            wires.paused = true;
            return wires;
        }
        let parts: Vec<_> = picture
            .camera_objects(&world.scene)
            .take(PARTS + 1)
            .collect();
        if parts.len() > PARTS {
            wires.reason = Some(format!(
                "Over {PARTS} parts. Use Local View or inspect a mesh to see its edges."
            ));
            return wires;
        }
        for id in parts {
            let Some(path) = world.surface(Seen::Object(id)) else {
                wires.skip("No source path for a displayed object.".into());
                continue;
            };
            if let Some(object) = world.scene.object(id) {
                wires.remaining.insert(path, object.to_world);
            }
        }
        wires
    }

    pub(super) fn pending(&self) -> bool {
        !self.remaining.is_empty()
    }

    fn skip(&mut self, why: String) {
        self.skipped += 1;
        self.reason.get_or_insert(why);
    }

    pub fn count(&self) -> usize {
        self.ready.len()
    }

    pub fn status(&self) -> Option<(String, String)> {
        if self.paused {
            let message = "Pause to see polygon edges".to_string();
            return Some((message.clone(), message));
        }
        if self.pending() {
            let message = format!("Loading edges · {} left", self.remaining.len());
            return Some((message.clone(), message));
        }
        self.reason.as_ref().map(|reason| {
            let summary = match self.skipped {
                0 => "Edges limited · use Local View".to_owned(),
                1 => "1 surface without edges".to_owned(),
                n => format!("{n} surfaces without edges"),
            };
            (summary, reason.clone())
        })
    }

    pub(super) fn advance(&mut self, world: &World, renderer: &mut Renderer, picture: &Picture) {
        let start = Instant::now();
        while let Some((path, transform)) = self.remaining.pop_first() {
            match world.stage().source_mesh(&path) {
                Err(e) => self.skip(e.to_string()),
                Ok(source) => {
                    if self.points + source.points.len() > POINTS {
                        self.skipped += self.remaining.len() + 1;
                        self.remaining.clear();
                        self.reason = Some(format!(
                            "Source meshes exceed {POINTS} points together. Use Local View for the remaining surfaces."
                        ));
                        break;
                    }
                    match renderer.inspect_mesh(&source.points, &source.faces) {
                        Ok(surface) => {
                            self.points += source.points.len();
                            self.ready.push((path, transform, surface));
                        }
                        Err(e) => self.skip(format!("{path} · {e}")),
                    }
                }
            }
            // Let egui and the renderer progress between large meshes.
            if start.elapsed() >= Duration::from_millis(4) {
                break;
            }
        }
        self.ready.retain_mut(|(path, transform, mesh)| {
            if let Err(err) = mesh.project(picture, *transform) {
                self.skipped += 1;
                self.reason.get_or_insert_with(|| format!("{path} · {err}"));
                return false;
            }
            true
        });
    }

    pub(super) fn paint(
        &self,
        picture: &Picture,
        style: InspectionStyle,
        active: Option<&str>,
        pass: &mut wgpu::RenderPass,
    ) {
        for (path, _, surface) in &self.ready {
            if Some(path.as_str()) != active {
                surface.paint(picture, style, pass);
            }
        }
    }
}
