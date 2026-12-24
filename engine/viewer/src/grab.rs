//! Moving something with the hand.

use glam::{DAffine3, DVec3, dvec3};

/// Something that hangs on the hand by the point where it was grabbed.
///
/// It moves parallel to the floor. When the floor is seen almost from the side, a small
/// movement of the hand would throw it far away. Then it moves as if on a wall that faces
/// the camera: up, down and sideways.
///
/// A line of sight is where it starts and how far it goes for each meter ahead, as
/// [`View::sight`](crate::view::View::sight) has it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Grab {
    /// Where the thing was.
    start: DAffine3,
    /// The point of it that was grabbed.
    point: DVec3,
    /// Straight out of the floor or the wall it moves along.
    away: DVec3,
    /// How many meters ahead it can go.
    farthest: f64,
}

/// Below this slope the floor counts as seen from the side. It is about six degrees.
const FLAT: f64 = 0.1;

/// Near the horizon every pixel is a long way. This many times as far away as before is
/// where one movement ends.
const LONGEST: f64 = 10.0;

impl Grab {
    /// `sight` met the thing `depth` meters ahead.
    pub fn new(start: DAffine3, (eye, ahead): (DVec3, DVec3), depth: f64) -> Self {
        let gaze = ahead.normalize();
        let is_flat = gaze.y.abs() < FLAT;
        Self {
            start,
            point: eye + ahead * depth,
            away: if is_flat {
                dvec3(gaze.x, 0.0, gaze.z).normalize()
            } else {
                DVec3::Y
            },
            farthest: LONGEST * depth,
        }
    }

    /// Where the thing is when the hand points along another line of sight. `None` when
    /// the hand points above the horizon, or too close to it.
    pub fn follow(&self, (eye, ahead): (DVec3, DVec3)) -> Option<DAffine3> {
        let depth = (self.point - eye).dot(self.away) / ahead.dot(self.away);
        let by = eye + ahead * depth - self.point;
        (depth > 0.0 && depth < self.farthest).then(|| DAffine3::from_translation(by) * self.start)
    }
}

#[cfg(test)]
mod tests {
    use glam::{DQuat, UVec2, dvec2, uvec2};
    use n3_render::{Camera, Projection};

    use super::*;
    use crate::view::View;

    const SIZE: UVec2 = uvec2(300, 200);

    /// Looks down by an angle from two meters above the floor.
    fn view(down: f64, projection: Projection) -> View {
        let turned = DQuat::from_rotation_y(0.4) * DQuat::from_rotation_x(-down);
        let to_world = DAffine3::from_rotation_translation(turned, dvec3(1.0, 2.0, 3.0));
        View::new(Camera::centered(to_world, projection, 0.5, 1.5), 1.0)
    }

    fn turned_thing() -> DAffine3 {
        DAffine3::from_rotation_translation(DQuat::from_rotation_x(0.3), dvec3(5.0, 6.0, 7.0))
    }

    #[test]
    fn what_was_grabbed_stays_in_the_hand_and_at_its_height() {
        for projection in [Projection::Perspective, Projection::Parallel] {
            let view = view(0.5, projection);
            let (from, to) = (dvec2(0.5, 0.6), dvec2(0.7, 0.4));
            let (eye, ahead) = view.sight(from, SIZE);
            let grabbed = eye + ahead * 3.0;
            let start = turned_thing();
            let grab = Grab::new(start, (eye, ahead), 3.0);
            let still = grab.follow((eye, ahead)).unwrap();
            assert!((still.translation - start.translation).length() < 1e-12);

            let (eye, ahead) = view.sight(to, SIZE);
            let moved = grab.follow((eye, ahead)).unwrap();
            let by = moved.translation - start.translation;
            assert_eq!(moved.matrix3, start.matrix3);
            assert!(by.y.abs() < 1e-12 && by.length() > 0.1, "{by}");
            let aside = (grabbed + by - eye).normalize().cross(ahead.normalize());
            assert!(aside.length() < 1e-12, "{aside}");
        }
    }

    #[test]
    fn seen_from_the_side_it_moves_up_and_down() {
        let view = view(0.0, Projection::Perspective);
        let grab = Grab::new(turned_thing(), view.sight(dvec2(0.5, 0.5), SIZE), 3.0);
        let moved = grab.follow(view.sight(dvec2(0.5, 0.25), SIZE)).unwrap();
        let by = moved.translation - turned_thing().translation;
        // A quarter of the picture is a sixth of a meter for each meter ahead.
        assert!((by - dvec3(0.0, 0.5, 0.0)).length() < 1e-6, "{by}");
    }

    #[test]
    fn it_does_not_fly_to_the_horizon() {
        let view = view(0.2, Projection::Perspective);
        let grab = Grab::new(turned_thing(), view.sight(dvec2(0.5, 0.9), SIZE), 3.0);
        // The horizon is a fifth of the picture below its top.
        assert!(grab.follow(view.sight(dvec2(0.5, 0.5), SIZE)).is_some());
        assert_eq!(grab.follow(view.sight(dvec2(0.5, 0.21), SIZE)), None);
        assert_eq!(grab.follow(view.sight(dvec2(0.5, 0.0), SIZE)), None);
    }
}
