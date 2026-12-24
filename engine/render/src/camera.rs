use glam::{DAffine3, Vec2, vec2};

/// Where the picture is taken from. The camera looks along its own −Z, with Y up.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Camera {
    pub to_world: DAffine3,
    pub projection: Projection,
    /// The lower left corner of what the camera sees, on a plane one meter in front of it.
    pub window_low: Vec2,
    /// The upper right corner on the same plane.
    pub window_high: Vec2,
    /// Nothing closer than this is seen, measured straight ahead.
    pub near: f32,
    /// Nothing farther away than this is seen, measured straight ahead.
    pub far: f32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Projection {
    /// Lines of sight start in one point, so what is far away looks small.
    Perspective,
    /// Lines of sight run side by side, so everything keeps its size.
    Parallel,
}

impl Camera {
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
        }
    }
}
