//! Spheres, cubes, cylinders, cones, capsules and planes, made of triangles.
//!
//! USD gives these as a few numbers and describes the exact surface. They are cut finely
//! enough that nobody sees the difference.

use std::f64::consts::{FRAC_PI_2, PI, TAU};

use glam::{DVec2, DVec3, Vec3, dvec2, dvec3};

use crate::bridge::Solid;
use crate::scene::{Shape, Values};

/// Straight lines around a circle. In the middle of a line the circle is 0.03% of the
/// radius away. On a ball, where the lines run both ways, it is 0.06%.
const AROUND: usize = 128;

/// Whether its numbers make sense. USD does not say what a radius below zero would mean.
pub fn has_lengths(solid: &Solid) -> bool {
    [
        solid.size,
        solid.height,
        solid.radius_top,
        solid.radius_bottom,
        solid.width,
        solid.length,
    ]
    .iter()
    .all(|&length| length >= 0.0 && length.is_finite())
}

/// Whether there is anything to see of it.
pub fn has_area(shape: &Shape) -> bool {
    shape.triangles.iter().any(|triangle| {
        let [a, b, c] = triangle.map(|point| shape.points[point as usize]);
        (b - a).cross(c - a) != Vec3::ZERO
    })
}

/// Makes the triangles of a solid. `kind` is Hydra's word for it.
pub fn triangles(kind: &str, solid: &Solid) -> Shape {
    let half = solid.height / 2.0;
    let mut shape = match kind {
        "sphere" => around_z(&[ball(solid.radius_top, 0.0, -FRAC_PI_2, FRAC_PI_2)]),
        "cylinder" | "cone" => {
            let (bottom, top) = (
                dvec2(solid.radius_bottom, -half),
                dvec2(solid.radius_top, half),
            );
            around_z(&[
                straight(dvec2(0.0, -half), bottom),
                straight(bottom, top),
                straight(top, dvec2(0.0, half)),
            ])
        }
        "capsule" => around_z(&[capsule(solid.radius_bottom, solid.radius_top, half)]),
        "cube" => cube(solid.size),
        "plane" => return plane(solid),
        _ => unreachable!("`{kind}` is not a solid"),
    };
    turn(&mut shape, &solid.axis);
    shape
}

/// A point on the outline of a round shape, before it is spun around the axis.
struct Ring {
    /// Distance from the axis, and place along it.
    at: DVec2,
    normal: DVec2,
}

/// A straight line in the outline, which gives a cylinder, a cone or a flat disc.
fn straight(from: DVec2, to: DVec2) -> Vec<Ring> {
    let along = to - from;
    let normal = dvec2(along.y, -along.x).normalize_or_zero();
    // A line without length, such as the tip of a cone, has no surface.
    if normal == DVec2::ZERO {
        Vec::new()
    } else {
        [from, to].map(|at| Ring { at, normal }).into()
    }
}

/// The outline of a ball from one latitude to another.
fn ball(radius: f64, center: f64, from: f64, to: f64) -> Vec<Ring> {
    let steps = ((to - from) / (TAU / AROUND as f64)).ceil() as usize;
    (0..=steps)
        .map(|step| {
            let part = step as f64 / steps as f64;
            let latitude = from * (1.0 - part) + to * part;
            // At the poles the cosine is not quite zero, but the point is on the axis.
            let normal = if latitude.abs() == FRAC_PI_2 {
                dvec2(0.0, latitude.signum())
            } else {
                DVec2::from_angle(latitude)
            };
            Ring {
                at: dvec2(0.0, center) + radius * normal,
                normal,
            }
        })
        .collect()
}

/// Two balls and the straight side that touches both. When their radii differ, each ball
/// is a little larger than its end of the side, so that the surface has no edge there.
fn capsule(bottom: f64, top: f64, half: f64) -> Vec<Ring> {
    if half == 0.0 {
        // No side. USD's own drawing code then takes half balls, whatever their radii.
        return [
            ball(bottom, 0.0, -FRAC_PI_2, 0.0),
            ball(top, 0.0, 0.0, FRAC_PI_2),
        ]
        .into_iter()
        .flatten()
        .collect();
    }
    let slope = (bottom - top) / (2.0 * half);
    let larger = slope.hypot(1.0);
    let seam = slope.atan();
    let mut outline = ball(bottom * larger, -half - slope * bottom, -FRAC_PI_2, seam);
    outline.extend(ball(top * larger, half - slope * top, seam, FRAC_PI_2));
    outline
}

/// Spins outlines around the Z axis. They run from the bottom to the top. Each is smooth
/// in itself, and there is an edge from one to the next.
fn around_z(outlines: &[Vec<Ring>]) -> Shape {
    let mut points = Vec::new();
    let mut normals = Vec::new();
    let mut triangles = Vec::new();
    for outline in outlines {
        for (place, ring) in outline.iter().enumerate() {
            let on_axis = ring.at.x == 0.0;
            let below = place.checked_sub(1).map(|below| &outline[below]);
            if let Some(below) = below.filter(|below| below.at != ring.at) {
                let (low, high) = ((points.len() - AROUND) as u32, points.len() as u32);
                for this in 0..AROUND as u32 {
                    let next = (this + 1) % AROUND as u32;
                    if below.at.x != 0.0 {
                        triangles.push([
                            low + this,
                            low + next,
                            high + if on_axis { this } else { next },
                        ]);
                    }
                    if !on_axis {
                        triangles.push([low + this, high + next, high + this]);
                    }
                }
            }
            for step in 0..AROUND {
                let angle = TAU * step as f64 / AROUND as f64;
                points.push(spin(ring.at, angle).as_vec3());
                // A tip has a point for each triangle, whose normal is in the triangle's middle.
                let to_middle = if on_axis { PI / AROUND as f64 } else { 0.0 };
                normals.push(spin(ring.normal, angle + to_middle).as_vec3());
            }
        }
    }
    Shape {
        curves: None,
        points,
        triangles,
        normals: Some(Values::Points(normals)),
        named: Vec::new(),
    }
}

fn spin(outline: DVec2, angle: f64) -> DVec3 {
    dvec3(outline.x * angle.cos(), outline.x * angle.sin(), outline.y)
}

fn cube(size: f64) -> Shape {
    let half = (size / 2.0) as f32;
    let side = |bit: usize| if bit == 0 { -half } else { half };
    let points = (0..8)
        .map(|i| Vec3::new(side(i & 1), side(i & 2), side(i & 4)))
        .collect();
    let faces = [
        [0, 4, 6, 2],
        [1, 3, 7, 5],
        [0, 1, 5, 4],
        [2, 6, 7, 3],
        [0, 2, 3, 1],
        [4, 5, 7, 6],
    ];
    let triangles = faces
        .iter()
        .flat_map(|&[a, b, c, d]| [[a, b, c], [a, c, d]])
        .collect();
    Shape {
        curves: None,
        points,
        triangles,
        normals: None,
        named: Vec::new(),
    }
}

fn plane(solid: &Solid) -> Shape {
    // USD's table: which way width and length run for each axis.
    let (width, length) = match solid.axis.as_str() {
        "X" => (DVec3::Z, DVec3::Y),
        "Y" => (DVec3::X, DVec3::Z),
        _ => (DVec3::X, DVec3::Y),
    };
    let (width, length) = (width * solid.width / 2.0, length * solid.length / 2.0);
    let points = [
        -width - length,
        width - length,
        width + length,
        length - width,
    ]
    .map(DVec3::as_vec3);
    // Along X and Y the table is left-handed, and the front would face backwards.
    let triangles = match solid.axis.as_str() {
        "X" | "Y" => vec![[0, 2, 1], [0, 3, 2]],
        _ => vec![[0, 1, 2], [0, 2, 3]],
    };
    Shape {
        curves: None,
        points: points.into(),
        triangles,
        normals: None,
        named: Vec::new(),
    }
}

/// Turns a shape around Z into one around another axis.
fn turn(shape: &mut Shape, axis: &str) {
    let turned: fn(Vec3) -> Vec3 = match axis {
        "X" => |v| Vec3::new(v.z, v.x, v.y),
        "Y" => |v| Vec3::new(v.y, v.z, v.x),
        _ => return,
    };
    let normals = match &mut shape.normals {
        Some(Values::Points(normals)) => normals.as_mut_slice(),
        _ => &mut [],
    };
    for vector in shape.points.iter_mut().chain(normals) {
        *vector = turned(*vector);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn corners(shape: &Shape) -> impl Iterator<Item = [Vec3; 3]> {
        shape
            .triangles
            .iter()
            .map(|triangle| triangle.map(|point| shape.points[point as usize]))
    }

    fn area(shape: &Shape) -> f64 {
        corners(shape)
            .map(|[a, b, c]| f64::from((b - a).cross(c - a).length()) / 2.0)
            .sum()
    }

    /// Adds up only when the surface is closed and everything faces outside.
    fn volume(shape: &Shape) -> f64 {
        corners(shape)
            .map(|corners| corners.map(Vec3::as_dvec3))
            .map(|[a, b, c]| a.dot(b.cross(c)) / 6.0)
            .sum()
    }

    fn extent(shape: &Shape) -> [Vec3; 2] {
        [
            shape.points.iter().copied().reduce(Vec3::min).unwrap(),
            shape.points.iter().copied().reduce(Vec3::max).unwrap(),
        ]
    }

    fn close(found: f64, exact: f64) {
        // Twice the largest distance from the true surface, for shapes about one unit in size.
        assert!(
            (found - exact).abs() < 2e-3 * exact,
            "{found} instead of {exact}"
        );
    }

    /// The normals stand upright on the triangles, except where they bend with the surface.
    fn check_normals(shape: &Shape, largest_bend: f32) {
        let Some(Values::Points(normals)) = &shape.normals else {
            panic!("no normals")
        };
        assert_eq!(normals.len(), shape.points.len());
        for (triangle, [a, b, c]) in shape.triangles.iter().zip(corners(shape)) {
            let flat = (b - a).cross(c - a).normalize();
            for point in triangle {
                let normal = normals[*point as usize];
                assert!((normal.length() - 1.0).abs() < 1e-6);
                assert!(
                    normal.angle_between(flat) < largest_bend,
                    "{normal} on {flat}"
                );
            }
        }
    }

    const STEP: f32 = std::f32::consts::TAU / AROUND as f32;

    #[test]
    fn a_sphere_is_round() {
        let shape = triangles(
            "sphere",
            &Solid {
                radius_top: 2.0,
                ..Default::default()
            },
        );
        close(volume(&shape), 4.0 / 3.0 * PI * 8.0);
        close(area(&shape), 4.0 * PI * 4.0);
        assert_eq!(extent(&shape), [Vec3::splat(-2.0), Vec3::splat(2.0)]);
        check_normals(&shape, 1.5 * STEP);
        // The promise: nowhere is it off by more than a thousandth of the radius.
        let deepest = corners(&shape)
            .map(|[a, b, c]| (b - a).cross(c - a).normalize().dot(a))
            .fold(f32::MAX, f32::min);
        assert!(deepest > 2.0 * 0.999, "{deepest}");
    }

    #[test]
    fn solids_need_sizes() {
        let area = |kind: &str, solid: &Solid| {
            assert!(has_lengths(solid));
            has_area(&triangles(kind, solid))
        };
        let nothing = Solid::default();
        let tall = Solid {
            height: 2.0,
            width: 2.0,
            ..Default::default()
        };
        for kind in ["sphere", "cube", "cylinder", "cone", "capsule", "plane"] {
            assert!(!area(kind, &nothing), "{kind}");
            assert!(!area(kind, &tall), "{kind}");
        }
        // Without height, a cylinder is still a disc.
        let mut disc = Solid {
            radius_top: 1.0,
            radius_bottom: 1.0,
            ..Default::default()
        };
        assert!(area("cylinder", &disc));
        disc.radius_top = -1.0;
        assert!(!has_lengths(&disc));
        disc.radius_top = f64::NAN;
        assert!(!has_lengths(&disc));
    }

    #[test]
    fn a_cylinder_has_two_lids_and_a_round_side() {
        let shape = triangles(
            "cylinder",
            &Solid {
                radius_top: 1.0,
                radius_bottom: 1.0,
                height: 3.0,
                axis: "Z".into(),
                ..Default::default()
            },
        );
        close(volume(&shape), PI * 3.0);
        close(area(&shape), 2.0 * PI + TAU * 3.0);
        assert_eq!(
            extent(&shape),
            [Vec3::new(-1.0, -1.0, -1.5), Vec3::new(1.0, 1.0, 1.5)]
        );
        check_normals(&shape, 0.6 * STEP);
    }

    #[test]
    fn a_tapered_cylinder_is_wider_at_the_bottom() {
        let shape = triangles(
            "cylinder",
            &Solid {
                radius_top: 0.5,
                radius_bottom: 1.0,
                height: 2.0,
                axis: "Z".into(),
                ..Default::default()
            },
        );
        close(volume(&shape), PI * 2.0 / 3.0 * (1.0 + 0.5 + 0.25));
        check_normals(&shape, 0.6 * STEP);
        let highest: Vec<&Vec3> = shape.points.iter().filter(|p| p.z == 1.0).collect();
        assert!(highest.iter().all(|p| p.truncate().length() < 0.501));
    }

    #[test]
    fn a_cone_points_along_its_axis() {
        let mut cone = Solid {
            radius_bottom: 1.0,
            height: 2.0,
            axis: "X".into(),
            ..Default::default()
        };
        let shape = triangles("cone", &cone);
        close(volume(&shape), PI * 2.0 / 3.0);
        close(area(&shape), PI + PI * 5f64.sqrt());
        assert_eq!(extent(&shape), [Vec3::splat(-1.0), Vec3::splat(1.0)]);
        assert!(
            shape
                .points
                .iter()
                .filter(|p| p.x == 1.0)
                .all(|p| *p == Vec3::X)
        );
        check_normals(&shape, 0.6 * STEP);
        cone.axis = "Y".into();
        let shape = triangles("cone", &cone);
        assert!(
            shape
                .points
                .iter()
                .filter(|p| p.y == 1.0)
                .all(|p| *p == Vec3::Y)
        );
        check_normals(&shape, 0.6 * STEP);
    }

    #[test]
    fn a_capsule_is_a_cylinder_with_half_balls() {
        let solid = Solid {
            radius_top: 0.5,
            radius_bottom: 0.5,
            height: 2.0,
            axis: "Z".into(),
            ..Default::default()
        };
        let shape = triangles("capsule", &solid);
        close(volume(&shape), PI * 0.25 * 2.0 + 4.0 / 3.0 * PI * 0.125);
        assert_eq!(
            extent(&shape),
            [Vec3::new(-0.5, -0.5, -1.5), Vec3::new(0.5, 0.5, 1.5)]
        );
        check_normals(&shape, 1.5 * STEP);
    }

    #[test]
    fn a_tapered_capsule_has_no_edge() {
        let solid = Solid {
            radius_top: 0.25,
            radius_bottom: 0.5,
            height: 1.0,
            axis: "Z".into(),
            ..Default::default()
        };
        let shape = triangles("capsule", &solid);
        // The side is a line that touches both balls, so normals agree where they meet.
        check_normals(&shape, 1.5 * STEP);
        // By USD's rule the lower ball has its center at -0.625 and the radius 0.515.
        let [low, high] = extent(&shape);
        assert!((low.z - (-0.625 - 0.265625f32.sqrt())).abs() < 1e-6);
        assert!((high.z - (0.4375 + 0.06640625f32.sqrt())).abs() < 1e-6);
        assert!(
            shape
                .points
                .iter()
                .filter(|p| p.z == -0.5)
                .all(|p| (p.truncate().length() - 0.5).abs() < 1e-6)
        );
    }

    #[test]
    fn a_cube_faces_outside() {
        let shape = triangles(
            "cube",
            &Solid {
                size: 2.0,
                ..Default::default()
            },
        );
        assert_eq!(shape.triangles.len(), 12);
        assert_eq!(volume(&shape), 8.0);
        assert_eq!(area(&shape), 24.0);
        assert_eq!(shape.normals, None);
    }

    #[test]
    fn a_plane_faces_along_its_axis() {
        for (axis, normal, size) in [
            ("X", Vec3::X, Vec3::new(0.0, 3.0, 2.0)),
            ("Y", Vec3::Y, Vec3::new(2.0, 0.0, 3.0)),
            ("Z", Vec3::Z, Vec3::new(2.0, 3.0, 0.0)),
        ] {
            let shape = triangles(
                "plane",
                &Solid {
                    width: 2.0,
                    length: 3.0,
                    axis: axis.into(),
                    ..Default::default()
                },
            );
            assert!(
                corners(&shape).all(|[a, b, c]| (b - a).cross(c - a).normalize() == normal),
                "{axis}"
            );
            assert_eq!(extent(&shape), [-size / 2.0, size / 2.0], "{axis}");
            assert_eq!(area(&shape), 6.0);
        }
    }
}
