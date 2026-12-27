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
const PLAY_BAR: f32 = 36.0;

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

    /// Below the picture: where the animation is. Files without one do not have it.
    pub(crate) fn play_bar(&mut self, ui: &mut Ui) {
        let Some(player) = &mut self.player else {
            return;
        };
        let now = ui.input(|input| input.time);
        player.go_on(now);
        let [first, last] = player.ends();
        // Some files count in seconds.
        let decimals = if player.has_whole_frames() { 0 } else { 2 };
        let bar = Panel::bottom("play bar")
            .exact_size(PLAY_BAR)
            .resizable(false);
        bar.show(ui, |ui| {
            ui.horizontal_centered(|ui| {
                let is_playing = player.is_playing();
                // Both words have the same room, or everything beside them would jump.
                let size = vec2(56.0, ui.spacing().interact_size.y);
                let button = Button::new(if is_playing { "Pause" } else { "Play" });
                if ui.add_sized(size, button).clicked() {
                    if is_playing {
                        player.pause();
                    } else {
                        player.play(now);
                    }
                }
                let of = format!("of {last:.decimals$}");
                let of = Label::new(RichText::new(of).weak()).selectable(false);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.add(of);
                    ui.spacing_mut().slider_width = ui.available_width()
                        - ui.spacing().interact_size.x
                        - 2.0 * ui.spacing().item_spacing.x;
                    let mut frame = player.frame();
                    let slider = Slider::new(&mut frame, first..=last)
                        // Otherwise it would round what is shown, and call that the work of a hand.
                        .clamping(SliderClamping::Edits)
                        .fixed_decimals(decimals)
                        .smart_aim(false);
                    let slider = ui.add(slider);
                    if slider.changed() {
                        player.show(frame);
                    }
                    player.hold(slider.dragged());
                    let speed = player.pictures_a_second();
                    slider.on_hover_text(format!("The file wants {speed} pictures a second."));
                });
            });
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
        if let Some(folder) = &self.samples {
            let choice = ui.horizontal(|ui| {
                let mut choice = None;
                for (name, file) in crate::bundle::SCENES {
                    if ui.button(name).clicked() {
                        choice = Some(folder.join(file));
                    }
                }
                choice
            });
            if let Some(path) = choice.inner {
                self.open(&path);
            }
        }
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
        let cameras = world.cameras();
        let shown = self.camera.as_deref().map_or("Free", last_part);
        let (mut chosen, mut wants_all) = (None, false);
        ui.horizontal(|ui| {
            let list = ComboBox::from_id_salt("camera").selected_text(shown);
            ui.add_enabled_ui(!cameras.is_empty(), |ui| {
                list.width(140.0).show_ui(ui, |ui| {
                    for path in cameras.iter().map(|camera| &camera.path) {
                        let is_shown = self.camera.as_ref() == Some(path);
                        let entry = ui.selectable_label(is_shown, last_part(path));
                        if entry.on_hover_text(path).clicked() {
                            chosen = Some(path.clone());
                        }
                    }
                });
            });
            wants_all = ui.button("Show all").clicked();
        });
        if wants_all {
            self.show_everything();
        }
        if let Some(path) = chosen {
            self.look_through(&path);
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
        if self.world.as_ref().is_some_and(World::has_own_light) {
            ui.weak("There is no light to show, so this one is ours.");
        }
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
                    self.redo();
                }
                let undo = ui.add_enabled(self.moves.can_undo(), Button::new("Undo"));
                if undo.on_hover_text("⌘Z").clicked() {
                    self.undo();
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
        let size = vec2(ui.available_width(), ui.spacing().interact_size.y);
        // One below the other. Beside each other, long numbers would make the panel wider.
        for (axis, name) in ["X", "Y", "Z"].into_iter().enumerate() {
            let mut to = place;
            let field = DragValue::new(&mut to.translation[axis])
                .prefix(format!("{name} "))
                .suffix(" m")
                .speed(step)
                .fixed_decimals(decimals)
                .update_while_editing(false);
            let field = ui.add_sized(size, field);
            let shown = round_to_decimals(place.translation[axis], decimals);
            let Some(world) = &mut self.world else { return };
            let stage = world.stage();
            if field.drag_started() {
                self.moves.begin(stage, path, place);
            }
            if field.dragged() && field.changed() {
                self.moves.put(stage, to);
            } else if field.changed() && to.translation[axis] != shown {
                // Typed. It arrives when the keys may already belong to another field, so it
                // is a move by itself. Who only looks into a field leaves behind what it
                // shows.
                self.moves.begin(stage, path, place);
                self.moves.put(stage, to);
                self.moves.finish(stage);
            }
            if field.drag_stopped() {
                self.moves.finish(stage);
            }
            field.on_hover_text("In meters. Y points up.");
        }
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
                ui.label(&reason.what);
                let few = reason.paths.iter().take(30).map(String::as_str);
                ui.add(Label::new(RichText::new(reason.place()).small().weak()).truncate())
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
