use egui::{Align2, Color32, CursorIcon, FontId, Frame, Layout, Pos2, Stroke, UiBuilder};

use super::*;

fn marking(axis: Axis) -> (Color32, &'static str, bool) {
    let red = Color32::from_rgb(250, 109, 114);
    let green = Color32::from_rgb(145, 212, 98);
    let blue = Color32::from_rgb(103, 170, 255);
    match axis {
        Axis::Right => (red, "X", true),
        Axis::Top => (green, "Y", true),
        Axis::Front => (blue, "Z", true),
        Axis::Left => (red, "−X", false),
        Axis::Bottom => (green, "−Y", false),
        Axis::Back => (blue, "−Z", false),
    }
}

impl App {
    pub(super) fn compass(&mut self, ui: &mut Ui, rect: Rect) {
        let small = rect.width() < 390. || rect.height() < 232.;
        let radius = if small { 34. } else { 45. };
        let center = pos2(rect.right() - 63., rect.top() + radius + 10.);
        let disk = Rect::from_center_size(center, vec2(2. * radius, 2. * radius));
        let input = ui.interact(disk, ui.scope_id().with("compass"), Sense::click_and_drag());
        let dragging = input.dragged();
        let input = input.on_hover_cursor(if dragging {
            CursorIcon::Grabbing
        } else {
            CursorIcon::Grab
        });
        if input.is_pointer_button_down_on() && self.nav.moving() {
            self.nav.interrupt();
        }
        if input.dragged() {
            let by = input.drag_delta();
            self.nav.interrupt();
            self.view.turn(-TURN * dvec2(by.x.into(), by.y.into()));
            self.detach();
        }
        let paint = ui.painter();
        let base = ui.visuals().panel_fill;
        paint.circle_filled(
            center,
            radius,
            base.gamma_multiply(if input.hovered() { 0.95 } else { 0.80 }),
        );
        paint.circle_stroke(center, radius, ui.visuals().window_stroke);
        let angle = self.view.angle().inverse();
        let mut ends = Axis::ALL.map(|axis| {
            let point = angle * (axis.angle() * glam::DVec3::Z);
            let offset = vec2(point.x as f32, -point.y as f32) * (radius - 11.);
            (axis, center + offset, point.z)
        });
        ends.sort_by(|a, b| a.2.total_cmp(&b.2));
        let pointer = input.hover_pos().or_else(|| input.interact_pointer_pos());
        let hit = pointer.and_then(|at| {
            ends.iter()
                .rev()
                .find(|(_, point, _)| at.distance(*point) <= 12.)
                .map(|e| e.0)
        });
        for &(axis, at, _) in &ends {
            let (color, _, solid) = marking(axis);
            paint.line_segment(
                [center, at],
                Stroke::new(if solid { 2. } else { 1. }, color.gamma_multiply(0.74)),
            );
        }
        for (axis, at, _) in ends {
            let (color, text, positive) = marking(axis);
            let hover = hit == Some(axis) && !input.dragged();
            let fill = if positive { color } else { base };
            let label = if positive {
                Color32::from_gray(20)
            } else {
                color
            };
            let r = if small { 7.5 } else { 9.5 };
            paint.circle(at, r, fill, Stroke::new(1.2, color));
            if hover {
                paint.circle_stroke(at, r + 2., Stroke::new(1.5, ui.visuals().text_color()));
            }
            paint.text(
                at,
                Align2::CENTER_CENTER,
                text,
                FontId::proportional(if small { 9. } else { 11. }),
                label,
            );
        }
        if let Some(axis) = hit {
            let facing = self.view.angle().dot(axis.angle()).abs() > 1.0 - 1e-10;
            let dest = if facing && !self.nav.moving() {
                axis.opposite()
            } else {
                axis
            };
            if input.clicked() {
                self.choose_view(Action::Align(dest));
            }
            input.on_hover_text(format!("{} · Drag to orbit", dest.name()));
        } else {
            input.on_hover_text("Drag to orbit");
        }

        let at = Pos2::new(center.x - 54., disk.bottom() + 5.);
        if at.y + 27. > rect.bottom() {
            return;
        }
        let mut bar = ui.new_child(
            UiBuilder::new()
                .id_salt("projection")
                .max_rect(Rect::from_min_size(at, vec2(110., 24.)))
                .layout(Layout::left_to_right(egui::Align::Center)),
        );
        Frame::popup(bar.style())
            .inner_margin(3)
            .show(&mut bar, |ui| {
                ui.spacing_mut().item_spacing.x = 1.;
                ui.spacing_mut().button_padding = vec2(4., 3.);
                let plane = self.nav.plane.is_some();
                if ui
                    .selectable_label(plane, "2D")
                    .on_hover_text("Align to the nearest axis (.)")
                    .clicked()
                    && !plane
                {
                    self.choose_view(self.planar_toggle());
                }
                if ui
                    .selectable_label(!plane, "3D")
                    .on_hover_text("Return to 3D (.)")
                    .clicked()
                    && plane
                {
                    self.choose_view(Action::Return);
                }
                let projection = if self.view.parallel() {
                    "Ortho"
                } else {
                    "Persp"
                };
                if ui
                    .button(projection)
                    .on_hover_text("Switch projection (0)")
                    .clicked()
                {
                    self.choose_view(Action::Projection);
                }
            });
    }
}
