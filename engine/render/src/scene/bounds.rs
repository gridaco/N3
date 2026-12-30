use glam::{DAffine3, DVec3, Vec3};

use super::{ObjectId, Scene};
use crate::Rays;
use crate::SceneError;

/// The smallest box around something, with its sides along the axes.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Bounds {
    pub low: DVec3,
    pub high: DVec3,
}

impl Bounds {
    /// `None` when there are no points.
    pub(super) fn of_points(points: &[Vec3]) -> Option<Self> {
        let boxes = points.iter().map(|point| Self {
            low: point.as_dvec3(),
            high: point.as_dvec3(),
        });
        boxes.reduce(Self::and)
    }

    pub fn center(&self) -> DVec3 {
        (self.low + self.high) / 2.0
    }

    /// Of the ball around the box.
    pub fn radius(&self) -> f64 {
        self.low.distance(self.high) / 2.0
    }

    pub(crate) fn meets(&self, other: &Self) -> bool {
        self.low.cmple(other.high).all() && other.low.cmple(self.high).all()
    }

    /// The box around both.
    pub fn and(self, other: Self) -> Self {
        Self {
            low: self.low.min(other.low),
            high: self.high.max(other.high),
        }
    }

    /// The box around this one after it was turned.
    fn placed(&self, to_world: &DAffine3) -> Self {
        let center = to_world.transform_point3(self.center());
        let half = to_world.matrix3.abs() * ((self.high - self.low) / 2.0);
        Self {
            low: center - half,
            high: center + half,
        }
    }
}

impl Scene {
    pub(crate) fn camera_objects(&self) -> impl Iterator<Item = ObjectId> {
        self.objects.things.iter().filter_map(|(key, entry)| {
            entry
                .role
                .seen_by
                .contains(Rays::CAMERA)
                .then_some(ObjectId(key))
        })
    }

    /// The box around all objects. Lights do not count. `None` in an empty scene.
    pub fn bounds(&self) -> Option<Bounds> {
        let ids = self.objects.things.iter().map(|(key, _)| ObjectId(key));
        ids.map(|id| self.bounds_of(id).expect("it was just there"))
            .reduce(Bounds::and)
    }

    /// The box around one object, or a little more when the object is turned.
    pub fn bounds_of(&self, id: ObjectId) -> Result<Bounds, SceneError> {
        let object = self.object(id).ok_or(SceneError::Unknown("object"))?;
        let shape = self.shapes.things.get(object.shape.0);
        let shape = &shape.expect("what an object uses stays in the scene").thing;
        Ok(shape.bounds.placed(&object.to_world))
    }
}

#[cfg(test)]
mod tests {
    use glam::{DQuat, dvec3, vec3};

    use super::*;

    #[test]
    fn a_turned_box_still_fits() {
        let points = [vec3(1.0, 2.0, 3.0), vec3(3.0, 3.0, 5.0)];
        let bounds = Bounds::of_points(&points).unwrap();
        assert_eq!(bounds.center(), dvec3(2.0, 2.5, 4.0));
        assert_eq!(bounds.radius(), 1.5);

        // A quarter turn around Y swaps width and depth, and the box lies elsewhere.
        let quarter = DQuat::from_rotation_y(std::f64::consts::FRAC_PI_2);
        let to_world = DAffine3::from_rotation_translation(quarter, dvec3(10.0, 0.0, 0.0));
        let turned = bounds.placed(&to_world);
        let expected = Bounds {
            low: dvec3(13.0, 2.0, -3.0),
            high: dvec3(15.0, 3.0, -1.0),
        };
        assert!(turned.low.abs_diff_eq(expected.low, 1e-9), "{turned:?}");
        assert!(turned.high.abs_diff_eq(expected.high, 1e-9), "{turned:?}");
        assert_eq!(Bounds::of_points(&[]), None);
    }
}
