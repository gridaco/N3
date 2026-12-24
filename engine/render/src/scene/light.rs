use glam::{DVec3, Vec3};

use crate::SceneError;

/// How shaders find the light of a light. Goes before everything that uses it.
pub(crate) const SHADER: &str = concat!(
    include_str!("../shaders/lights.wgsl"),
    include_str!("../shaders/flat_lights.wgsl"),
    include_str!("../shaders/round_lights.wgsl"),
);

/// Something that glows evenly all over. To the camera it is a solid thing, as bright as
/// `radiance` says. It never casts a shadow.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Light {
    pub form: LightForm,
    /// How bright it looks, whatever its size. A larger light gives more light.
    pub radiance: Vec3,
    pub seen_by_camera: bool,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum LightForm {
    /// Shines to one side. From behind it is not there.
    Rectangle {
        center: DVec3,
        /// From the left edge to the right one.
        right: Vec3,
        /// From the bottom edge to the top one, at a right angle to `right`. The light
        /// shines to the side of `up.cross(right)`.
        up: Vec3,
    },
    /// The largest disk in such a rectangle, which is an ellipse when the sides differ.
    Disk {
        center: DVec3,
        right: Vec3,
        up: Vec3,
    },
    /// Shines all around. From inside it is not there.
    Ball { center: DVec3, radius: f32 },
    /// The round side of a cylinder, which shines outward. Its ends are open, and give no
    /// light.
    Tube {
        center: DVec3,
        /// From one end to the other.
        along: Vec3,
        radius: f32,
    },
}

impl LightForm {
    fn check(&self) -> Result<(), SceneError> {
        let center = match *self {
            Self::Rectangle { center, right, up } | Self::Disk { center, right, up } => {
                let (width, height) = (right.length(), up.length());
                let lengths =
                    width.is_finite() && height.is_finite() && width > 0.0 && height > 0.0;
                // A hundredth of a degree or so: more than rounding, less than anyone means.
                let upright = right.dot(up).abs() < 1e-4 * width * height;
                if !lengths || !upright {
                    return Err(SceneError::NotARectangle);
                }
                center
            }
            Self::Ball { center, radius } => {
                check_length(radius, "the radius of a ball")?;
                center
            }
            Self::Tube {
                center,
                along,
                radius,
            } => {
                check_length(along.length(), "the length of a tube")?;
                check_length(radius, "the radius of a tube")?;
                center
            }
        };
        if !center.is_finite() {
            return Err(SceneError::NotANumber {
                what: "the light's coordinates",
            });
        }
        Ok(())
    }
}

fn check_length(length: f32, what: &'static str) -> Result<(), SceneError> {
    if length > 0.0 && length.is_finite() {
        return Ok(());
    }
    Err(SceneError::OutOfRange {
        what,
        allowed: "above zero and finite",
    })
}

impl Light {
    pub(super) fn check(&self) -> Result<(), SceneError> {
        self.form.check()?;
        if !self.radiance.is_finite() {
            return Err(SceneError::NotANumber {
                what: "the light's colors",
            });
        }
        Ok(())
    }
}

#[cfg(test)]
pub(crate) mod known;
#[cfg(test)]
mod tests;
