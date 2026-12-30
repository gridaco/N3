//! Commands shared by the menu, compass, keyboard and view pie.

mod compass;
mod keys;
mod pie;

use egui::{Button, Frame, Layout, Rect, Sense, Ui, UiBuilder, pos2, vec2};
use glam::{DVec2, dvec2};
use n3_render::{Bounds, Shading};

use super::{App, TURN};
use crate::view::{Axis, Return};

pub(super) use keys::Keys;

#[derive(Debug, Clone, Copy, PartialEq)]
enum Action {
    Shade(Shading),
    Align(Axis),
    Return,
    Projection,
    Perspective,
    Step(DVec2),
    FrameAll,
    Selection,
    ShowAll,
}

impl App {
    fn selected_bounds(&self) -> Option<Bounds> {
        if let Some(mesh) = &self.vertices {
            return mesh.span;
        }
        self.selected
            .as_ref()?
            .spans
            .iter()
            .copied()
            .reduce(Bounds::and)
    }

    pub(super) fn detach(&mut self) {
        self.view.see_everything();
        self.camera = None;
        self.needs_distance = false;
    }

    fn choose_view(&mut self, action: Action) {
        let now = self.context.input(|input| input.time);
        let size = self.size();
        if size.min_element() == 0 || self.world.is_none() {
            return;
        }
        match action {
            Action::Shade(mode) => {
                self.display.shading = mode;
                return;
            }
            Action::Align(axis) => self.nav.align(&mut self.view, axis, now),
            Action::Return => {
                if self.nav.plane.is_none() {
                    return;
                }
                self.nav.free(&mut self.view, now);
            }
            Action::Projection => self.nav.projection(&mut self.view),
            Action::Perspective => self.nav.perspective(&mut self.view, now),
            Action::Step(by) => {
                self.nav.interrupt();
                self.view.turn(by * 15_f64.to_radians());
            }
            Action::FrameAll | Action::ShowAll | Action::Selection => {
                let bounds = if action == Action::Selection {
                    self.selected_bounds()
                } else {
                    self.fitting_bounds()
                };
                let Some(bounds) = bounds else { return };
                if action == Action::FrameAll {
                    self.nav.reset_angle(&mut self.view);
                } else {
                    self.nav.finish(&mut self.view);
                }
                if action == Action::Selection && bounds.low == bounds.high {
                    self.view.focus(bounds.low);
                } else {
                    self.view.show(bounds, size);
                }
            }
        }
        self.detach();
        if self.view.parallel()
            && let Some(all) = self.world.as_ref().and_then(|w| w.scene.bounds())
        {
            // Framing a small object must not put the eye inside its neighbour.
            self.view
                .clear(all.center().distance(self.view.center()) + all.radius());
        }
    }

    fn planar_toggle(&self) -> Action {
        if self.nav.plane.is_some() {
            Action::Return
        } else {
            Action::Align(Axis::nearest(&self.view))
        }
    }

    fn view_choices(&mut self, ui: &mut Ui) {
        let projection = if self.view.parallel() {
            "Perspective projection"
        } else {
            "Orthographic projection"
        };
        let toggle = if self.nav.plane.is_some() {
            "Return to 3D"
        } else {
            "Align to 2D"
        };
        let mut action = None;
        let mut row = |ui: &mut Ui, name: &str, hint: &str, choice: Action| {
            let enabled = choice != Action::Selection || self.selected_bounds().is_some();
            if ui
                .add_enabled(enabled, Button::new(name).shortcut_text(hint))
                .clicked()
            {
                action = Some(choice);
                ui.close();
            }
        };
        ui.set_min_width(204.0);
        row(ui, "Frame selection", "⇧2", Action::Selection);
        row(ui, "Frame all", "⇧1", Action::FrameAll);
        row(ui, "Show all", "", Action::ShowAll);
        ui.separator();
        row(ui, toggle, ".", self.planar_toggle());
        row(ui, projection, "0", Action::Projection);
        ui.menu_button("Viewpoints", |ui| {
            ui.set_min_width(154.);
            row(ui, "Perspective", "1", Action::Perspective);
            for (axis, key) in Axis::ALL.into_iter().zip(["2", "3", "4", "5", "6", "7"]) {
                row(ui, axis.name(), key, Action::Align(axis));
            }
            ui.separator();
            for (label, key, by) in [
                ("Orbit left", "Pad 4", -DVec2::X),
                ("Orbit right", "Pad 6", DVec2::X),
                ("Orbit down", "Pad 2", DVec2::Y),
                ("Orbit up", "Pad 8", -DVec2::Y),
            ] {
                row(ui, label, key, Action::Step(by));
            }
        });
        if let Some(action) = action {
            self.choose_view(action);
        }
        ui.separator();
        let local = if self.local.is_some() {
            "Exit Local View"
        } else {
            "Local View"
        };
        if ui
            .add_enabled(
                self.local.is_some() || self.vertices.is_some() || self.selected_bounds().is_some(),
                Button::new(local).shortcut_text("/"),
            )
            .clicked()
        {
            self.local_view();
            ui.close();
        }
        ui.checkbox(&mut self.hands.box_tool, "Box select");
        if ui
            .add(egui::Button::selectable(self.xray, "X-ray").shortcut_text("⌥Z"))
            .clicked()
        {
            self.xray = !self.xray;
            ui.close();
        }
        ui.menu_button("Display", |ui| self.display_choices(ui));
        self.rulers.menu(ui);
        ui.menu_button("Navigation", |ui| {
            ui.set_min_width(206.);
            ui.weak("Return to 3D");
            for (option, label) in [
                (Return::Both, "Previous angle + perspective"),
                (Return::Angle, "Previous angle"),
                (Return::Perspective, "Perspective only"),
            ] {
                ui.radio_value(&mut self.nav.restore, option, label);
            }
            ui.separator();
            ui.horizontal(|ui| {
                ui.label("Transition");
                ui.add(
                    egui::DragValue::new(&mut self.nav.duration_ms)
                        .range(0..=1000)
                        .suffix(" ms"),
                );
                if ui.small_button("Instant").clicked() {
                    self.nav.duration_ms = 0;
                }
            });
            ui.checkbox(&mut self.hands.scroll_zooms, "Two fingers zoom in 3D");
        });
        ui.separator();
        self.workspace_choices(ui);
    }

    pub(super) fn navigation(&mut self, ui: &mut Ui, picture: &egui::Response) {
        let rect = self.rulers(ui, picture.rect);
        if rect.width() < 150. || rect.height() < 110. {
            return;
        }
        let at = rect.min + vec2(10., 10.);
        let mut left = ui.new_child(
            UiBuilder::new()
                .id_salt("view bar")
                .max_rect(Rect::from_min_size(at, vec2(rect.width() - 120., 26.)))
                .layout(Layout::left_to_right(egui::Align::Center)),
        );
        Frame::popup(left.style())
            .inner_margin(3)
            .show(&mut left, |ui| {
                ui.spacing_mut().item_spacing.x = 3.;
                ui.menu_button("View", |ui| self.view_choices(ui));
                if rect.width() > 270. {
                    ui.toggle_value(&mut self.hands.box_tool, "Box")
                        .on_hover_text(
                            "Drag a box to select · Shift adds · Option or right-drag orbits",
                        );
                }
                if rect.width() > 435. {
                    ui.menu_button(self.display.name(), |ui| self.display_choices(ui))
                        .response
                        .on_hover_text("Display modes and overlays  Z");
                }
                if self.local.is_some()
                    && rect.width() > 315.
                    && ui
                        .button("Exit Local")
                        .on_hover_text("Restore the full picture  /")
                        .clicked()
                {
                    self.local_view();
                }
                if rect.width() > 365. && self.local.is_none() {
                    let name = self.nav.plane.map_or("Free", Axis::name);
                    if self.camera.is_none() {
                        ui.weak(name);
                        ui.add_space(5.);
                    }
                }
            });
        if let Some(wires) = &self.display.wires
            && let Some((label, details)) = wires.status()
        {
            let position = rect.left_bottom() + vec2(10., -38.);
            let mut info = ui.new_child(
                UiBuilder::new()
                    .id_salt("edge status")
                    .max_rect(Rect::from_min_size(position, vec2(rect.width() - 20., 32.)))
                    .layout(Layout::left_to_right(egui::Align::Center)),
            );
            Frame::popup(info.style()).show(&mut info, |ui| {
                ui.add(egui::Label::new(label).truncate())
                    .on_hover_text(details);
            });
        }
        self.status(ui, rect);
        self.compass(ui, rect);
        picture.context_menu(|ui| self.view_choices(ui));
        self.paint_pie(ui);
    }
}
