//! What a light gives to a point, worked out in double precision and without any shader.
//!
//! A light that is equally bright all over is known by its outline. Then sums over all the
//! directions it covers become sums over the edges, which have closed forms. Where only
//! some of a light arrives, small spots of its surface are summed up one by one.

use std::f64::consts::{PI, TAU};

use glam::{DMat3, DQuat, DVec2, DVec3, UVec2, Vec3, dvec2, dvec3, vec3};

use crate::{Beam, Light, LightForm, Scene, Texture};

/// The light of radiance one that a surface at `point` receives from what it can see of
/// the light. That is the part above the plane through the point.
pub(crate) fn received(form: &LightForm, point: DVec3, normal: DVec3) -> f64 {
    if let LightForm::Sun { direction, angle } = *form
        && f64::from(angle) > PI
    {
        // From the whole sky, take away a sun on the other side.
        let rest = LightForm::Sun {
            direction: -direction,
            angle: (TAU - f64::from(angle)) as f32,
        };
        return PI - received(&rest, point, normal);
    }
    // With this many corners, sums over an outline are right to a millionth. The edge of a
    // wide sun needs more, because the sky is not flat.
    let round = if matches!(form, LightForm::Sun { .. }) {
        1000
    } else {
        64
    };
    arriving(&above(&outline(form, point, round), normal)).dot(normal)
}

/// The same for a triangle that shines to both sides.
pub(crate) fn received_from(corners: [DVec3; 3], point: DVec3, normal: DVec3) -> f64 {
    let outline = corners.map(|corner| corner - point);
    arriving(&above(&outline, normal)).dot(normal).abs()
}

/// The light of radiance one that arrives from inside an outline: each direction, summed up.
/// Its share along a normal is what a matte surface receives.
///
/// Lambert's formula for polygons (1760): every edge adds half the angle it covers, along
/// the normal of the plane through the edge and the point.
pub(super) fn arriving(outline: &[DVec3]) -> DVec3 {
    edges(outline)
        .map(|(a, b)| {
            let across = a.cross(b);
            // An arccosine would be too coarse for lights that are far away.
            0.5 * across.length().atan2(a.dot(b)) * across.normalize_or_zero()
        })
        .sum()
}

/// How much of the sphere of directions lies inside an outline, triangle by triangle. After
/// Van Oosterom and Strackee, "The Solid Angle of a Plane Triangle" (1983).
pub(super) fn solid_angle(outline: &[DVec3]) -> f64 {
    let Some(first) = outline.first().map(|corner| corner.normalize()) else {
        return 0.0;
    };
    edges(outline)
        .map(|(b, c)| {
            let (b, c) = (b.normalize(), c.normalize());
            let volume = first.dot((b - first).cross(c - first));
            2.0 * volume.atan2(1.0 + first.dot(b) + b.dot(c) + c.dot(first))
        })
        .sum()
}

/// Whether a direction leads into an outline, which then goes around it once.
pub(crate) fn covers(outline: &[DVec3], direction: DVec3) -> bool {
    let turned: f64 = edges(outline)
        .map(|(a, b)| {
            let (a, b) = (a.reject_from(direction), b.reject_from(direction));
            let sine = a.cross(b).dot(direction) / direction.length();
            sine.atan2(a.dot(b))
        })
        .sum();
    turned > PI
}

/// The corners of a light as seen from a point, counted from there and against the clock.
/// None where it does not shine. Round edges get about as many corners as `round` says.
pub(crate) fn outline(form: &LightForm, point: DVec3, round: u32) -> Vec<DVec3> {
    match *form {
        LightForm::Rectangle { center, right, up } => {
            let to_center = center - point;
            let (right, up) = (0.5 * right.as_dvec3(), 0.5 * up.as_dvec3());
            if to_center.dot(up.cross(right)) >= 0.0 {
                return Vec::new();
            }
            [-right - up, right - up, right + up, up - right]
                .map(|corner| to_center + corner)
                .to_vec()
        }
        LightForm::Disk { center, right, up } => {
            let to_center = center - point;
            let (right, up) = (0.5 * right.as_dvec3(), 0.5 * up.as_dvec3());
            if to_center.dot(up.cross(right)) >= 0.0 {
                return Vec::new();
            }
            ring(to_center, right, up, round)
        }
        LightForm::Ball { center, radius } => {
            // The lines of sight that just touch the ball do so along a circle.
            let to_center = center - point;
            let (away, radius) = (to_center.length(), f64::from(radius));
            if away <= radius {
                return Vec::new();
            }
            let cosine = (1.0 - (radius / away).powi(2)).sqrt();
            let ahead = to_center / away;
            let right = ahead.any_orthonormal_vector();
            let up = ahead.cross(right);
            let radius = radius * cosine;
            ring(
                to_center * cosine * cosine,
                radius * right,
                radius * up,
                round,
            )
        }
        LightForm::Tube {
            center,
            along,
            radius,
        } => {
            let (half, radius) = (0.5 * along.as_dvec3(), f64::from(radius));
            let axis = half.normalize();
            let to_center = center - point;
            let ahead = to_center.reject_from_normalized(axis);
            let away = ahead.length();
            if away <= radius {
                return Vec::new();
            }
            let ahead = ahead / away;
            let aside = axis.cross(ahead);
            // From one side to the other along one end, and back along the other end. The
            // two lines in between just touch the tube.
            let side = (radius / away).acos();
            let near = |i: u32| {
                let turn = side * (2.0 * f64::from(i) / f64::from(round) - 1.0);
                to_center + radius * (turn.sin() * aside - turn.cos() * ahead)
            };
            let there = (0..=round).map(|i| near(i) - half);
            let back = (0..=round).rev().map(|i| near(i) + half);
            there.chain(back).collect()
        }
        LightForm::Sun { direction, angle } => {
            let ahead = -direction.as_dvec3().normalize();
            let (sine, cosine) = (0.5 * f64::from(angle)).sin_cos();
            let right = ahead.any_orthonormal_vector();
            let up = ahead.cross(right);
            ring(cosine * ahead, sine * right, sine * up, round)
        }
        LightForm::Dome { .. } => panic!("the whole sky has no outline"),
    }
}

/// How far along a line it meets a light, if it leads into the light's outline.
pub(crate) fn distance_to(form: &LightForm, start: DVec3, direction: DVec3) -> f64 {
    let round = |to_center: DVec3, direction: DVec3, radius: f32| {
        let (a, b) = (direction.length_squared(), direction.dot(to_center));
        let c = to_center.length_squared() - f64::from(radius).powi(2);
        // The first of two solutions, where the line goes in.
        (b - (b * b - a * c).sqrt()) / a
    };
    match *form {
        LightForm::Rectangle { center, right, up } | LightForm::Disk { center, right, up } => {
            let facing = up.as_dvec3().cross(right.as_dvec3());
            (center - start).dot(facing) / direction.dot(facing)
        }
        LightForm::Ball { center, radius } => round(center - start, direction, radius),
        LightForm::Tube {
            center,
            along,
            radius,
        } => {
            // Seen along its axis, the tube is a circle.
            let flat = |v: DVec3| v.reject_from(along.as_dvec3());
            round(flat(center - start), flat(direction), radius)
        }
        LightForm::Sun { .. } | LightForm::Dome { .. } => f32::MAX.into(),
    }
}

/// An ellipse as a polygon. Its corners are a little outside, so that it has the same area.
fn ring(center: DVec3, right: DVec3, up: DVec3, corners: u32) -> Vec<DVec3> {
    let step = TAU / f64::from(corners);
    let larger = (step / step.sin()).sqrt();
    (0..corners)
        .map(|i| {
            let at = larger * DVec2::from_angle(step * f64::from(i));
            center + at.x * right + at.y * up
        })
        .collect()
}

/// The part of an outline on the side of `normal`.
fn above(outline: &[DVec3], normal: DVec3) -> Vec<DVec3> {
    let mut kept = Vec::new();
    for (a, b) in edges(outline) {
        let (height_a, height_b) = (a.dot(normal), b.dot(normal));
        if height_a >= 0.0 {
            kept.push(a);
        }
        if (height_a >= 0.0) != (height_b >= 0.0) {
            kept.push(a.lerp(b, height_a / (height_a - height_b)));
        }
    }
    kept
}

fn edges(outline: &[DVec3]) -> impl Iterator<Item = (DVec3, DVec3)> {
    let next = outline.iter().cycle().skip(1);
    outline.iter().copied().zip(next.copied())
}

/// What a beam leaves of the light that travels in some direction, for red, green and blue.
/// The formulas are written the way USD's schema has them.
pub(crate) fn shaped(beam: &Beam, travels: DVec3) -> DVec3 {
    let cosine = travels.normalize().dot(beam.axis.as_dvec3().normalize());
    let off_axis = cosine.clamp(-1.0, 1.0).acos();
    let cutoff = f64::from(beam.cone);
    if off_axis > cutoff {
        return DVec3::ZERO;
    }
    let smooth_start = cutoff * (1.0 - f64::from(beam.softness));
    let mut smooth_step = 0.0;
    if off_axis > smooth_start {
        let x = (off_axis - smooth_start) / (cutoff - smooth_start);
        smooth_step = x * x * (3.0 - 2.0 * x);
    }
    let focus_factor = cosine.abs().powf(beam.focus.into());
    let focus_color = beam.focus_tint.as_dvec3().lerp(DVec3::ONE, focus_factor);
    (1.0 - smooth_step) * focus_color
}

/// A small piece of a light's surface.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Spot {
    pub place: DVec3,
    /// Where it shines to.
    facing: DVec3,
    area: f64,
}

/// The surface of a light in `steps` times `steps` pieces of the same size.
pub(crate) fn spots(form: &LightForm, steps: u32) -> Vec<Spot> {
    let flat = |center: DVec3, right: Vec3, up: Vec3, at: DVec2, share: f64| {
        let (right, up) = (right.as_dvec3(), up.as_dvec3());
        Spot {
            place: center + at.x * right + at.y * up,
            facing: up.cross(right).normalize(),
            area: share * up.cross(right).length(),
        }
    };
    let spot = |u: f64, v: f64| match *form {
        LightForm::Rectangle { center, right, up } => {
            flat(center, right, up, DVec2::new(u, v) - 0.5, 1.0)
        }
        LightForm::Disk { center, right, up } => {
            let at = 0.5 * u.sqrt() * DVec2::from_angle(TAU * v);
            flat(center, right, up, at, PI / 4.0)
        }
        LightForm::Ball { center, radius } => {
            // Between two heights, a ball has as much surface as the tube around it.
            let height = 2.0 * u - 1.0;
            let around = (1.0 - height * height).sqrt() * DVec2::from_angle(TAU * v);
            let facing = DVec3::new(around.x, height, around.y);
            Spot {
                place: center + f64::from(radius) * facing,
                facing,
                area: 2.0 * TAU * f64::from(radius).powi(2),
            }
        }
        LightForm::Tube {
            center,
            along,
            radius,
        } => {
            let along = along.as_dvec3();
            let (right, up) = along.normalize().any_orthonormal_pair();
            let around = DVec2::from_angle(TAU * v);
            let facing = around.x * right + around.y * up;
            Spot {
                place: center + (u - 0.5) * along + f64::from(radius) * facing,
                facing,
                area: TAU * f64::from(radius) * along.length(),
            }
        }
        LightForm::Sun { direction, angle } => {
            // Below half the sky, a disk that is very far away gives the same light.
            let direction = direction.as_dvec3().normalize();
            let (right, up) = direction.any_orthonormal_pair();
            let away = 1e6;
            let radius = away * (0.5 * f64::from(angle)).tan();
            let at = radius * u.sqrt() * DVec2::from_angle(TAU * v);
            Spot {
                place: -away * direction + at.x * right + at.y * up,
                facing: direction,
                area: PI * radius * radius,
            }
        }
        LightForm::Dome { .. } => panic!("the whole sky has no surface"),
    };
    let middle = |step: u32| (f64::from(step) + 0.5) / f64::from(steps);
    let pieces = f64::from(steps * steps);
    (0..steps * steps)
        .map(|i| spot(middle(i / steps), middle(i % steps)))
        .map(|spot| Spot {
            area: spot.area / pieces,
            ..spot
        })
        .collect()
}

impl Spot {
    /// The light of radiance one that a surface at `point` receives from this spot.
    pub(crate) fn gives(&self, point: DVec3, normal: DVec3) -> f64 {
        let way = point - self.place;
        let leaves = way.dot(self.facing).max(0.0);
        let arrives = (-way.dot(normal)).max(0.0);
        self.area * leaves * arrives / way.length_squared().powi(2)
    }
}

/// A sky with a picture.
#[derive(Debug, Clone)]
pub(crate) struct KnownDome {
    pub size: UVec2,
    /// Row by row from the top.
    pub colors: Vec<Vec3>,
    pub to_world: DMat3,
}

impl KnownDome {
    /// A picture whose pixels are given by their column and row.
    pub fn new(size: UVec2, color: impl Fn(u32, u32) -> Vec3) -> Self {
        let pixels = (0..size.y).flat_map(|y| (0..size.x).map(move |x| (x, y)));
        Self {
            size,
            colors: pixels.map(|(x, y)| color(x, y)).collect(),
            to_world: DMat3::IDENTITY,
        }
    }

    /// Colors that look random.
    pub fn colorful(size: UVec2) -> Self {
        let dice = |x: u32, y: u32| {
            let mixed = x.wrapping_mul(0x9e37_79b9) ^ y.wrapping_mul(0x85eb_ca6b);
            (mixed.wrapping_mul(0xc2b2_ae35) >> 12) as f32 / (1 << 20) as f32
        };
        Self::new(size, |x, y| {
            vec3(dice(x, y), dice(x + 1000, y), dice(x, y + 1000))
        })
    }

    /// The same with one very bright pixel in its upper half.
    pub fn sunny(size: UVec2, sun: Vec3) -> Self {
        let mut dome = Self::colorful(size);
        dome.colors[(size.y / 4 * size.x + size.x / 3) as usize] = sun;
        dome
    }

    /// Turned around an axis that is none of its own.
    pub fn turned(self, angle: f64) -> Self {
        let axis = dvec3(1.0, 2.0, -0.5).normalize();
        Self {
            to_world: DMat3::from_quat(DQuat::from_axis_angle(axis, angle)) * self.to_world,
            ..self
        }
    }

    /// Hands the picture to a scene, for a light that gives it as it is.
    pub fn light(&self, scene: &mut Scene) -> Light {
        let pixels: Vec<[f32; 4]> = self.colors.iter().map(|c| c.extend(1.0).into()).collect();
        let texture = Texture {
            size: self.size,
            format: wgpu::TextureFormat::Rgba32Float,
            bytes: bytemuck::cast_slice(&pixels),
        };
        Light {
            form: LightForm::Dome {
                picture: scene.add_texture(&texture).unwrap(),
                to_world: self.to_world.as_mat3(),
            },
            radiance: Vec3::ONE,
            beam: None,
            seen_by_camera: true,
        }
    }

    /// The color seen in a direction, blended between the four closest pixels.
    pub fn color(&self, direction: DVec3) -> DVec3 {
        let local = self.to_world.inverse() * direction.normalize();
        let longitude = local.x.atan2(local.z);
        let from_top = local.y.clamp(-1.0, 1.0).acos();
        let place = dvec2(0.5 - longitude / TAU, from_top / PI);
        let at = place * self.size.as_dvec2() - 0.5;
        let (low, share) = (at.floor(), at - at.floor());
        let pixel = |x: i64, y: i64| {
            let x = (low.x as i64 + x).rem_euclid(self.size.x.into());
            let y = (low.y as i64 + y).clamp(0, i64::from(self.size.y) - 1);
            self.colors[(y * i64::from(self.size.x) + x) as usize].as_dvec3()
        };
        let row = |y| pixel(0, y).lerp(pixel(1, y), share.x);
        row(0).lerp(row(1), share.y)
    }

    /// The light from everywhere, each direction multiplied by its `share` of it.
    pub fn sum(&self, share: impl Fn(DVec3) -> f64) -> DVec3 {
        // The middle of a pixel, where the blend changes, lies between two steps.
        let steps = self.size * 2 * (UVec2::splat(256) / self.size).max(UVec2::ONE);
        let step = dvec2(TAU, PI) / steps.as_dvec2();
        let mut sum = DVec3::ZERO;
        for y in 0..steps.y {
            let (sine, cosine) = ((f64::from(y) + 0.5) * step.y).sin_cos();
            for x in 0..steps.x {
                let around = DVec2::from_angle((f64::from(x) + 0.5) * step.x);
                let local = dvec3(sine * around.x, cosine, sine * around.y);
                let direction = self.to_world * local;
                sum += share(direction) * sine * self.color(direction);
            }
        }
        sum * step.element_product()
    }
}
