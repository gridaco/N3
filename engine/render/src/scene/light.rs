use glam::{DVec3, Vec3};

use crate::SceneError;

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
}

impl LightForm {
    fn check(&self) -> Result<(), SceneError> {
        match *self {
            Self::Rectangle { center, right, up } => {
                let (width, height) = (right.length(), up.length());
                let lengths =
                    width.is_finite() && height.is_finite() && width > 0.0 && height > 0.0;
                // A hundredth of a degree or so: more than rounding, less than anyone means.
                let upright = right.dot(up).abs() < 1e-4 * width * height;
                if !center.is_finite() || !lengths || !upright {
                    return Err(SceneError::NotARectangle);
                }
            }
        }
        Ok(())
    }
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
