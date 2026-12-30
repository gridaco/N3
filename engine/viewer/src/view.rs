//! Where the scene is looked at from.

mod navigation;
pub use navigation::{Axis, Navigation, Return};

use std::f64::consts::FRAC_PI_2;

use glam::{DAffine3, DQuat, DVec2, DVec3, UVec2, dvec2, dvec3};
use n3_render::{Bounds, Camera, Projection};

/// A camera in somebody's hands. It turns around a point ahead of it.
///
/// It can start as any camera, also a tilted one or one that looks aside. Places in the
/// picture go from (0, 0) in the upper left corner to (1, 1) in the lower right one.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct View {
    camera: Camera,
    /// How many meters ahead the point is.
    distance: f64,
    /// Horizontal aperture at one meter, kept while travelling in an orthographic view.
    perspective_width: f32,
}

/// Closer than this, the numbers of a scene run out of digits.
const CLOSEST: f64 = 1e-4;

impl Default for View {
    fn default() -> Self {
        let camera = Camera::centered(DAffine3::IDENTITY, Projection::Perspective, 0.36, 1.5);
        Self::new(camera, 1.0)
    }
}

impl View {
    pub fn new(camera: Camera, distance: f64) -> Self {
        let distance = distance.max(CLOSEST);
        let perspective_width = if camera.projection == Projection::Perspective {
            (camera.window_high.x - camera.window_low.x).abs()
        } else {
            0.72
        };
        Self {
            camera,
            distance,
            perspective_width,
        }
    }

    /// Looks at the scene from the front, a little from the right and from above.
    pub fn of_everything(bounds: Bounds) -> Self {
        let turned = DAffine3::from_quat(Self::default_angle());
        // The shorter side of a picture sees as much as with a 50 millimeter lens. So
        // everything is in pictures of all proportions.
        let camera = Camera::centered(turned, Projection::Perspective, 0.24, 1.0);
        let mut view = Self::new(camera, 1.0);
        view.show(bounds, UVec2::ONE);
        view
    }

    /// Move a point to the middle without changing lens, zoom or orientation.
    pub fn focus(&mut self, point: DVec3) {
        let half = (self.camera.window_high - self.camera.window_low) * 0.5;
        self.camera.window_low = -half;
        self.camera.window_high = half;
        self.camera.to_world.translation += point - self.center();
    }

    /// Steps back, or closer, until all of a box is in the picture and in its middle.
    pub fn show(&mut self, bounds: Bounds, size: UVec2) {
        self.see_everything();
        let radius = bounds.radius().max(CLOSEST);
        let camera = &mut self.camera;
        let half = (camera.window_high - camera.window_low).abs() / 2.0;
        camera.window_low = -half;
        camera.window_high = half;
        // Frame against the short side actually on screen. A wide USD
        // aperture may see extra height in a square viewport. Keep that
        // height when the panels disappear or the window gets wider.
        let gate = camera.for_picture(size).window_high.min_element();
        self.perspective_width *= gate / half.x;
        camera.window_high = glam::Vec2::splat(gate);
        camera.window_low = -camera.window_high;
        let narrow = f64::from(gate);
        match camera.projection {
            Projection::Perspective => {
                self.distance = (radius / narrow.atan().sin()).max(CLOSEST);
            }
            Projection::Parallel => {
                let scale = (radius / narrow) as f32;
                camera.window_low *= scale;
                camera.window_high *= scale;
                self.distance = radius;
            }
        }
        let back = camera.to_world.matrix3.z_axis * self.distance;
        camera.to_world.translation = bounds.center() + back;
    }

    /// Sees what another camera sees, and still turns around something at the same distance.
    pub fn look_through(&mut self, camera: Camera) {
        *self = Self::new(camera, self.distance);
    }

    /// The camera for a picture of this size.
    pub fn camera(&self, size: UVec2) -> Camera {
        self.camera.for_picture(size)
    }

    /// The point everything turns around.
    pub fn center(&self) -> DVec3 {
        let ahead = dvec3(0.0, 0.0, -self.distance);
        self.camera.to_world.transform_point3(ahead)
    }

    /// From now on turns around what is this many meters ahead, and follows the hand at
    /// that distance.
    pub fn aim_at(&mut self, distance: f64) {
        self.distance = distance.max(CLOSEST);
    }

    /// Cameras of a file may leave out what is too close or too far away, or blur it. Who
    /// walks around wants to see everything.
    pub fn see_everything(&mut self) {
        self.camera.near = 0.0;
        self.camera.far = f32::MAX;
        self.camera.lens = None;
    }

    /// Turns around the center, in radians: `by.x` along the horizon, counterclockwise
    /// seen from above, and `by.y` upward with the gaze. It stops where it looks straight
    /// up or down, because beyond that everything would be upside down.
    pub fn turn(&mut self, by: DVec2) {
        let axes = self.camera.to_world.matrix3;
        let ahead = -axes.z_axis;
        let gaze = ahead.y.clamp(-1.0, 1.0).asin();
        let up = (gaze + by.y).clamp(-FRAC_PI_2, FRAC_PI_2) - gaze;
        // Straight up or down every direction is level, so the camera's own will do.
        let level = ahead.cross(DVec3::Y);
        let is_steep = level.length() < 1e-6;
        let level = if is_steep {
            axes.x_axis
        } else {
            level.normalize()
        };
        let turn = DQuat::from_rotation_y(by.x) * DQuat::from_axis_angle(level, up);
        let center = self.center();
        // Going through a rotation keeps the axes at right angles, however often it turns.
        let rotation = (turn * DQuat::from_mat3(&axes)).normalize();
        let back = rotation * dvec3(0.0, 0.0, self.distance);
        self.camera.to_world = DAffine3::from_rotation_translation(rotation, center + back);
    }

    /// Moves sideways, so that what is at the center's distance follows a hand from one
    /// place in the picture to another.
    pub fn slide(&mut self, from: DVec2, to: DVec2, size: UVec2) {
        let by = self.on_window(from, size) - self.on_window(to, size);
        let reach = self.reach();
        let to_world = &mut self.camera.to_world;
        to_world.translation += to_world.matrix3 * (by * reach).extend(0.0);
    }

    /// How many meters wide a pixel is at the center's distance.
    pub fn pixel(&self, size: UVec2) -> f64 {
        let [left, right] = [0.0, 1.0].map(|x| self.on_window(dvec2(x, 0.5), size).x);
        (right - left).abs() * self.reach() / f64::from(size.x)
    }

    /// How many times as large as on the window things are at the center's distance.
    fn reach(&self) -> f64 {
        match self.camera.projection {
            Projection::Perspective => self.distance,
            Projection::Parallel => 1.0,
        }
    }

    /// Makes what is at the center's distance this many times as large. The point at
    /// `place` stays where it is.
    pub fn come_closer(&mut self, times: f64, place: DVec2, size: UVec2) {
        let at = self.on_window(place, size);
        let camera = &mut self.camera;
        let step = match camera.projection {
            Projection::Perspective => {
                let distance = (self.distance / times).max(CLOSEST);
                let step = at.extend(-1.0) * (self.distance - distance);
                self.distance = distance;
                step
            }
            Projection::Parallel => {
                camera.window_low /= times as f32;
                camera.window_high /= times as f32;
                (at * (1.0 - 1.0 / times)).extend(0.0)
            }
        };
        camera.to_world.translation += camera.to_world.matrix3 * step;
    }

    #[cfg(test)]
    /// Where the line of sight at a place of the picture starts, and where it goes: to
    /// what is one meter ahead there.
    pub fn sight(&self, place: DVec2, size: UVec2) -> (DVec3, DVec3) {
        let at = self.on_window(place, size);
        let to_world = &self.camera.to_world;
        match self.camera.projection {
            Projection::Perspective => (to_world.translation, to_world.matrix3 * at.extend(-1.0)),
            Projection::Parallel => (
                to_world.transform_point3(at.extend(0.0)),
                -to_world.matrix3.z_axis,
            ),
        }
    }

    fn on_window(&self, place: DVec2, size: UVec2) -> DVec2 {
        let camera = self.camera(size);
        let (low, high) = (camera.window_low.as_dvec2(), camera.window_high.as_dvec2());
        low + (high - low) * dvec2(place.x, 1.0 - place.y)
    }
}

#[cfg(test)]
mod tests {
    use glam::{uvec2, vec2};
    use n3_render::Lens;

    use super::*;

    const SIZE: UVec2 = uvec2(300, 200);
    const PLACES: [DVec2; 3] = [dvec2(0.5, 0.5), dvec2(0.1, 0.9), dvec2(0.8, 0.3)];

    /// Cameras a file may have: a usual one, a tilted one that looks aside, and one
    /// without perspective.
    fn views() -> [View; 3] {
        let place = dvec3(3.0, 2.0, 5.0);
        let straight = DQuat::from_rotation_y(0.4) * DQuat::from_rotation_x(-0.2);
        let tilted = straight * DQuat::from_rotation_z(0.3);
        [
            (straight, Projection::Perspective),
            (tilted, Projection::Perspective),
            (straight, Projection::Parallel),
        ]
        .map(|(rotation, projection)| {
            let to_world = DAffine3::from_rotation_translation(rotation, place);
            let mut camera = Camera::centered(to_world, projection, 0.5, 1.5);
            if rotation == tilted {
                camera.window_low = vec2(-0.2, -0.1);
            }
            View::new(camera, 4.0)
        })
    }

    /// The point at the center's distance that is seen at a place.
    fn seen_at(view: &View, place: DVec2) -> DVec3 {
        let (start, sight) = view.sight(place, SIZE);
        start + sight * view.distance
    }

    #[test]
    fn what_a_hand_holds_follows_it() {
        for mut view in views() {
            let [from, to, _] = PLACES;
            let held = seen_at(&view, from);
            view.slide(from, to, SIZE);
            assert!(seen_at(&view, to).abs_diff_eq(held, 1e-6), "{view:?}");
        }
    }

    #[test]
    fn it_knows_how_wide_a_pixel_is() {
        for view in views() {
            let [left, right] = [0.0, 1.0].map(|x| seen_at(&view, dvec2(x, 0.5)));
            let width = left.distance(right) / f64::from(SIZE.x);
            assert!((view.pixel(SIZE) / width - 1.0).abs() < 1e-6, "{view:?}");
        }
    }

    #[test]
    fn what_the_pointer_shows_stays_there_while_it_grows() {
        for mut view in views() {
            for place in PLACES {
                let (held, other) = (seen_at(&view, place), seen_at(&view, dvec2(0.4, 0.4)));
                view.come_closer(2.0, place, SIZE);
                assert!(seen_at(&view, place).abs_diff_eq(held, 1e-6), "{view:?}");
                let now = seen_at(&view, dvec2(0.4, 0.4));
                let grown = other.distance(held) / now.distance(held);
                assert!((grown - 2.0).abs() < 1e-5, "{grown}");
            }
        }
    }

    #[test]
    fn it_never_passes_through_the_point_it_comes_closer_to() {
        for mut view in views() {
            for _ in 0..200 {
                view.come_closer(1.5, dvec2(0.5, 0.5), SIZE);
            }
            assert!(view.camera.to_world.is_finite(), "{view:?}");
            assert!(view.distance >= CLOSEST);
        }
    }

    #[test]
    fn turning_keeps_the_center_and_the_distance() {
        for mut view in views() {
            let center = view.center();
            for _ in 0..1000 {
                view.turn(dvec2(0.1, 0.01));
            }
            assert!(view.center().abs_diff_eq(center, 1e-9), "{view:?}");
            let axes = view.camera.to_world.matrix3;
            let off = axes.transpose() * axes - glam::DMat3::IDENTITY;
            assert!(off.abs_diff_eq(glam::DMat3::ZERO, 1e-12), "{off}");
        }
    }

    #[test]
    fn it_turns_the_way_it_says() {
        let [mut view, ..] = views();
        let eye = |view: &View| view.camera.to_world.translation - view.center();
        let before = eye(&view);
        view.turn(dvec2(0.1, 0.0));
        // Counterclockwise seen from above, which is from Z to X.
        let turned = DQuat::from_rotation_y(0.1) * before;
        assert!(eye(&view).abs_diff_eq(turned, 1e-9));
        // Looking up moves the eye down.
        view.turn(dvec2(0.0, 0.1));
        assert!(eye(&view).y < turned.y);
    }

    #[test]
    fn it_stops_at_the_poles_and_comes_back() {
        for mut view in views() {
            view.turn(dvec2(0.0, -10.0));
            assert!((view.camera.to_world.matrix3.z_axis.y - 1.0).abs() < 1e-9);
            // Straight down, turning still works.
            view.turn(dvec2(0.5, 0.0));
            view.turn(dvec2(0.0, 0.5));
            let gaze = (-view.camera.to_world.matrix3.z_axis.y).asin();
            assert!((gaze + FRAC_PI_2 - 0.5).abs() < 1e-6, "{gaze}");
        }
        // Without a tilt before, there is none afterwards.
        let [mut view, ..] = views();
        view.turn(dvec2(0.3, -10.0));
        view.turn(dvec2(0.3, 1.0));
        assert!(view.camera.to_world.matrix3.x_axis.y.abs() < 1e-9);
    }

    #[test]
    fn who_walks_around_sees_everything() {
        for view in views() {
            let narrow = Camera {
                near: 1.0,
                far: 2.0,
                lens: Some(Lens {
                    radius: 0.1,
                    focus: 1.5,
                }),
                ..view.camera
            };
            let mut walking = View::new(narrow, view.distance);
            walking.see_everything();
            assert_eq!(walking, view);
        }
    }

    #[test]
    fn a_fit_survives_wider_and_taller_windows() {
        let bounds = Bounds {
            low: -DVec3::Y,
            high: DVec3::Y,
        };
        let square = uvec2(760, 760);
        for mut view in views() {
            view.camera.to_world = DAffine3::IDENTITY;
            view.show(bounds, square);
            let original = view.pixel(square);
            for size in [uvec2(1280, 760), uvec2(760, 1280)] {
                let relative = view.pixel(size) / original;
                assert!((relative - 1.).abs() < 1e-6, "{size} {relative}");
            }
        }
    }

    #[test]
    fn everything_fits_into_the_picture() {
        let bounds = Bounds {
            low: dvec3(-1.0, 0.0, 2.0),
            high: dvec3(3.0, 5.0, 4.0),
        };
        let corners = (0..8).map(|i| {
            let pick = |bit: u32, low: f64, high: f64| if i >> bit & 1 == 0 { low } else { high };
            let (low, high) = (bounds.low, bounds.high);
            dvec3(
                pick(0, low.x, high.x),
                pick(1, low.y, high.y),
                pick(2, low.z, high.z),
            )
        });
        let corners: Vec<DVec3> = corners.collect();
        for size in [uvec2(300, 200), uvec2(100, 400), uvec2(900, 100)] {
            let mut shown = views().to_vec();
            for view in &mut shown {
                view.show(bounds, size);
            }
            shown.push(View::of_everything(bounds));
            for view in shown {
                let camera = view.camera(size);
                for corner in &corners {
                    let mut at = camera.to_world.inverse().transform_point3(*corner);
                    if camera.projection == Projection::Perspective {
                        at /= -at.z;
                    }
                    let inside = at.truncate().abs().cmple(camera.window_high.as_dvec2());
                    assert!(inside.all(), "{size} {at} {camera:?}");
                }
            }
        }
    }
}
