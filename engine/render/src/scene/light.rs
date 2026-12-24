use glam::{DVec3, Vec3};

use crate::SceneError;

/// An even, one-sided glowing rectangle. To the camera it is a solid thing, as bright as
/// `radiance` says. From behind it is not there, and it never casts a shadow.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RectangleLight {
    pub center: DVec3,
    /// From the left edge to the right one.
    pub right: Vec3,
    /// From the bottom edge to the top one, at a right angle to `right`. The light
    /// shines to the side of `up.cross(right)`.
    pub up: Vec3,
    /// Brightness seen from the front, whatever the size.
    pub radiance: Vec3,
    pub seen_by_camera: bool,
}

impl RectangleLight {
    pub(super) fn check(&self) -> Result<(), SceneError> {
        let (width, height) = (self.right.length(), self.up.length());
        let lengths = width.is_finite() && height.is_finite() && width > 0.0 && height > 0.0;
        // A hundredth of a degree or so: more than rounding, less than anyone means.
        let upright = self.right.dot(self.up).abs() < 1e-4 * width * height;
        if !self.center.is_finite() || !lengths || !upright {
            return Err(SceneError::NotARectangle);
        }
        if !self.radiance.is_finite() {
            return Err(SceneError::NotANumber {
                what: "the light's colors",
            });
        }
        Ok(())
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use glam::{Vec2, dvec3, vec2, vec3};

    use super::*;
    use crate::gpu::testing::{ask, test_gpu};
    use crate::scene::{Key, tables::LightRow};

    /// The light of radiance one that arrives at `point`: each direction the rectangle
    /// covers, summed up. Its share along a normal is what a matte surface receives.
    ///
    /// Lambert's formula for polygons (1760): every edge adds half the angle it covers, along
    /// the normal of the plane through the edge and the point.
    pub(crate) fn arriving(light: &RectangleLight, point: DVec3) -> DVec3 {
        let (right, up) = (0.5 * light.right.as_dvec3(), 0.5 * light.up.as_dvec3());
        if (point - light.center).dot(up.cross(right)) <= 0.0 {
            return DVec3::ZERO;
        }
        let corners = [-right - up, right - up, right + up, up - right]
            .map(|corner| (light.center + corner - point).normalize());
        let edges = (0..4).map(|i| (corners[i], corners[(i + 1) % 4]));
        edges
            .map(|(a, b)| 0.5 * a.angle_between(b) * a.cross(b).normalize())
            .sum()
    }

    /// How much of the sphere of directions around `point` the light covers.
    fn solid_angle(light: &RectangleLight, point: DVec3) -> f64 {
        let (right, up) = (light.right.as_dvec3(), light.up.as_dvec3());
        let to_center = light.center - point;
        let height = -to_center.dot(up.cross(right).normalize());
        if height <= 0.0 {
            return 0.0;
        }
        let part = |x: f64, y: f64| {
            let x = to_center.dot(right.normalize()) + x * right.length();
            let y = to_center.dot(up.normalize()) + y * up.length();
            (x * y).atan2(height * (x * x + y * y + height * height).sqrt())
        };
        part(0.5, 0.5) - part(-0.5, 0.5) - part(0.5, -0.5) + part(-0.5, -0.5)
    }

    /// Matches `Question` in the shader below.
    #[derive(Debug, Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
    #[repr(C)]
    struct Question {
        light: LightRow,
        position: Vec3,
        padding: u32,
        u: Vec2,
        padding_too: Vec2,
    }

    /// Matches `Answer` in the shader below.
    #[derive(Debug, Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
    #[repr(C)]
    struct Answer {
        direction: Vec3,
        distance: f32,
        density: f32,
        density_again: f32,
        crossed: f32,
        padding: u32,
    }

    /// Any name will do here.
    const NAME: Key = Key {
        index: 0,
        serial: 1,
    };

    const QUESTION: &str = "
struct Question { light: Light, position: vec3f, padding: u32, u: vec2f, padding_too: vec2f }
struct Answer { direction: vec3f, distance: f32, density: f32, density_again: f32, crossed: f32, padding: u32 }

fn answer(q: Question) -> Answer {
    let towards = point_on_light(q.light, q.position, q.u);
    let crossed = cross_light(q.light, q.position, towards.direction);
    let again = light_density(q.light, q.position, towards.direction, crossed);
    return Answer(towards.direction, towards.distance, towards.density, again, crossed, 0u);
}
";

    /// Points on a light must be spread the way their densities say. Then sums over them
    /// give the known answers.
    #[test]
    fn points_on_a_light_are_spread_evenly() {
        let light = |center, right, up| RectangleLight {
            center,
            right,
            up,
            radiance: Vec3::ONE,
            seen_by_camera: true,
        };
        let table = light(dvec3(0.0, 0.5, 0.0), 1.5 * Vec3::Z, 2.0 * Vec3::X);
        let leaning = light(dvec3(-1.0, 2.0, 0.0), Vec3::Z, vec3(1.0, 1.0, 0.0));
        let cases = [
            ("right below", table, dvec3(0.0, 0.0, 0.0)),
            ("off to one side", table, dvec3(3.0, 0.1, -2.0)),
            ("below an edge", table, dvec3(1.0, 0.0, 0.0)),
            ("almost touching", table, dvec3(0.3, 0.499, 0.2)),
            ("a leaning light", leaning, dvec3(0.5, 0.0, 0.7)),
            (
                "far and small",
                light(dvec3(1.0, 40.0, 0.0), 0.1 * Vec3::Z, 0.1 * Vec3::X),
                dvec3(0.0, 0.0, 3.0),
            ),
            (
                "far and large",
                light(dvec3(1.0, 40.0, 0.0), 3.0 * Vec3::Z, 2.0 * Vec3::X),
                dvec3(0.0, 0.0, 3.0),
            ),
            (
                "a thin strip",
                light(dvec3(0.0, 1.0, 0.0), 0.001 * Vec3::Z, 2.0 * Vec3::X),
                dvec3(0.2, 0.0, 0.1),
            ),
        ];
        const SIDE: u32 = 64;
        for (name, light, point) in cases {
            let questions: Vec<Question> = (0..SIDE * SIDE)
                .map(|i| Question {
                    light: LightRow::new(NAME, &light, point),
                    position: Vec3::ZERO,
                    padding: 0,
                    u: vec2((i % SIDE) as f32 + 0.5, (i / SIDE) as f32 + 0.5) / SIDE as f32,
                    padding_too: Vec2::ZERO,
                })
                .collect();
            let shader = [include_str!("../shaders/lights.wgsl"), QUESTION];
            let answers: Vec<Answer> = ask(&test_gpu(), &shader, &[], |_| {}, &questions);
            let mut covered = 0.0;
            let mut arrived = DVec3::ZERO;
            for answer in &answers {
                let near = |a: f32, b: f32, share: f32| (a - b).abs() <= share * a.abs();
                assert!(
                    near(answer.distance, answer.crossed, 1e-3),
                    "{name}: points beside the light: {answer:?}"
                );
                assert!(
                    near(answer.density, answer.density_again, 1e-3),
                    "{name}: two densities for one direction: {answer:?}"
                );
                let share = 1.0 / (f64::from(answer.density) * answers.len() as f64);
                covered += share;
                arrived += share * answer.direction.as_dvec3();
            }
            let right = solid_angle(&light, point);
            let off = (covered / right - 1.0).abs();
            assert!(off < 1e-3, "{name}: covers {covered} instead of {right}");
            let right = arriving(&light, point);
            let off = arrived.distance(right) / right.length();
            assert!(off < 1e-3, "{name}: {arrived} arrives instead of {right}");
        }
    }

    #[test]
    fn a_light_gives_nothing_behind_it() {
        let light = RectangleLight {
            center: dvec3(0.0, 1.0, 0.0),
            right: Vec3::Z,
            up: Vec3::X,
            radiance: Vec3::ONE,
            seen_by_camera: true,
        };
        let question = Question {
            light: LightRow::new(NAME, &light, DVec3::ZERO),
            position: vec3(0.0, 2.0, 0.0),
            padding: 0,
            u: Vec2::splat(0.5),
            padding_too: Vec2::ZERO,
        };
        let shader = [include_str!("../shaders/lights.wgsl"), QUESTION];
        let answers: Vec<Answer> = ask(&test_gpu(), &shader, &[], |_| {}, &[question]);
        assert_eq!(answers[0].density, 0.0);
    }
}
