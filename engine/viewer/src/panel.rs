//! The side of the window: what is open, how it is seen and what is missing.

use egui::emath::round_to_decimals;
use egui::{
    Align, Button, ComboBox, DragValue, Label, Layout, Panel, ProgressBar, RichText, ScrollArea,
    Slider, SliderClamping, Ui, vec2,
};

use crate::app::{App, Problem};
use crate::canvas::{Canvas, ENOUGH};
use crate::theme::{self, title};
use crate::world::World;

const WIDTH: f32 = 280.0;

/// Places are shown to the millimeter, or finer when a hand moves them in smaller steps.
const FEWEST_DECIMALS: usize = 3;

impl App {
    pub(crate) fn panel(&mut self, ui: &mut Ui) {
        let panel = Panel::right("panel").exact_size(WIDTH).resizable(false);
        panel.show(ui, |ui| {
            ui.add_space(6.0);
            self.file(ui);
            if self.world.is_some() {
                ui.separator();
                self.camera_choice(ui);
                ui.separator();
                self.picture_settings(ui);
                ui.separator();
                self.selection(ui);
                ui.separator();
                self.missing(ui);
            }
        });
    }

    fn file(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            let reading = self.opening().map(|name| format!("Reading {name}…"));
            let name = reading.or_else(|| self.world.as_ref().map(World::name));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                self.wants_file |= ui.button("Open…").clicked();
                ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                    ui.add(Label::new(title(name.as_deref().unwrap_or("N3"))).truncate());
                });
            });
        });
        match &self.problem {
            Some(Problem::Opening(reason)) => {
                ui.colored_label(ui.visuals().error_fg_color, reason);
            }
            Some(Problem::Drawing(reason)) => {
                ui.colored_label(ui.visuals().error_fg_color, reason);
                if ui.button("Try again").clicked() {
                    self.try_again();
                }
            }
            None => {}
        }
    }

    fn camera_choice(&mut self, ui: &mut Ui) {
        ui.label(title("Camera"));
        let Some(world) = &self.world else { return };
        let names: Vec<String> = world
            .cameras()
            .iter()
            .map(|camera| camera.path.clone())
            .collect();
        let shown = self.camera.and_then(|index| names.get(index));
        let shown = shown.map_or("Free", |path| last_part(path));
        let mut chosen = None;
        ui.horizontal(|ui| {
            let list = ComboBox::from_id_salt("camera").selected_text(shown);
            ui.add_enabled_ui(!names.is_empty(), |ui| {
                list.width(140.0).show_ui(ui, |ui| {
                    for (index, path) in names.iter().enumerate() {
                        let is_shown = self.camera == Some(index);
                        let entry = ui.selectable_label(is_shown, last_part(path));
                        if entry.on_hover_text(path).clicked() {
                            chosen = Some(index);
                        }
                    }
                });
            });
            if ui.button("Show all").clicked() {
                self.show_everything();
            }
        });
        if let Some(index) = chosen {
            self.look_through(index);
        }
    }

    fn picture_settings(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            ui.label(title("Picture"));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.checkbox(&mut self.shows_noise, "Show the noise")
                    .on_hover_text("The picture as it is before its noise is taken out.");
            });
        });
        ui.horizontal(|ui| {
            ui.label("Exposure");
            let slider = Slider::new(&mut self.exposure, -10.0..=10.0)
                // What fits a very bright scene may lie beyond the slider.
                .clamping(SliderClamping::Edits)
                .fixed_decimals(1)
                .smart_aim(false);
            ui.add(slider)
                .on_hover_text("In stops: one more is twice as bright.");
            let fit = ui.button("Fit");
            if fit
                .on_hover_text("Makes most of the scene neither dark nor blinding.")
                .clicked()
            {
                self.fit_exposure();
            }
        });
        let samples = self.canvas.as_ref().map_or(0, Canvas::samples);
        let text = if self.canvas.as_ref().is_some_and(Canvas::is_finished) {
            "Finished".to_owned()
        } else {
            format!("{samples} of {ENOUGH} samples")
        };
        let progress = ProgressBar::new(samples as f32 / ENOUGH as f32)
            .desired_height(18.0)
            .fill(theme::DONE)
            .text(RichText::new(text).color(ui.visuals().text_color()));
        ui.add(progress)
            .on_hover_text("The more samples, the less noise.");
        for problem in self.canvas.iter().flat_map(Canvas::problems) {
            ui.weak(problem);
        }
    }

    fn selection(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            ui.label(title("Selected"));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let redo = ui.add_enabled(self.moves.can_redo(), Button::new("Redo"));
                if redo.on_hover_text("⇧⌘Z").clicked() {
                    self.moves.redo();
                }
                let undo = ui.add_enabled(self.moves.can_undo(), Button::new("Undo"));
                if undo.on_hover_text("⌘Z").clicked() {
                    self.moves.undo();
                }
            });
        });
        let selected = self.selected.as_ref();
        if let Some(path) = selected.map(|selected| selected.path.clone()) {
            ui.label(last_part(&path)).on_hover_text(&path);
            self.position(ui, &path);
            if let Some(reason) = self.moves.refused(&path) {
                let color = ui.visuals().error_fg_color;
                ui.colored_label(color, stays(reason));
            }
        } else {
            ui.weak("Click something to select it.");
        }
    }

    /// Where something is, to drag or to type.
    fn position(&mut self, ui: &mut Ui, path: &str) {
        let place = match self.place_of(path) {
            Ok(place) => place,
            Err(reason) => {
                ui.weak(stays(&reason));
                return;
            }
        };
        let step = self.step();
        let decimals = FEWEST_DECIMALS.max((-step.log10()).round() as usize);
        ui.columns(3, |fields| {
            for (axis, (ui, name)) in fields.iter_mut().zip(["X", "Y", "Z"]).enumerate() {
                let mut to = place;
                let field = DragValue::new(&mut to.translation[axis])
                    .prefix(format!("{name} "))
                    .suffix(" m")
                    .speed(step)
                    .fixed_decimals(decimals)
                    .update_while_editing(false);
                let size = vec2(ui.available_width(), ui.spacing().interact_size.y);
                let field = ui.add_sized(size, field);
                let shown = round_to_decimals(place.translation[axis], decimals);
                if field.drag_started() {
                    self.moves.begin(path, place);
                }
                if field.dragged() && field.changed() {
                    self.moves.put(to);
                } else if field.changed() && to.translation[axis] != shown {
                    // Typed. It arrives when the keys may already belong to another field, so
                    // it is a move by itself. Who only looks into a field leaves behind what
                    // it shows.
                    self.moves.begin(path, place);
                    self.moves.put(to);
                    self.moves.finish();
                }
                if field.drag_stopped() {
                    self.moves.finish();
                }
                field.on_hover_text("In meters. Y points up.");
            }
        });
    }

    /// Everything the picture does not show as the file has it.
    fn missing(&self, ui: &mut Ui) {
        let missing = self.world.as_ref().map_or(&[][..], World::missing);
        if missing.is_empty() {
            ui.label(title("Not shown"));
            ui.weak("Everything in this file is shown.");
            return;
        }
        let places: usize = missing.iter().map(|reason| reason.paths.len()).sum();
        ui.label(title(&format!("Not shown ({places})")));
        ScrollArea::vertical().show(ui, |ui| {
            for reason in missing {
                let first = &reason.paths[0];
                let others = reason.paths.len() - 1;
                ui.label(&reason.what);
                let place = match others {
                    0 => first.clone(),
                    _ => format!("{first} and {others} more"),
                };
                let few = reason.paths.iter().take(30).map(String::as_str);
                ui.add(Label::new(RichText::new(place).small().weak()).truncate())
                    .on_hover_text(few.collect::<Vec<_>>().join("\n"));
                ui.add_space(4.0);
            }
        });
    }
}

/// Some reasons are whole sentences.
fn stays(reason: &str) -> String {
    format!("It cannot be moved: {}.", reason.trim_end_matches('.'))
}

/// `/Room/Lamp` is called `Lamp`.
fn last_part(path: &str) -> &str {
    path.rsplit('/').next().unwrap_or(path)
}
