use std::f32::consts::{FRAC_PI_4, TAU};

use egui::{Align2, FontId, Key, Pos2, Vec2};

use super::*;

#[derive(Debug, Clone, Copy)]
pub(super) struct Pie {
    pub(super) key: Key,
    start: Pos2,
    center: Pos2,
}

const ITEMS: [Option<(&str, Action)>; 8] = [
    Some(("Right", Action::Align(Axis::Right))),
    Some(("Frame", Action::Selection)),
    Some(("Bottom", Action::Align(Axis::Bottom))),
    None,
    Some(("Left", Action::Align(Axis::Left))),
    Some(("Front", Action::Align(Axis::Front))),
    Some(("Top", Action::Align(Axis::Top))),
    Some(("Back", Action::Align(Axis::Back))),
];

const MODES: [Option<(&str, Action)>; 8] = [
    Some(("Solid", Action::Shade(Shading::Solid))),
    None,
    Some(("Rendered", Action::Shade(Shading::Rendered))),
    None,
    Some(("Wireframe", Action::Shade(Shading::Wireframe))),
    None,
    None,
    None,
];

impl Pie {
    fn entries(self) -> [Option<(&'static str, Action)>; 8] {
        if self.key == Key::Z { MODES } else { ITEMS }
    }

    pub(super) fn new(at: Pos2, window: Rect, key: Key) -> Self {
        let margin = (window.size() * 0.5).min(Vec2::splat(130.));
        Self {
            key,
            start: at,
            center: window.shrink2(margin).clamp(at),
        }
    }

    fn sector(self, at: Option<Pos2>) -> Option<usize> {
        let at = at?;
        let by = at - self.center;
        if at.distance(self.start) < 5. || by.length() < 23. {
            return None;
        }
        Some(((by.angle() + FRAC_PI_4 * 0.5).rem_euclid(TAU) / FRAC_PI_4) as usize % 8)
    }

    pub(super) fn choice(self, at: Option<Pos2>) -> Option<Action> {
        Some(self.entries()[self.sector(at)?]?.1)
    }
}

impl App {
    pub(super) fn paint_pie(&self, ui: &Ui) {
        let Some(pie) = self.keys.pie else { return };
        let paint = ui.ctx().layer_painter(egui::LayerId::new(
            egui::Order::Foreground,
            ui.scope_id().with("view pie"),
        ));
        let active = pie.sector(ui.ctx().pointer_hover_pos());
        let visuals = ui.visuals();
        let base = visuals.window_fill;
        paint.circle(
            pie.center,
            54.,
            base.gamma_multiply(0.93),
            visuals.window_stroke,
        );
        paint.text(
            pie.center,
            Align2::CENTER_CENTER,
            if pie.key == Key::Z { "Shading" } else { "View" },
            FontId::proportional(12.),
            visuals.text_color(),
        );
        for (index, entry) in pie.entries().into_iter().enumerate() {
            let Some((name, action)) = entry else {
                continue;
            };
            let enabled = action != Action::Selection || self.selected_bounds().is_some();
            let at = pie.center + Vec2::angled(index as f32 * FRAC_PI_4) * 89.;
            let color = if enabled {
                visuals.text_color()
            } else {
                visuals.weak_text_color()
            };
            let fill = if enabled && active == Some(index) {
                crate::theme::SELECTED
            } else {
                base
            };
            let rect = Rect::from_center_size(at, vec2(74., 30.));
            paint.rect_filled(rect, 7, fill);
            let border = if action == Action::Shade(self.display.shading) {
                egui::Stroke::new(1.5, egui::Color32::from_rgb(129, 184, 252))
            } else {
                visuals.window_stroke
            };
            paint.rect_stroke(rect, 7, border, egui::StrokeKind::Inside);
            paint.text(
                at,
                Align2::CENTER_CENTER,
                name,
                FontId::proportional(13.),
                color,
            );
        }
    }
}
