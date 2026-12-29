//! A planar view remembers the free angle, never a second copy of the pan or zoom.

use std::f64::consts::{FRAC_PI_2, PI};

use glam::{DAffine3, DQuat, DVec3};
use n3_render::Projection;

use super::{CLOSEST, View};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Axis {
    Front,
    Right,
    Back,
    Left,
    Top,
    Bottom,
}

impl Axis {
    pub const ALL: [Self; 6] = [
        Self::Front,
        Self::Right,
        Self::Back,
        Self::Left,
        Self::Top,
        Self::Bottom,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Self::Front => "Front",
            Self::Right => "Right",
            Self::Back => "Back",
            Self::Left => "Left",
            Self::Top => "Top",
            Self::Bottom => "Bottom",
        }
    }

    pub fn opposite(self) -> Self {
        match self {
            Self::Front => Self::Back,
            Self::Right => Self::Left,
            Self::Back => Self::Front,
            Self::Left => Self::Right,
            Self::Top => Self::Bottom,
            Self::Bottom => Self::Top,
        }
    }

    pub fn angle(self) -> DQuat {
        match self {
            Self::Front => DQuat::IDENTITY,
            Self::Right => DQuat::from_rotation_y(FRAC_PI_2),
            Self::Back => DQuat::from_rotation_y(PI),
            Self::Left => DQuat::from_rotation_y(-FRAC_PI_2),
            Self::Top => DQuat::from_rotation_x(-FRAC_PI_2),
            Self::Bottom => DQuat::from_rotation_x(FRAC_PI_2),
        }
    }

    pub fn nearest(view: &View) -> Self {
        let back = view.angle() * DVec3::Z;
        let score = |a: &Self| back.dot(a.angle() * DVec3::Z);
        Self::ALL
            .into_iter()
            .max_by(|a, b| score(a).total_cmp(&score(b)))
            .unwrap()
    }
}

impl View {
    pub fn default_angle() -> DQuat {
        DQuat::from_rotation_y(0.5) * DQuat::from_rotation_x(-0.35)
    }

    pub fn angle(&self) -> DQuat {
        DQuat::from_mat3(&self.camera.to_world.matrix3).normalize()
    }

    pub fn parallel(&self) -> bool {
        self.camera.projection == Projection::Parallel
    }

    /// Keep the same target and the same window on its plane, including lens shift.
    /// After a parallel zoom, recover the old perspective lens by moving the eye.
    fn project(&mut self, parallel: bool) {
        if self.parallel() == parallel {
            return;
        }
        let center = self.center();
        let scale = if parallel {
            self.camera.projection = Projection::Parallel;
            self.distance as f32
        } else {
            self.camera.projection = Projection::Perspective;
            let width = (self.camera.window_high.x - self.camera.window_low.x).abs();
            self.distance = f64::from(width / self.perspective_width).max(CLOSEST);
            (1.0 / self.distance) as f32
        };
        self.camera.window_low *= scale;
        self.camera.window_high *= scale;
        self.camera.to_world.translation =
            center + self.camera.to_world.matrix3.z_axis * self.distance;
    }

    fn face(&mut self, angle: DQuat) {
        let eye = self.center() + angle * DVec3::Z * self.distance;
        self.camera.to_world = DAffine3::from_rotation_translation(angle, eye);
    }

    pub fn roll(&mut self, by: f64) {
        self.face(self.angle() * DQuat::from_rotation_z(by));
    }

    /// A parallel camera may safely retreat without changing the scale. Keep even
    /// a tall object in front of the eye when the user rotates a narrow view.
    pub fn clear(&mut self, distance: f64) {
        if self.parallel() && distance > self.distance {
            self.camera.to_world.translation +=
                self.camera.to_world.matrix3.z_axis * (distance - self.distance);
            self.distance = distance;
        }
    }
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub enum Return {
    Perspective,
    Angle,
    #[default]
    Both,
}

#[derive(Debug, Clone, Copy)]
struct Turn {
    from: DQuat,
    to: DQuat,
    start: f64,
    duration: f64,
}

#[derive(Debug, Clone, Copy)]
pub struct Navigation {
    pub plane: Option<Axis>,
    previous: DQuat,
    turn: Option<Turn>,
    pub duration_ms: u32,
    pub restore: Return,
}

impl Default for Navigation {
    fn default() -> Self {
        Self {
            plane: None,
            previous: DQuat::IDENTITY,
            turn: None,
            duration_ms: 120,
            restore: Return::Both,
        }
    }
}

impl Navigation {
    pub fn moving(&self) -> bool {
        self.turn.is_some()
    }

    pub fn interrupt(&mut self) {
        self.plane = None;
        self.turn = None;
    }

    pub fn finish(&mut self, view: &mut View) {
        if let Some(turn) = self.turn.take() {
            view.face(turn.to);
        }
    }

    pub fn advance(&mut self, view: &mut View, now: f64) {
        let Some(turn) = self.turn else { return };
        let t = ((now - turn.start) / turn.duration).max(0.0);
        if t >= 1.0 || self.duration_ms == 0 {
            self.finish(view);
        } else if t > 0.0 {
            view.face(
                turn.from
                    .slerp(turn.to, t * t * (3.0 - 2.0 * t))
                    .normalize(),
            );
        }
    }

    fn aim(&mut self, view: &mut View, to: DQuat, now: f64) {
        if self.turn.is_some_and(|turn| turn.to == to) {
            return;
        }
        let from = view.angle();
        let duration = f64::from(self.duration_ms) / 1000.0;
        self.turn = Some(Turn {
            from,
            to,
            start: now,
            duration,
        });
        if duration == 0.0 || from.dot(to).abs() > 1.0 - 1e-12 {
            self.finish(view);
        }
    }

    pub fn align(&mut self, view: &mut View, axis: Axis, now: f64) {
        if self.plane.is_none() {
            self.previous = view.angle();
        }
        self.plane = Some(axis);
        view.project(true);
        self.aim(view, axis.angle(), now);
    }

    pub fn free(&mut self, view: &mut View, now: f64) {
        if self.plane.take().is_none() {
            return;
        }
        if self.restore != Return::Angle {
            view.project(false);
        }
        if self.restore != Return::Perspective {
            self.aim(view, self.previous, now);
        } else {
            self.turn = None;
        }
    }

    pub fn projection(&mut self, view: &mut View) {
        self.interrupt();
        view.project(!view.parallel());
    }

    pub fn perspective(&mut self, view: &mut View, now: f64) {
        self.plane = None;
        view.project(false);
        self.aim(view, View::default_angle(), now);
    }

    pub fn reset_angle(&mut self, view: &mut View) {
        self.interrupt();
        view.face(View::default_angle());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use glam::{DVec2, UVec2, vec2};
    const SIZE: UVec2 = UVec2::new(927, 520);

    fn same_angle(a: DQuat, b: DQuat) {
        assert!(a.dot(b).abs() > 1. - 1e-11, "{a} {b}");
    }

    #[test]
    fn six_distinct_sides_have_stable_names_and_opposites() {
        let mut view = View::default();
        let mut nav = Navigation {
            duration_ms: 0,
            ..Default::default()
        };
        let directions = [
            DVec3::Z,
            DVec3::X,
            -DVec3::Z,
            -DVec3::X,
            DVec3::Y,
            -DVec3::Y,
        ];
        for (axis, want) in Axis::ALL.into_iter().zip(directions) {
            nav.align(&mut view, axis, 1.);
            assert!(view.parallel() && !nav.moving());
            assert_eq!(Axis::nearest(&view), axis);
            assert!((view.angle() * DVec3::Z).abs_diff_eq(want, 1e-9));
            assert!((axis.opposite().angle() * DVec3::Z).abs_diff_eq(-want, 1e-9));
        }
    }

    #[test]
    fn projection_preserves_the_whole_shifted_target_plane() {
        let mut view = View::default();
        view.camera.window_low = vec2(-0.25, -0.35);
        view.perspective_width = view.camera.window_high.x + 0.25;
        view.turn(DVec2::new(0.75, -0.5));
        view.aim_at(9.);
        let window = |v: &View| {
            [DVec2::ZERO, DVec2::ONE, DVec2::new(0.25, 0.7)].map(|p| {
                let (origin, ray) = v.sight(p, SIZE);
                origin + ray * v.distance
            })
        };
        let points = window(&view);
        view.project(true);
        view.clear(30.);
        for (a, b) in points.into_iter().zip(window(&view)) {
            assert!(a.abs_diff_eq(b, 1e-6), "{a} {b}");
        }
        view.project(false);
        for (a, b) in points.into_iter().zip(window(&view)) {
            assert!(a.abs_diff_eq(b, 1e-6), "{a} {b}");
        }
    }

    #[test]
    fn a_repeated_destination_does_not_delay_arrival_and_an_interruption_keeps_the_visible_angle() {
        let mut view = View::default();
        let mut nav = Navigation::default();
        nav.align(&mut view, Axis::Right, 0.);
        nav.advance(&mut view, 0.06);
        same_angle(view.angle(), DQuat::from_rotation_y(PI * 0.25));
        nav.align(&mut view, Axis::Right, 0.06);
        nav.advance(&mut view, 0.12);
        assert!(!nav.moving());
        same_angle(view.angle(), Axis::Right.angle());
        nav.align(&mut view, Axis::Top, 0.2);
        nav.advance(&mut view, 0.25);
        let angle = view.angle();
        nav.interrupt();
        nav.advance(&mut view, 1.);
        same_angle(view.angle(), angle);
        assert!(nav.plane.is_none());
        nav.align(&mut view, Axis::Front, 1.1);
        nav.free(&mut view, 1.2);
        nav.finish(&mut view);
        same_angle(view.angle(), angle);
    }

    #[test]
    fn the_three_ways_back_all_keep_the_new_pan_and_zoom() {
        for restore in [Return::Both, Return::Angle, Return::Perspective] {
            let mut view = View::default();
            view.turn(DVec2::new(0.31, 0.42));
            let mut nav = Navigation {
                restore,
                ..Default::default()
            };
            let before = view.angle();
            nav.align(&mut view, Axis::Back, 1.);
            nav.finish(&mut view);
            nav.align(&mut view, Axis::Top, 2.);
            nav.finish(&mut view);
            view.slide(DVec2::ZERO, DVec2::splat(0.1), SIZE);
            view.come_closer(2.5, DVec2::splat(0.4), SIZE);
            let at = view.center();
            let pixel = view.pixel(SIZE);
            nav.free(&mut view, 3.);
            nav.finish(&mut view);
            assert!(nav.plane.is_none());
            assert_eq!(view.parallel(), restore == Return::Angle);
            same_angle(
                view.angle(),
                if restore == Return::Perspective {
                    Axis::Top.angle()
                } else {
                    before
                },
            );
            assert!(view.center().abs_diff_eq(at, 1e-10));
            assert!((view.pixel(SIZE) / pixel - 1.).abs() < 1e-6);
        }
    }
}
