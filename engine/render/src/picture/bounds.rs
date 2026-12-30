//! Projected bounds for deliberate through-surface selection. Visible selection
//! uses the picture's first hits instead.

use glam::{DVec2, DVec3, Vec2};

use super::{ObjectId, Picture, Scene, Seen};
use crate::{Camera, Projection};

impl Picture {
    /// Objects the camera can see, even if they are outside the frame or behind
    /// other surfaces. Honors both scene roles and this picture's isolation.
    pub fn camera_objects<'a>(&'a self, scene: &'a Scene) -> impl Iterator<Item = ObjectId> + 'a {
        scene
            .camera_objects()
            .filter(|&id| self.left_out.allows(Seen::Object(id)))
    }

    /// Like [`Self::camera_objects`], within a rectangle from (0,0) at the
    /// upper left to (1,1) at the lower right. Test projected bounding boxes,
    /// including covered objects. Empty space inside a box counts too.
    pub fn objects_in<'a>(
        &'a self,
        scene: &'a Scene,
        low: Vec2,
        high: Vec2,
    ) -> impl Iterator<Item = ObjectId> + 'a {
        let low = low.max(Vec2::ZERO).as_dvec2();
        let high = high.min(Vec2::ONE).as_dvec2();
        let to_eye = self.camera.to_world.inverse();
        self.camera_objects(scene).filter(move |&id| {
            if !low.cmplt(high).all() {
                return false;
            }
            let Ok(bounds) = scene.bounds_of(id) else {
                return false;
            };
            let corners = std::array::from_fn(|i| {
                let point = DVec3::new(
                    if i & 1 == 0 {
                        bounds.low.x
                    } else {
                        bounds.high.x
                    },
                    if i & 2 == 0 {
                        bounds.low.y
                    } else {
                        bounds.high.y
                    },
                    if i & 4 == 0 {
                        bounds.low.z
                    } else {
                        bounds.high.z
                    },
                );
                to_eye.transform_point3(point)
            });
            overlaps(&self.camera, corners, low, high)
        })
    }
}

fn overlaps(camera: &Camera, corners: [DVec3; 8], low: DVec2, high: DVec2) -> bool {
    let perspective = camera.projection == Projection::Perspective;
    let near = f64::from(camera.near).max(if perspective { f64::MIN_POSITIVE } else { 0. });
    let far = f64::from(camera.far);
    let origin = camera.window_low.as_dvec2();
    let window = camera.window_high.as_dvec2() - origin;
    let mut min = DVec2::INFINITY;
    let mut max = DVec2::NEG_INFINITY;
    let mut include = |p: DVec3, depth: f64| {
        let xy = if perspective {
            p.truncate() / depth
        } else {
            p.truncate()
        };
        let at = (xy - origin) / window;
        let at = DVec2::new(at.x, 1. - at.y);
        min = min.min(at);
        max = max.max(at);
    };
    // A box crossing a clip plane can have all eight corners outside the
    // depth range. Include intersections along its twelve edges as well.
    for (i, &p) in corners.iter().enumerate() {
        let z = -p.z;
        if (near..=far).contains(&z) {
            include(p, z);
        }
        for axis in [1, 2, 4] {
            if i & axis != 0 {
                continue;
            }
            let q = corners[i | axis];
            let other = -q.z;
            for depth in [near, far] {
                if z.min(other) < depth && depth < z.max(other) {
                    include(p.lerp(q, (depth - z) / (other - z)), depth);
                }
            }
        }
    }
    min.cmple(high).all() && max.cmpge(low).all()
}
