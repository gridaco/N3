use egui::{Event, Key, Modifiers, Popup, RawInput, Ui};
use glam::DVec2;
use winit::keyboard::{KeyCode, PhysicalKey};

use super::pie::Pie;
use super::{Action, App, Axis};
use crate::app::selection::Pick;

/// egui folds both rows into the same keys. Record the original digit beside
/// the egui event, leaving the event itself untouched for text entry and menus.
#[derive(Debug, Clone, Copy)]
enum Number {
    Top(u8),
    Pad(u8),
}

#[derive(Debug, Default)]
pub(in crate::app) struct Keys {
    numbers: Vec<(usize, Number)>,
    strokes: Vec<Stroke>,
    period: bool,
    pub(super) pie: Option<Pie>,
}

#[derive(Debug)]
struct Stroke {
    key: Key,
    number: Option<Number>,
    held: Modifiers,
    pressed: bool,
}

impl App {
    pub fn remember_key(&mut self, index: usize, physical: PhysicalKey) {
        let PhysicalKey::Code(code) = physical else {
            return;
        };
        use KeyCode::*;
        let top = [
            Digit0, Digit1, Digit2, Digit3, Digit4, Digit5, Digit6, Digit7, Digit8, Digit9,
        ];
        let pad = [
            Numpad0, Numpad1, Numpad2, Numpad3, Numpad4, Numpad5, Numpad6, Numpad7, Numpad8,
            Numpad9,
        ];
        let n = if let Some(i) = top.iter().position(|&k| k == code) {
            Number::Top(i as u8)
        } else if let Some(i) = pad.iter().position(|&k| k == code) {
            Number::Pad(i as u8)
        } else {
            return;
        };
        self.keys.numbers.push((index, n));
    }

    pub(in crate::app) fn follow_keys(&mut self, ui: &Ui) {
        let strokes = std::mem::take(&mut self.keys.strokes);
        // Escape may already have surrendered the text field during this pass.
        if self.is_typing
            || ui.ctx().text_edit_focused()
            || Popup::is_any_open(ui.ctx())
            || !ui.input(|i| i.focused)
            || self.is_rendering()
            || self.opening.is_some()
        {
            self.keys.cancel();
            return;
        }
        if ui.input(|i| i.pointer.any_pressed()) {
            self.keys.cancel();
        }
        for Stroke {
            key,
            number,
            held,
            pressed,
        } in strokes
        {
            if pressed
                && held.command_only()
                && matches!(key, Key::Backslash | Key::IntlBackslash)
                && !self.hands.engaged()
                && self.keys.pie.is_none()
                && !ui.input(|i| i.pointer.any_down())
            {
                self.toggle_clean();
                continue;
            }
            if self.clean {
                continue;
            }
            if pressed && self.hands.boxing() && matches!(key, Key::Enter | Key::Escape) {
                if let Some(area) = self.hands.end_box()
                    && key == Key::Enter
                    && let Err(error) = self.pick(Pick::Box(area))
                {
                    self.drawing_failed(&error);
                }
                continue;
            }
            if key == Key::Escape && pressed {
                self.keys.period = false;
                if self.player.as_mut().is_some_and(|p| p.cancel_scrub()) {
                    continue;
                }
                if self.keys.pie.take().is_none() && held.is_none() && !self.hands.engaged() {
                    if let Some(mesh) = &mut self.vertices {
                        if mesh.selected.is_empty() {
                            self.toggle_vertices();
                        } else if let Err(e) = mesh.update(Vec::new(), None) {
                            self.drawing_failed(&e);
                        }
                    } else {
                        self.selected = None;
                        self.notice = None;
                    }
                }
                continue;
            }
            if let Some(pie) = self.keys.pie {
                if key == pie.key && !pressed {
                    self.keys.pie = None;
                    if let Some(action) = pie.choice(ui.ctx().pointer_hover_pos()) {
                        self.choose_view(action);
                    }
                }
                continue;
            }
            if self.hands.engaged() || ui.input(|i| i.pointer.any_down()) {
                self.keys.period = false;
                continue;
            }
            if key == Key::Period && number.is_none() {
                if pressed {
                    self.keys.period = held.is_none();
                } else if std::mem::take(&mut self.keys.period) && held.is_none() {
                    self.choose_view(self.planar_toggle());
                }
                continue;
            }
            if !pressed {
                continue;
            }
            self.keys.period = false;
            if key == Key::Enter && held.is_none() && !ui.memory(|m| m.focused().is_some()) {
                self.toggle_vertices();
            } else if key == Key::Z && held == Modifiers::ALT {
                self.xray = !self.xray;
            } else if key == Key::R && held.shift_only() {
                self.rulers.on = !self.rulers.on;
            } else if key == Key::Slash && held.is_none() {
                self.local_view();
            } else if self.viewport_focus
                && key == Key::Tab
                && (held.is_none() || held.shift_only())
            {
                ui.memory_mut(|m| m.move_focus(egui::FocusDirection::None));
                if let Err(e) = self.pick(Pick::Next { back: held.shift }) {
                    self.drawing_failed(&e);
                }
            } else if self.viewport_focus && key == Key::A && held.command_only() {
                if let Err(e) = self.pick(Pick::All) {
                    self.drawing_failed(&e);
                }
            } else if let Some(number) = number {
                if let Some(action) = number.action(held) {
                    self.choose_view(action);
                }
            } else if matches!(key, Key::Backtick | Key::Z)
                && held.is_none()
                && let Some(at) = ui.ctx().pointer_hover_pos()
                && self.viewport_rect().contains(at)
            {
                self.keys.pie = Some(Pie::new(at, ui.ctx().viewport_rect(), key));
            }
        }
    }

    pub(in crate::app) fn viewport_rect(&self) -> egui::Rect {
        let [x, y, w, h] = self
            .area
            .map(|v| v as f32 / self.context.pixels_per_point());
        egui::Rect::from_min_size(egui::pos2(x, y), egui::vec2(w, h))
    }
}

impl Keys {
    pub(in crate::app) fn showing_pie(&self) -> bool {
        self.pie.is_some()
    }
    pub(in crate::app) fn cancel(&mut self) {
        self.period = false;
        self.pie = None;
    }

    pub(in crate::app) fn begin(&mut self, input: &RawInput) {
        self.strokes.clear();
        if !input.focused
            || input
                .events
                .iter()
                .any(|e| matches!(e, Event::WindowFocused(false)))
        {
            self.numbers.clear();
            self.cancel();
            return;
        }
        for (index, event) in input.events.iter().enumerate() {
            let Event::Key {
                key,
                physical_key,
                pressed,
                repeat: false,
                modifiers,
            } = *event
            else {
                continue;
            };
            let native = self
                .numbers
                .iter()
                .find(|(i, _)| *i == index)
                .map(|(_, k)| *k);
            let number = native.or_else(|| {
                let digits = [
                    Key::Num0,
                    Key::Num1,
                    Key::Num2,
                    Key::Num3,
                    Key::Num4,
                    Key::Num5,
                    Key::Num6,
                    Key::Num7,
                    Key::Num8,
                    Key::Num9,
                ];
                digits
                    .iter()
                    .position(|&n| n == physical_key.unwrap_or(key))
                    .map(|n| Number::Top(n as u8))
            });
            self.strokes.push(Stroke {
                key,
                number,
                held: modifiers,
                pressed,
            });
        }
        // A drag may split the native event queue into several UI passes.
        self.numbers.retain_mut(|(index, _)| {
            if let Some(next) = index.checked_sub(input.events.len()) {
                *index = next;
                true
            } else {
                false
            }
        });
    }
}

impl Number {
    fn action(self, held: Modifiers) -> Option<Action> {
        use Number::{Pad, Top};
        if held.shift_only() {
            return match self {
                Top(1) => Some(Action::FrameAll),
                Top(2) => Some(Action::Selection),
                _ => None,
            };
        }
        if !held.is_none() {
            return None;
        }
        Some(match self {
            Top(0) | Pad(5) => Action::Projection,
            Top(1) | Pad(0) => Action::Perspective,
            Top(n @ 2..=7) => Action::Align(Axis::ALL[usize::from(n - 2)]),
            Pad(1) => Action::Align(Axis::Front),
            Pad(3) => Action::Align(Axis::Right),
            Pad(7) => Action::Align(Axis::Top),
            Pad(4) => Action::Step(-DVec2::X),
            Pad(6) => Action::Step(DVec2::X),
            Pad(2) => Action::Step(DVec2::Y),
            Pad(8) => Action::Step(-DVec2::Y),
            _ => return None,
        })
    }
}
