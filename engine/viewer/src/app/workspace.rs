//! Session-only workspace controls. The meter observes frames the host
//! submits. It cannot request a repaint or receive input.

use super::App;
use egui::{Align2, Button, Color32, FontId, Pos2, Ui, vec2};
use std::time::Instant;

#[derive(Debug, Default)]
pub(super) struct Meter {
    first: Option<Instant>,
    frames: u64,
    rate: Option<f64>,
}

impl Meter {
    pub fn submitted(&mut self, when: Instant) {
        let Some(first) = self.first else {
            self.first = Some(when);
            return;
        };
        self.frames += 1;
        let elapsed = when.duration_since(first).as_secs_f64();
        if elapsed >= 0.5 {
            self.rate = Some(self.frames as f64 / elapsed);
            self.first = Some(when);
            self.frames = 0;
        }
    }
}

fn badge(ui: &Ui, at: Pos2, align: Align2, label: String) {
    let paint = ui.painter();
    let text = paint.layout_no_wrap(label, FontId::proportional(12.), Color32::from_gray(235));
    let rect = align.anchor_size(at, text.size() + vec2(16., 8.));
    paint.rect_filled(rect, 5, Color32::from_black_alpha(194));
    paint.galley(rect.min + vec2(8., 4.), text, Color32::WHITE);
}

impl App {
    pub(super) fn toggle_clean(&mut self) {
        if self.world.is_some() {
            self.clean = !self.clean;
            self.hover = Default::default();
            self.keys.cancel();
        }
    }

    pub(super) fn clean_choice(&mut self, ui: &mut Ui) {
        let label = if self.clean {
            "Restore interface"
        } else {
            "Clean view"
        };
        if ui.add(Button::new(label).shortcut_text("⌘\\")).clicked() {
            self.toggle_clean();
            ui.close();
        }
    }

    pub(super) fn workspace_choices(&mut self, ui: &mut Ui) {
        let mut on = self.meter.is_some();
        if ui
            .checkbox(&mut on, "Show FPS")
            .on_hover_text("Last sample of submitted app frames, including idle time")
            .changed()
        {
            self.meter = on.then(Meter::default);
        }
        self.clean_choice(ui);
    }

    pub(super) fn status(&self, ui: &Ui, rect: egui::Rect) {
        if self.xray && rect.width() > 210. {
            badge(
                ui,
                rect.left_top() + vec2(10., 49.),
                Align2::LEFT_TOP,
                "X-ray  ⌥Z".into(),
            );
        }
        if let Some(meter) = &self.meter {
            let label = match meter.rate {
                Some(rate) => format!("{rate:.1} app FPS · last sample"),
                None => "App FPS · waiting".to_owned(),
            };
            badge(
                ui,
                rect.right_bottom() - vec2(10., 10.),
                Align2::RIGHT_BOTTOM,
                label,
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn only_submissions_advance_the_rate_and_idle_time_counts() {
        let mut meter = Meter::default();
        let start = Instant::now();
        meter.submitted(start);
        for i in 1..30 {
            meter.submitted(start + Duration::from_secs_f64(i as f64 / 60.));
        }
        assert_eq!(meter.rate, None);
        meter.submitted(start + Duration::from_millis(500));
        assert_eq!(meter.rate, Some(60.));
        meter.submitted(start + Duration::from_millis(2500));
        assert_eq!(meter.rate, Some(0.5));
    }
}
