use glam::{DAffine3, UVec2, Vec2, vec2};

use crate::range::{all_fit, is_usable};
use crate::{Bounds, Error};

/// Where the picture is taken from. The camera looks along its own −Z, with Y up.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Camera {
    pub to_world: DAffine3,
    pub projection: Projection,
    /// The lower left corner of what the camera sees, on a plane one meter in front of it.
    pub window_low: Vec2,
    /// The upper right corner on the same plane.
    pub window_high: Vec2,
    /// Nothing closer than this is seen, measured straight ahead. Nothing behind the camera
    /// is ever seen, so less than zero counts as zero.
    pub near: f32,
    /// Nothing farther away than this is seen, measured straight ahead. It may be infinite.
    pub far: f32,
    /// Without one, everything is sharp, however near or far it is.
    pub lens: Option<Lens>,
}

/// Light comes in through all of a lens and not only through its middle, so only what is at one
/// distance is sharp. A point elsewhere turns into a round spot.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Lens {
    /// Half the width of its opening, in meters. The larger it is, the larger are the spots.
    pub radius: f32,
    /// How far away things are sharp, measured straight ahead in meters. It may be infinite.
    pub focus: f32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Projection {
    /// Lines of sight start in one point, so what is far away looks small.
    Perspective,
    /// Lines of sight run side by side, so everything keeps its size.
    Parallel,
}

impl Camera {
    pub(crate) fn check(&self) -> Result<(), Error> {
        let window = [self.window_low, self.window_high].map(|corner| corner.as_dvec2());
        let is_a_lens = |Lens { radius, focus }: Lens| {
            radius >= 0.0 && focus > 0.0 && all_fit([radius.into(), (1.0 / focus).into()])
        };
        let is_sound = is_usable(&self.to_world)
            && all_fit(window.into_iter().flat_map(|corner| corner.to_array()))
            && self.near < f32::INFINITY
            && !self.far.is_nan()
            && self.lens.is_none_or(is_a_lens);
        if is_sound {
            Ok(())
        } else {
            Err(Error::NoCamera)
        }
    }

    /// The box around all places where lines of sight begin. Often they all begin in the same one.
    pub(crate) fn starts_of_sight(&self) -> Bounds {
        let near = self.near.max(0.0);
        let window = match self.projection {
            Projection::Perspective => near,
            Projection::Parallel => 1.0,
        };
        // Lines from all over the lens come closer to each other on the way to what is sharp.
        let lens = |lens: Lens| lens.radius * (1.0 - near / lens.focus).abs();
        let lens = Vec2::splat(self.lens.map_or(0.0, lens));
        let low = (window * self.window_low).min(window * self.window_high) - lens;
        let high = (window * self.window_low).max(window * self.window_high) + lens;
        let corners = [low, vec2(low.x, high.y), vec2(high.x, low.y), high];
        let corners = corners.map(|corner| {
            let place = self
                .to_world
                .transform_point3(corner.extend(-near).as_dvec3());
            Bounds {
                low: place,
                high: place,
            }
        });
        let all = corners.into_iter().reduce(Bounds::and);
        all.expect("there are four corners")
    }

    /// A camera that sees equally far to both sides: `half_width` meters, one meter in
    /// front of it. `aspect` is the picture's width divided by its height.
    pub fn centered(
        to_world: DAffine3,
        projection: Projection,
        half_width: f32,
        aspect: f32,
    ) -> Self {
        let high = vec2(half_width, half_width / aspect);
        Self {
            to_world,
            projection,
            window_low: -high,
            window_high: high,
            near: 0.0,
            far: f32::MAX,
            lens: None,
        }
    }

    /// The same camera for a picture of `size` pixels. When the window has other
    /// proportions, the picture shows more on two sides and never less.
    pub fn for_picture(&self, size: UVec2) -> Self {
        let aspect = size.x as f32 / size.y as f32;
        let middle = (self.window_low + self.window_high) / 2.0;
        // Negative where the camera is mirrored.
        let half = (self.window_high - self.window_low) / 2.0;
        let (width, height) = (half.x.abs(), half.y.abs());
        let half = vec2(width.max(height * aspect), height.max(width / aspect)).copysign(half);
        Self {
            window_low: middle - half,
            window_high: middle + half,
            ..*self
        }
    }
}

#[cfg(test)]
mod tests {
    use glam::{DVec3, uvec2};

    use super::*;

    /// The window of a picture of `size` pixels, taken with a camera with this window.
    fn window(low: Vec2, high: Vec2, size: UVec2) -> [Vec2; 2] {
        let camera = Camera {
            window_low: low,
            window_high: high,
            ..Camera::centered(DAffine3::IDENTITY, Projection::Perspective, 1.0, 1.0)
        };
        let camera = camera.for_picture(size);
        [camera.window_low, camera.window_high]
    }

    #[test]
    fn pictures_show_more_than_the_camera_and_never_less() {
        let (low, high) = (vec2(-2.0, -1.0), vec2(2.0, 1.0));
        assert_eq!(window(low, high, uvec2(200, 100)), [low, high]);
        assert_eq!(
            window(low, high, uvec2(100, 100)),
            [vec2(-2.0, -2.0), vec2(2.0, 2.0)]
        );
        assert_eq!(
            window(low, high, uvec2(400, 100)),
            [vec2(-4.0, -1.0), vec2(4.0, 1.0)]
        );
    }

    /// Lines of sight through any corner of the picture and any place on the lens begin in the box, and
    /// it is no larger than it has to be.
    #[test]
    fn sight_starts_in_its_box() {
        let turned = DAffine3::from_rotation_y(0.7) * DAffine3::from_translation(DVec3::ONE);
        let lens = |radius, focus| Some(Lens { radius, focus });
        for projection in [Projection::Perspective, Projection::Parallel] {
            for near in [0.0, 0.5, 3.0] {
                for lens in [None, lens(0.1, 1.0), lens(0.2, f32::INFINITY)] {
                    let camera = Camera {
                        window_low: vec2(0.5, -1.0),
                        window_high: vec2(-1.5, 0.2),
                        near,
                        lens,
                        ..Camera::centered(turned, projection, 1.0, 1.0)
                    };
                    let mut all = Vec::new();
                    for i in 0..256 {
                        let share = vec2((i % 2) as f32, (i / 2 % 2) as f32);
                        let turn = std::f32::consts::TAU * (i / 4) as f32 / 64.0;
                        let (radius, bend) =
                            lens.map_or((0.0, 0.0), |lens| (lens.radius, 1.0 / lens.focus));
                        let spot = radius * vec2(turn.cos(), turn.sin());
                        let window =
                            camera.window_low + (camera.window_high - camera.window_low) * share;
                        let (start, slope) = match projection {
                            Projection::Perspective => (spot, window),
                            Projection::Parallel => (spot + window, Vec2::ZERO),
                        };
                        let start = start + near * (slope - bend * spot);
                        all.push(turned.transform_point3(start.extend(-near).as_dvec3()));
                    }
                    let low = all.iter().copied().reduce(DVec3::min).unwrap();
                    let high = all.iter().copied().reduce(DVec3::max).unwrap();
                    let Bounds { low: l, high: h } = camera.starts_of_sight();
                    assert!(
                        l.abs_diff_eq(low, 0.01) && h.abs_diff_eq(high, 0.01),
                        "{camera:?}"
                    );
                    assert!(l.cmple(low + 1e-6).all() && h.cmpge(high - 1e-6).all());
                }
            }
        }
        // Most cameras see everything from one place.
        let start = Camera::centered(turned, Projection::Perspective, 1.0, 1.0).starts_of_sight();
        assert_eq!(start.low, start.high);
    }

    #[test]
    fn what_is_off_center_or_mirrored_stays_so() {
        let (low, high) = (vec2(3.0, 0.0), vec2(1.0, 1.0));
        assert_eq!(
            window(low, high, uvec2(100, 100)),
            [vec2(3.0, -0.5), vec2(1.0, 1.5)]
        );
    }
}
