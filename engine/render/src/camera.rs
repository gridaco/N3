use glam::{DAffine3, DVec3, UVec2, Vec2, vec2};

use crate::Error;
use crate::range::{all_fit, is_usable};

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

    /// Where the line of sight through the middle of the picture begins.
    pub(crate) fn start_of_sight(&self) -> DVec3 {
        let middle = (self.window_low + self.window_high) / 2.0;
        let near = self.near.max(0.0);
        let start = match self.projection {
            Projection::Perspective => (near * middle).extend(-near),
            Projection::Parallel => middle.extend(-near),
        };
        self.to_world.transform_point3(start.as_dvec3())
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
    use glam::uvec2;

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

    #[test]
    fn what_is_off_center_or_mirrored_stays_so() {
        let (low, high) = (vec2(3.0, 0.0), vec2(1.0, 1.0));
        assert_eq!(
            window(low, high, uvec2(100, 100)),
            [vec2(3.0, -0.5), vec2(1.0, 1.5)]
        );
    }
}
