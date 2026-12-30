//! The side of the window: what is open, how it is seen and what is missing.

use egui::{
    Align, Button, ComboBox, Label, Layout, Panel, ProgressBar, RichText, ScrollArea, Slider,
    SliderClamping, Ui, vec2,
};

use crate::app::{App, Problem};
use crate::canvas::{Canvas, ENOUGH};
use crate::inspector::Selected;
use crate::theme::{self, title};
use crate::world::World;

const WIDTH: f32 = 280.0;
const PLAY_BAR: f32 = 36.0;

const TREE_WIDTH: f32 = 240.0;

impl App {
    pub(crate) fn panel(&mut self, ui: &mut Ui) {
        // At the minimum window size the two sidebars share a column.
        let width = ui.available_width();
        let wide = self.world.is_some() && width >= 1000.0;
        if wide {
            Panel::left("stage")
                .default_size(TREE_WIDTH)
                .size_range(180.0..=(width * 0.32).min(480.))
                .resizable(true)
                .show(ui, |ui| {
                    ui.add_space(6.0);
                    self.file(ui);
                    ui.separator();
                    ui.horizontal(|ui| {
                        ui.label(title("Stage hierarchy"));
                        if let Some(world) = &self.world {
                            let count = world.scene.object_count();
                            let label = if count == 1 {
                                "1 object".to_owned()
                            } else {
                                format!("{count} objects")
                            };
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                ui.add(Label::new(RichText::new(label).weak().small()).truncate())
                                    .on_hover_text(
                                        "Render objects · counts copies and material parts separately, excludes lights",
                                    );
                            });
                        }
                    });
                    self.hierarchy(ui);
                });
        }
        // Preserve the user's two-column widths when the narrower layout
        // collapses the tree into an Inspector tab.
        let limit = (ui.available_width() - 280.).clamp(WIDTH, 480.);
        Panel::right(if wide { "panel" } else { "shared panel" })
            .default_size(WIDTH)
            .size_range(260.0..=limit)
            .resizable(true)
            .show(ui, |ui| {
                ui.add_space(6.0);
                if !wide {
                    self.file(ui);
                    if self.world.is_none() {
                        return;
                    }
                    ui.separator();
                    ui.horizontal(|ui| {
                        ui.selectable_value(&mut self.browsing, false, "Inspector");
                        ui.selectable_value(&mut self.browsing, true, "Stage");
                    });
                    if self.browsing {
                        self.hierarchy(ui);
                        return;
                    }
                }
                ScrollArea::vertical()
                    .id_salt(("inspector", self.selected.as_ref().map(Selected::prim_path)))
                    .show(ui, |ui| {
                        let report = self.world.as_ref().is_some_and(|w| !w.missing().is_empty());
                        if report {
                            self.missing(ui);
                            ui.separator();
                        }
                        self.camera_choice(ui);
                        ui.separator();
                        self.picture_settings(ui);
                        ui.separator();
                        if !report {
                            ui.weak("No rendering issues reported.");
                            ui.separator();
                        }
                        self.selection(ui);
                    });
            });
    }

    fn hierarchy(&mut self, ui: &mut Ui) {
        let Some(world) = &self.world else { return };
        if let Some(path) =
            self.tree
                .show(ui, world.stage(), self.selected.as_ref(), &mut self.hover)
        {
            self.choose_prim(Some(path), ui.input(|i| i.modifiers.shift), false);
        }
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
                    // Escape can make egui release the slider before the physical button.
                    let holding = slider.dragged()
                        || slider.is_pointer_button_down_on()
                        || (player.cancelled() && ui.input(|i| i.pointer.primary_down()));
                    if holding {
                        player.hold(true);
                    }
                    if slider.changed() && !player.cancelled() {
                        player.show(frame);
                    }
                    if !holding {
                        player.hold(false);
                    }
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
                list.width(168.0).truncate().show_ui(ui, |ui| {
                    for path in cameras.iter().map(|camera| &camera.path) {
                        let is_shown = self.camera.as_ref() == Some(path);
                        let entry =
                            ui.add(Button::selectable(is_shown, last_part(path)).truncate());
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
        } else if samples >= ENOUGH {
            "Finishing…".to_owned()
        } else {
            format!("{samples} of {ENOUGH} samples")
        };
        let progress = ProgressBar::new(samples as f32 / ENOUGH as f32)
            .desired_height(18.0)
            .fill(theme::DONE)
            .text(RichText::new(text).color(ui.visuals().text_color()));
        ui.add(progress)
            .on_hover_text("The more samples, the less noise.");
        self.render_settings(ui);
        match &self.export {
            Some(Ok(path)) => {
                ui.weak(format!("Saved {}", path.display()));
            }
            Some(Err(error)) => {
                ui.colored_label(ui.visuals().error_fg_color, error);
            }
            None => {}
        }
        if self.world.as_ref().is_some_and(World::has_own_light) {
            ui.weak("There is no light to show, so this one is ours.");
        }
        for problem in self.canvas.iter().flat_map(Canvas::problems) {
            ui.weak(problem);
        }
    }

    fn selection(&mut self, ui: &mut Ui) {
        ui.label(title("Prim"));
        let Some(selected) = &self.selected else {
            ui.weak("Select a prim in the stage or the picture.");
            return;
        };
        if selected.paths.len() > 1 {
            ui.weak(format!("{} selected · Active prim", selected.paths.len()));
        }
        ui.add(Label::new(&selected.path).wrap().selectable(true));
        if selected.path != selected.prim_path() {
            ui.weak("Point instance · values below describe its instancer.");
        }
        self.vertex_panel(ui);
        let Some(selected) = &self.selected else {
            return;
        };
        let info = match &selected.details {
            Ok(info) => info,
            Err(error) => {
                ui.colored_label(ui.visuals().error_fg_color, error.to_string());
                return;
            }
        };
        let prim = &info.prim;
        let kind = if prim.type_name.is_empty() {
            "Untyped"
        } else {
            &prim.type_name
        };
        let copy = if prim.instance {
            " · Instance"
        } else if prim.proxy {
            " · Instance proxy"
        } else {
            ""
        };
        let state = if prim.active { "Active" } else { "Inactive" };
        ui.weak(format!("{kind}{copy} · {state}"));
        if !info.visibility.is_empty() {
            let visibility = if info.visibility == "invisible" {
                "Hidden"
            } else {
                "Visible"
            };
            field(ui, "Visibility", visibility)
                .on_hover_text("Computed USD visibility at the current time.");
        }
        if !info.material.is_empty() {
            field(ui, "Material", &info.material)
                .on_hover_text(format!("{}\nBound by {}", info.material, info.binding));
        } else if !info.binding.is_empty() {
            field(ui, "Unresolved binding", &info.binding);
        }
        let prominent =
            |a: &&n3_hydra::Property| matches!(a.name.as_str(), "focalLength" | "inputs:intensity");
        for attr in info.properties.iter().filter(prominent) {
            property(ui, attr);
        }
        let camera = self
            .world
            .as_ref()
            .and_then(|world| world.camera(&prim.path));
        if camera.is_some() && ui.button("Look through camera").clicked() {
            let path = prim.path.clone();
            self.look_through(&path);
            return;
        }

        ui.separator();
        ui.label(title("World transform"));
        match &selected.transform {
            Ok(transform) => {
                let p = transform.translation;
                field(ui, "X", &format!("{:.4} m", p.x));
                field(ui, "Y", &format!("{:.4} m", p.y));
                field(ui, "Z", &format!("{:.4} m", p.z));
                ui.collapsing("Basis · Y up", |ui| {
                    for (axis, v) in ["X", "Y", "Z"]
                        .into_iter()
                        .zip(transform.matrix3.to_cols_array_2d())
                    {
                        let [x, y, z] = v;
                        field(ui, axis, &format!("{x:.4}, {y:.4}, {z:.4}"));
                    }
                });
            }
            Err(error) => {
                ui.weak(error.to_string());
            }
        }
        ui.separator();
        ui.label(title("USD properties"))
            .on_hover_text("Composed values in the file’s units at the current time.");
        if let Some(world) = &self.world {
            let (meters, up) = world.stage().units();
            ui.weak(format!("1 stage unit = {meters} m · {up} up"));
        }
        if info.properties.is_empty() {
            ui.weak("No authored properties.");
        }
        for attr in info.properties.iter().filter(|a| !prominent(a)) {
            property(ui, attr);
        }
    }

    /// Everything the picture does not show as the file has it.
    fn missing(&self, ui: &mut Ui) {
        let missing = self.world.as_ref().map_or(&[][..], World::missing);
        let places: usize = missing.iter().map(|reason| reason.paths.len()).sum();
        ui.label(title(&format!("Not shown ({places})")));
        ScrollArea::vertical()
            .id_salt("report")
            .max_height(155.0)
            .show(ui, |ui| {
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

fn property(ui: &mut Ui, attr: &n3_hydra::Property) {
    field(ui, &attr.name, &attr.value).on_hover_text(format!(
        "{} · {} · {}\n{}",
        attr.name, attr.type_name, attr.source, attr.value
    ));
}

/// Long identifiers must never take space from the picture.
fn field(ui: &mut Ui, name: &str, value: &str) -> egui::Response {
    // A pair of independently rounded columns can grow by one screen pixel.
    // Reserve the row once so revealing a long USD property never reframes the view.
    let size = vec2(
        ui.available_width(),
        ui.text_style_height(&egui::TextStyle::Body),
    );
    let (row, _) = ui.allocate_exact_size(size, egui::Sense::hover());
    let mut left = row;
    let mut right = row;
    left.max.x = row.center().x - 4.;
    right.min.x = row.center().x + 4.;
    let column = |rect, align| {
        egui::UiBuilder::new()
            .max_rect(rect)
            .layout(Layout::top_down(align))
    };
    let key = ui
        .new_child(column(left, Align::LEFT))
        .add(Label::new(RichText::new(name).weak()).truncate());
    let value = ui
        .new_child(column(right, Align::RIGHT))
        .add(Label::new(value).truncate().selectable(true));
    key.union(value)
}

/// `/Room/Lamp` is called `Lamp`.
fn last_part(path: &str) -> &str {
    path.rsplit('/').next().unwrap_or(path)
}
