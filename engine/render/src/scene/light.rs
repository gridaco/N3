use std::f32::consts::{PI, TAU};

use glam::{DVec3, Mat3, Vec3};

use super::TextureId;
use crate::SceneError;
use crate::range::all_fit;

pub(super) mod tree;

/// How shaders find the light of a light. Goes behind [`super::SURFACE_SHADER`], because some
/// lights have pictures.
pub(crate) const SHADER: &str = concat!(
    include_str!("../shaders/light_tree.wgsl"),
    include_str!("../shaders/shape_trees.wgsl"),
    include_str!("../shaders/glowing_triangles.wgsl"),
    include_str!("../shaders/lights.wgsl"),
    include_str!("../shaders/flat_lights.wgsl"),
    include_str!("../shaders/round_lights.wgsl"),
    include_str!("../shaders/facings.wgsl"),
    include_str!("../shaders/dome.wgsl"),
    include_str!("../shaders/crossed_lights.wgsl"),
);

/// A ray may cross all of them, and no thread may be busy for too long.
pub(super) const MOST_LIGHTS: usize = 1 << 14;

/// Something that glows. To the camera it is a solid thing, as bright as `radiance` says. It
/// never casts a shadow.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Light {
    pub form: LightForm,
    /// How bright it looks, in nits, whatever its size. A larger light gives more light. The
    /// colors of a picture are multiplied by this.
    pub radiance: Vec3,
    /// `None` is equally bright in all directions.
    pub beam: Option<Beam>,
    pub seen_by_camera: bool,
}

/// Keeps the light of a lamp around an axis, by the rules of USD's `ShapingAPI`. From
/// outside of the beam, the lamp looks dark.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Beam {
    /// Where the beam points to.
    pub axis: Vec3,
    /// No light leaves farther away from the axis than this, in radians, from 0 to half a
    /// turn.
    pub cone: f32,
    /// How much of the cone fades out towards its edge, from 0 for a sharp edge to 1 for all
    /// of it.
    pub softness: f32,
    /// Weakens light by the cosine of its angle to the axis, raised to this power. 0 leaves
    /// it as it is, and more pulls it closer to the axis. Light backwards is weakened like
    /// light forwards.
    pub focus: f32,
    /// How much of the light stays where `focus` takes all of it away, for red, green and
    /// blue.
    pub focus_tint: Vec3,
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
    /// So far away that its light comes from the same directions everywhere. The camera sees
    /// it only where nothing else is, and its depth is [`f32::MAX`]. There it adds to the sky
    /// and to all other suns.
    Sun {
        /// The way its light travels.
        direction: Vec3,
        /// How wide it looks, in radians: half a degree for the real one, half a turn for
        /// half of the sky, and at most a whole turn.
        ///
        /// Light always comes from more than one direction, but a very narrow sun is as good
        /// as parallel light. A surface that faces it receives
        /// `radiance * PI * (angle / 2.0).sin().powi(2)`.
        angle: f32,
    },
    /// The whole sky, as a picture shows it. It is as far away as a sun and adds to
    /// everything else there, but to the camera it is not a thing: where only the sky is,
    /// nothing is seen.
    Dome {
        /// All directions, laid out like a map of the world. The middle is seen along +Z, the
        /// middle of the left half along +X, and the whole upper edge along +Y.
        picture: TextureId,
        /// Turns the picture, and may mirror it. The columns stand at right angles, and their
        /// lengths make no difference.
        to_world: Mat3,
    },
}

impl LightForm {
    fn check(&self) -> Result<(), SceneError> {
        let center = match *self {
            Self::Rectangle { center, right, up } | Self::Disk { center, right, up } => {
                if !are_upright((right, up)) {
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
            Self::Sun { direction, angle } => {
                check_length(direction.length(), "the length of a sun's direction")?;
                if !(angle > 0.0 && angle <= TAU && cone_size(angle).is_normal()) {
                    return Err(SceneError::OutOfRange {
                        what: "the angle of a sun",
                        allowed: "above zero and at most a whole turn",
                    });
                }
                DVec3::ZERO
            }
            Self::Dome { to_world, .. } => {
                let [x, y, z] = [to_world.x_axis, to_world.y_axis, to_world.z_axis];
                if ![(x, y), (y, z), (z, x)].into_iter().all(are_upright) {
                    return Err(SceneError::OutOfRange {
                        what: "the transform of a dome",
                        allowed: "made of three directions at right angles",
                    });
                }
                DVec3::ZERO
            }
        };
        if !all_fit(center.to_array()) {
            return Err(SceneError::NotFinite {
                what: "the light's coordinates".into(),
            });
        }
        Ok(())
    }
}

/// Whether two sides have a length and stand at a right angle. They may be off by a hundredth
/// of a degree or so: more than rounding, and less than anyone means.
fn are_upright((a, b): (Vec3, Vec3)) -> bool {
    let lengths = (a.length(), b.length());
    let upright = a.dot(b).abs() < 1e-4 * lengths.0 * lengths.1;
    is_length(lengths.0) && is_length(lengths.1) && upright
}

/// Shaders multiply lengths with each other, and the results have to fit as well.
fn is_length(length: f32) -> bool {
    length > 0.0 && (length * length).is_normal()
}

fn check_length(length: f32, what: &'static str) -> Result<(), SceneError> {
    if is_length(length) {
        return Ok(());
    }
    Err(SceneError::OutOfRange {
        what,
        allowed: "above zero and finite",
    })
}

/// How much of the sky a cone covers, from 0 to 2: 1 minus the cosine of half its angle. As
/// a difference it would lose the digits of narrow cones.
pub(super) fn cone_size(angle: f32) -> f32 {
    (2.0 * (0.25 * f64::from(angle)).sin().powi(2)) as f32
}

impl Beam {
    fn check(&self) -> Result<(), SceneError> {
        check_length(self.axis.length(), "the length of a beam's axis")?;
        for (what, value, most, allowed) in [
            ("the cone of a beam", self.cone, PI, "from 0 to half a turn"),
            ("the softness of a beam", self.softness, 1.0, "from 0 to 1"),
            (
                "the focus of a beam",
                self.focus,
                f32::MAX,
                "finite and not below 0",
            ),
        ] {
            if !(0.0..=most).contains(&value) {
                return Err(SceneError::OutOfRange { what, allowed });
            }
        }
        if !self.focus_tint.is_finite() {
            return Err(SceneError::NotFinite {
                what: "the beam's colors".into(),
            });
        }
        Ok(())
    }
}

impl Light {
    pub(super) fn picture(&self) -> Option<TextureId> {
        match self.form {
            LightForm::Dome { picture, .. } => Some(picture),
            _ => None,
        }
    }

    pub(super) fn check(&self) -> Result<(), SceneError> {
        self.form.check()?;
        if let Some(beam) = &self.beam {
            beam.check()?;
        }
        if !self.radiance.is_finite() {
            return Err(SceneError::NotFinite {
                what: "the light's colors".into(),
            });
        }
        Ok(())
    }
}

#[cfg(test)]
pub(crate) mod known;
#[cfg(test)]
mod tests;
