//! A sharp export uses the open scene and camera. No window texture, overlays or temporary
//! USD stage are involved. Between samples the window can redraw or cancel.

use std::fs::File;
use std::io::Write;
use std::path::{Path, PathBuf};

use egui::{Button, ComboBox, Modal, ProgressBar, Ui};
use image::{ExtendedColorType, ImageEncoder, codecs::png::PngEncoder};
use n3_live::Cleaner;
use n3_render::{Guides, Picture};

use super::{App, Problem};
use crate::Error;
use crate::film::Printer;

#[derive(Debug)]
pub(super) struct Still {
    path: PathBuf,
    picture: Picture,
    exposure: f32,
    samples: u32,
}

impl App {
    fn output_size(&self) -> glam::UVec2 {
        if self.use_stage_size
            && let Some(size) = self.world.as_ref().and_then(|w| w.picture_size())
        {
            return size;
        }
        self.size()
    }

    pub(crate) fn render_settings(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            let button = ui.add_enabled(self.can_render(), Button::new("Render PNG…"));
            self.wants_still |= button
                .on_hover_text(
                    "Pause and let the picture load to render a sharp still without overlays.",
                )
                .clicked();
            let size = self.output_size();
            ui.weak(format!(
                "{} × {} · {} spp",
                size.x, size.y, self.still_samples
            ))
            .on_hover_text("Output in pixels and samples per pixel.");
        });
        ui.collapsing("Render settings", |ui| {
            ui.horizontal(|ui| {
                ui.label("Samples");
                ComboBox::from_id_salt("samples")
                    .selected_text(self.still_samples.to_string())
                    .show_ui(ui, |ui| {
                        for count in [16, 64, 256, 1024] {
                            ui.selectable_value(&mut self.still_samples, count, count.to_string());
                        }
                    });
            });
            if let Some(size) = self.world.as_ref().and_then(|w| w.picture_size()) {
                ui.checkbox(
                    &mut self.use_stage_size,
                    format!("Use stage size ({} × {})", size.x, size.y),
                )
                .on_hover_text("Fit the same camera to the stage’s render resolution.");
            } else {
                ui.weak("Using the view size. No render resolution in the stage.");
            }
        });
    }

    pub(crate) fn can_render(&self) -> bool {
        self.world.as_ref().is_some_and(|world| {
            let current = self.player.as_ref().map(|p| p.frame());
            world.frame() == current
                && self
                    .camera
                    .as_ref()
                    .is_none_or(|path| world.camera(path).is_some())
        }) && self.canvas.as_ref().is_some_and(|canvas| {
            canvas.size() == self.size()
                && canvas.shows(&self.view.camera(self.size()))
                && canvas.shows_samples(1)
        }) && self.opening.is_none()
            && !self.is_rendering()
            && !self.plays()
            && !self.nav.moving()
            && !matches!(self.problem, Some(Problem::Drawing(_)))
    }

    pub fn is_rendering(&self) -> bool {
        self.still.is_some()
    }

    pub fn render_still(&mut self, path: PathBuf) {
        self.export = None;
        match self.start_still(path) {
            Ok(still) => self.still = Some(still),
            Err(error) => self.export = Some(Err(error.to_string())),
        }
    }

    fn start_still(&self, path: PathBuf) -> Result<Still, Error> {
        if !self.can_render() {
            return Err(Error::file(
                &path,
                "wait for the current view to finish loading",
            ));
        }
        if !path
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("png"))
        {
            return Err(Error::file(&path, "choose a PNG file"));
        }
        if path.exists() {
            return Err(Error::file(&path, "choose a new file name"));
        }
        let size = self.output_size();
        let mut picture = self.renderer.new_picture(size, self.view.camera(size))?;
        picture.set_guides(Guides::Still)?;
        Ok(Still {
            path,
            picture,
            exposure: self.look(1.0).exposure,
            samples: self.still_samples,
        })
    }

    pub(super) fn render_progress(&mut self, ui: &Ui) {
        let Some(still) = &self.still else { return };
        let done = still.picture.samples();
        let samples = still.samples;
        let modal = Modal::new(egui::Id::unique("render")).show(ui.ctx(), |ui| {
            ui.set_width(260.0);
            ui.label(crate::theme::title("Rendering PNG"));
            ui.add(
                ProgressBar::new(done as f32 / samples as f32)
                    .text(format!("{done} of {samples} samples")),
            );
            ui.button("Cancel").clicked()
        });
        if modal.inner
            || ui.input_mut(|input| input.consume_key(egui::Modifiers::NONE, egui::Key::Escape))
        {
            self.still = None;
        }
    }

    pub(super) fn render_next(&mut self) {
        let Some(mut still) = self.still.take() else {
            return;
        };
        match self.finish_sample(&mut still) {
            Ok(false) => self.still = Some(still),
            Ok(true) => self.export = Some(Ok(still.path)),
            Err(error) => self.export = Some(Err(error.to_string())),
        }
    }

    fn finish_sample(&mut self, still: &mut Still) -> Result<bool, Error> {
        let world = self.world.as_mut().ok_or(Error::NothingToSee)?;
        let picture = &mut still.picture;
        let next = picture.samples() + 1;
        self.renderer.finish(&mut world.scene, picture, next)?;
        if picture.samples() < still.samples {
            return Ok(false);
        }
        if picture.is_provisional() || picture.broken_samples() != 0 {
            return Err(Error::file(&still.path, "the picture is incomplete"));
        }
        let mut cleaner = Cleaner::new(&self.device, &self.queue, &crate::bundle::intel())?;
        let clean = cleaner.clean(&mut self.renderer, picture)?;
        let printer = Printer::new(&self.device, &self.queue);
        let pixels = printer.print(&clean, still.exposure)?;
        save(&still.path, picture.size(), &pixels)?;
        Ok(true)
    }
}

fn save(path: &Path, size: glam::UVec2, pixels: &[u8]) -> Result<(), Error> {
    let mut encoded = Vec::new();
    PngEncoder::new(&mut encoded)
        .write_image(pixels, size.x, size.y, ExtendedColorType::Rgba8)
        .map_err(|e| Error::file(path, e))?;
    // A new file only, even if the destination became a link during the render.
    let mut file = File::create_new(path).map_err(|e| Error::file(path, e))?;
    if let Err(error) = file.write_all(&encoded) {
        let _ = std::fs::remove_file(path);
        return Err(Error::file(path, error));
    }
    Ok(())
}
