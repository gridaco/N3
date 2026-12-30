//! Overlay strips in screen points. Coordinates come from the fitted camera,
//! including lens shift. Nothing in this module changes the picture rectangle.

use std::f32::consts::FRAC_PI_2;

use egui::{Align2, Button, Color32, FontId, Painter, Pos2, Rect, Stroke, Ui, vec2};
use glam::DVec3;
use n3_render::{Bounds, Camera};

use super::App;

const STRIP: f32 = 20.;
const TEXT: Color32 = Color32::from_gray(188);
const END: Color32 = Color32::from_rgb(191, 221, 255);

#[derive(Debug, Default, PartialEq, Eq, Clone, Copy)]
enum Unit {
    #[default]
    Millimeter,
    Centimeter,
    Meter,
    Inch,
    Foot,
}

impl Unit {
    const ALL: [Self; 5] = [
        Self::Millimeter,
        Self::Centimeter,
        Self::Meter,
        Self::Inch,
        Self::Foot,
    ];

    fn label(self) -> &'static str {
        match self {
            Self::Millimeter => "mm",
            Self::Centimeter => "cm",
            Self::Meter => "m",
            Self::Inch => "in",
            Self::Foot => "ft",
        }
    }

    fn meters(self) -> f64 {
        match self {
            Self::Millimeter => 0.001,
            Self::Centimeter => 0.01,
            Self::Meter => 1.,
            Self::Inch => 0.0254,
            Self::Foot => 0.3048,
        }
    }
}

#[derive(Debug, Default)]
pub(super) struct Rulers {
    pub on: bool,
    unit: Unit,
}

impl Rulers {
    pub fn spacing(&self, pixel: f64) -> f32 {
        let meters = self.unit.meters();
        (nice_step(pixel * 68. / meters) * meters) as f32
    }

    pub fn menu(&mut self, ui: &mut Ui) {
        if ui
            .add(Button::selectable(self.on, "2D rulers").shortcut_text("⇧R"))
            .clicked()
        {
            self.on = !self.on;
            ui.close();
        }
        ui.menu_button("Display units", |ui| {
            for unit in Unit::ALL {
                if ui.radio_value(&mut self.unit, unit, unit.label()).clicked() {
                    ui.close();
                }
            }
        });
    }
}

impl App {
    pub(super) fn rulers_visible(&self) -> bool {
        self.rulers.on && self.nav.plane.is_some() && self.view.parallel()
    }

    pub(super) fn rulers(&self, ui: &Ui, rect: Rect) -> Rect {
        if !self.rulers_visible() || rect.width() < 160. || rect.height() < 110. {
            return rect;
        }
        let Some(world) = &self.world else {
            return rect;
        };
        let painter = ui.painter().with_clip_rect(rect);
        let unit = self.rulers.unit;
        let axes = world.stage().axes();
        let camera = self.view.camera(self.size());
        let background = Color32::from_gray(30);
        let spans = match &self.vertices {
            Some(mesh) => mesh.span.as_slice(),
            None => self.selected.as_ref().map_or(&[][..], |sel| &sel.spans[..]),
        };
        for vertical in [false, true] {
            let scale = Scale::new(camera, axes, vertical, rect, unit);
            scale.paint(&painter, spans, background);
        }
        let corner = Rect::from_min_size(rect.min, vec2(STRIP, STRIP));
        painter.rect_filled(corner, 0., background);
        painter.text(
            corner.center(),
            Align2::CENTER_CENTER,
            unit.label(),
            FontId::proportional(10.),
            TEXT,
        );
        Rect::from_min_max(corner.max, rect.max)
    }
}

/// The signed projection of the stage origin and a distance per screen point.
struct Scale {
    rect: Rect,
    vertical: bool,
    length: f32,
    start: f64,
    step: f64,
    unit: Unit,
    direction: DVec3,
    axis: &'static str,
}

impl Scale {
    fn new(camera: Camera, axes: [DVec3; 3], vertical: bool, rect: Rect, unit: Unit) -> Self {
        let basis = camera.to_world.matrix3;
        let (direction, length, from, to) = if vertical {
            (
                -basis.y_axis,
                rect.height(),
                -camera.window_high.y,
                -camera.window_low.y,
            )
        } else {
            (
                basis.x_axis,
                rect.width(),
                camera.window_low.x,
                camera.window_high.x,
            )
        };
        let along = axes.map(|axis| direction.dot(axis));
        let index = (0..3)
            .max_by(|&a, &b| along[a].abs().total_cmp(&along[b].abs()))
            .unwrap();
        let sign = along[index].signum();
        let start = sign * (camera.to_world.translation.dot(direction) + f64::from(from));
        let step = sign * (f64::from(to) - f64::from(from)) / f64::from(length);
        Self {
            rect,
            vertical,
            length,
            start,
            step,
            direction: sign * direction,
            unit,
            axis: ["X", "Y", "Z"][index],
        }
    }

    fn point(&self, at: f32, across: f32) -> Pos2 {
        self.rect.min
            + if self.vertical {
                vec2(across, at)
            } else {
                vec2(at, across)
            }
    }

    fn offset(&self, value: f64) -> f32 {
        ((value * self.unit.meters() - self.start) / self.step) as f32
    }

    fn span(&self, bounds: Bounds) -> [f64; 2] {
        let center = bounds.center().dot(self.direction);
        let half = 0.5 * (bounds.high - bounds.low).dot(self.direction.abs());
        [
            (center - half) / self.unit.meters(),
            (center + half) / self.unit.meters(),
        ]
    }

    fn paint(&self, painter: &Painter, spans: &[Bounds], background: Color32) {
        let bar = Rect::from_two_pos(self.point(STRIP, 0.), self.point(self.length, STRIP));
        painter.rect_filled(bar, 0., background);
        let paint = painter.with_clip_rect(bar);
        let gap = nice_step(self.step.abs() * 68. / self.unit.meters());
        let minor = gap / 5.;
        let precision = (3. - gap.log10().floor()).clamp(0., 8.) as usize;
        let mut intervals = Vec::new();
        let mut marks = Vec::new();
        for &bounds in spans {
            let values = self.span(bounds);
            let [a, b] = values.map(|v| self.offset(v).clamp(0., self.length));
            if a == b && (a <= STRIP || a >= self.length) {
                continue;
            }
            intervals.push((a.min(b), a.max(b)));
            marks.extend(values);
        }
        intervals.sort_unstable_by(|a, b| a.0.total_cmp(&b.0));
        // Union overlapping intervals without bridging a gap between objects.
        let mut end = STRIP;
        for (a, b) in intervals {
            let start = a.max(end);
            if start < b {
                paint.rect_filled(
                    Rect::from_two_pos(self.point(start, 0.), self.point(b, STRIP)),
                    0.,
                    Color32::from_rgb(38, 70, 111),
                );
                end = b;
            }
        }
        let mut occupied = vec![(0., STRIP + 15.)];
        let mut label = |at: f32, text: String, color: Color32| {
            if at < STRIP || at > self.length {
                return;
            }
            let galley = paint.layout_no_wrap(text, FontId::proportional(10.), color);
            let half = galley.size().x / 2. + 3.;
            let (low, high) = (at - half, at + half);
            if low < STRIP
                || high > self.length
                || occupied.iter().any(|&(a, b)| high > a && low < b)
            {
                return;
            }
            occupied.push((low, high));
            let origin = self.point(at, 8.) - galley.size() / 2.;
            let shape = egui::epaint::TextShape::new(origin, galley, color);
            paint.add(if self.vertical {
                shape.with_angle_and_anchor(-FRAC_PI_2, Align2::CENTER_CENTER)
            } else {
                shape
            });
        };
        let tick = |at: f32, len: f32, color| {
            paint.line_segment(
                [self.point(at, STRIP - len), self.point(at, STRIP)],
                Stroke::new(1., color),
            );
        };
        for value in marks {
            let at = self.offset(value);
            if at >= STRIP && at <= self.length {
                tick(at, 6., END);
                label(at, number(value, precision), END);
            }
        }
        for &bounds in spans {
            let [low, high] = self.span(bounds);
            let width = high - low;
            let center = self.offset((low + high) * 0.5);
            if (self.offset(high) - self.offset(low)).abs() > 90. {
                label(
                    center,
                    format!("{} {}", number(width, precision), self.unit.label()),
                    Color32::WHITE,
                );
            }
        }
        let start = self.start / self.unit.meters();
        let first = (start / minor).round();
        let count =
            (f64::from(self.length) * self.step.abs() / self.unit.meters() / minor).ceil() as i32;
        for i in -1..=count + 1 {
            let n = first + self.step.signum() * f64::from(i);
            let at = self.offset(n * minor);
            if at < STRIP + 15. || at > self.length {
                continue;
            }
            if n % 5. == 0. {
                label(at, number(n * minor, precision.saturating_sub(3)), TEXT);
                tick(at, 5., TEXT);
            } else {
                tick(at, 2.5, Color32::from_gray(110));
            }
        }
        paint.text(
            self.point(STRIP + 7., 8.),
            Align2::CENTER_CENTER,
            self.axis,
            FontId::proportional(10.),
            END,
        );
    }
}

fn nice_step(min: f64) -> f64 {
    let power = 10_f64.powf(min.log10().floor());
    [1., 2., 5., 10.]
        .into_iter()
        .map(|m| m * power)
        .find(|&step| step >= min)
        .unwrap_or(min)
}

fn number(value: f64, precision: usize) -> String {
    let text = format!("{value:.precision$}");
    let text = if precision > 0 {
        text.trim_end_matches('0').trim_end_matches('.')
    } else {
        &text
    };
    if text == "-0" {
        "0".to_owned()
    } else {
        text.to_owned()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::view::Axis;
    use glam::{DAffine3, dvec3};

    #[test]
    fn signed_units_follow_the_stage_and_window_without_rescaling_geometry() {
        let rect = Rect::from_min_size(Pos2::ZERO, vec2(500., 500.));
        let bounds = Bounds {
            low: dvec3(-0.052290, 0., 0.),
            high: dvec3(-0.010210, 0., 0.),
        };
        let mut camera =
            Camera::centered(DAffine3::IDENTITY, n3_render::Projection::Parallel, 0.2, 1.);
        let stage = [DVec3::X, DVec3::NEG_Z, DVec3::Y];
        let mm = Scale::new(camera, stage, false, rect, Unit::Millimeter);
        let [a, b] = mm.span(bounds);
        assert!((b - a - 42.08).abs() < 1e-9);
        for unit in Unit::ALL {
            let s = Scale::new(camera, stage, false, rect, unit);
            let [start, end] = s.span(bounds);
            assert!((s.offset(start) - mm.offset(a)).abs() < 1e-4);
            assert!((s.offset(end) - mm.offset(b)).abs() < 1e-4);
        }
        assert_eq!(Scale::new(camera, stage, true, rect, Unit::Foot).axis, "Z");
        camera.to_world = DAffine3::from_quat(Axis::Top.angle());
        assert_eq!(Scale::new(camera, stage, true, rect, Unit::Meter).axis, "Y");
        camera.to_world = DAffine3::from_quat(Axis::Back.angle());
        let back = Scale::new(camera, stage, false, rect, Unit::Millimeter);
        assert!((mm.offset(a) + back.offset(a) - 500.).abs() < 1e-3);
    }

    #[test]
    fn readable_intervals_and_labels_survive_both_sides_of_zero() {
        assert_eq!(number(-0.00001, 2), "0");
        assert_eq!(number(20., 0), "20");
        assert_eq!(number(42.08, 3), "42.08");
        for scale in [0.0001, 0.25, 0.4, 1., 5., 8.4, 900., 2e7] {
            let major = nice_step(68. * scale) / scale;
            assert!((67.99..=171.).contains(&major));
        }
    }
}
