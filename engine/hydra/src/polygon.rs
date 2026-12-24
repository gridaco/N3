//! Cuts polygons into triangles.

use glam::{DVec2, DVec3, Vec3};

/// Cuts a polygon with `n` corners into `n - 2` triangles that run the same way around.
/// They name corners of the polygon and replace what is in the list, so that a mesh with
/// millions of faces needs only one.
///
/// The polygon may be concave, a little bent, and touch itself, as one with a hole does
/// that is connected to the outline by a doubled edge. One that crosses itself has no
/// right answer. It still gets its triangles, but they overlap.
pub fn cut(corners: &[Vec3], triangles: &mut Vec<[usize; 3]>) {
    triangles.clear();
    let last = corners.len() - 1;
    let fan = (1..last).map(|i| [0, i, i + 1]);
    let across = |i: usize| {
        let [a, b, c] = [0, i, i + 1].map(|corner| corners[corner].as_dvec3());
        (b - a).cross(c - a)
    };
    match last {
        2 => triangles.extend(fan),
        // When the two halves face opposite ways, one lies outside the polygon.
        3 if across(1).dot(across(2)) < 0.0 => triangles.extend([[0, 1, 3], [1, 2, 3]]),
        3 => triangles.extend(fan),
        _ => {
            let front: DVec3 = (1..last).map(across).sum();
            if (1..last).all(|i| across(i).dot(front) > 0.0) {
                triangles.extend(fan);
            } else {
                cut_ears(&flatten(corners, front), triangles);
            }
        }
    }
}

/// Looks at the polygon from the side it covers most, so that it runs counter-clockwise.
fn flatten(corners: &[Vec3], front: DVec3) -> Vec<DVec2> {
    let (axis, _) = [front.x, front.y, front.z]
        .into_iter()
        .enumerate()
        .max_by(|a, b| a.1.abs().total_cmp(&b.1.abs()))
        .expect("three axes");
    let (right, up) = ((axis + 1) % 3, (axis + 2) % 3);
    corners
        .iter()
        .map(|corner| {
            let corner = corner.as_dvec3();
            if front[axis] < 0.0 {
                DVec2::new(corner[up], corner[right])
            } else {
                DVec2::new(corner[right], corner[up])
            }
        })
        .collect()
}

/// Cuts off one corner after the other. An ear is a corner that can go, because the line
/// between its neighbors runs through the inside.
fn cut_ears(points: &[DVec2], triangles: &mut Vec<[usize; 3]>) {
    let mut left: Vec<usize> = (0..points.len()).collect();
    let mut start = 0;
    while left.len() > 3 {
        let count = left.len();
        let order = || (0..count).map(|step| (start + step) % count);
        let ear = order()
            .find(|&at| is_ear(points, &left, at))
            // Only corners on a straight line are left, or the polygon crosses itself.
            .or_else(|| order().find(|&at| turn(points, &left, at) == 0.0))
            .unwrap_or(start % count);
        triangles.push([
            left[(ear + count - 1) % count],
            left[ear],
            left[(ear + 1) % count],
        ]);
        left.remove(ear);
        // Going on behind the last ear keeps the triangles from all meeting in one corner.
        start = ear + 1;
    }
    triangles.push([left[0], left[1], left[2]]);
}

/// Twice the area of the triangle at a corner. Negative when the corner points inwards.
fn turn(points: &[DVec2], left: &[usize], at: usize) -> f64 {
    let [before, here, after] = around(points, left, at);
    (here - before).perp_dot(after - here)
}

fn around(points: &[DVec2], left: &[usize], at: usize) -> [DVec2; 3] {
    let count = left.len();
    [(at + count - 1) % count, at, (at + 1) % count].map(|i| points[left[i]])
}

fn is_ear(points: &[DVec2], left: &[usize], at: usize) -> bool {
    if turn(points, left, at) <= 0.0 {
        return false;
    }
    let count = left.len();
    let [before, here, after] = around(points, left, at);
    let inside = |p: DVec2| {
        (here - before).perp_dot(p - before) >= 0.0
            && (after - here).perp_dot(p - here) >= 0.0
            && (before - after).perp_dot(p - after) >= 0.0
    };
    // Whether a line that starts at this corner runs into the triangle.
    let leads_in = |to: DVec2| {
        (after - here).perp_dot(to - here) > 0.0 && (to - here).perp_dot(before - here) > 0.0
    };
    (0..count).all(|other| {
        let [previous, point, next] = around(points, left, other);
        if [(at + count - 1) % count, at, (at + 1) % count].contains(&other)
            || point == before
            || point == after
        {
            // Where the outline touches these two, it stays on its side of the cut.
            true
        } else if point == here {
            !leads_in(previous) && !leads_in(next)
        } else {
            !inside(point)
        }
    })
}

#[cfg(test)]
mod tests {
    use glam::vec3;

    use super::*;

    fn cut(corners: &[Vec3]) -> Vec<[usize; 3]> {
        let mut triangles = Vec::new();
        super::cut(corners, &mut triangles);
        triangles
    }

    fn flat(points: &[(f32, f32)]) -> Vec<Vec3> {
        points.iter().map(|&(x, y)| vec3(x, y, 0.0)).collect()
    }

    /// Twice the area of each triangle, seen from the front.
    fn areas(corners: &[Vec3], triangles: &[[usize; 3]]) -> Vec<f32> {
        let area = |t: &[usize; 3]| {
            (corners[t[1]] - corners[t[0]])
                .cross(corners[t[2]] - corners[t[0]])
                .z
        };
        triangles.iter().map(area).collect()
    }

    /// Cut correctly, all triangles face the front, and their areas add up to the
    /// polygon's. If one lay outside or two overlapped, the sum would be larger.
    fn check(points: &[(f32, f32)], doubled_area: f32) {
        for shift in 0..points.len() {
            let mut turned = points.to_vec();
            turned.rotate_left(shift);
            let corners = flat(&turned);
            let triangles = cut(&corners);
            assert_eq!(triangles.len(), points.len() - 2);
            let areas = areas(&corners, &triangles);
            assert!(
                areas.iter().all(|&area| area >= 0.0),
                "{turned:?} became {triangles:?}"
            );
            assert_eq!(
                areas.iter().sum::<f32>(),
                doubled_area,
                "{turned:?} became {triangles:?}"
            );
        }
    }

    #[test]
    fn quads_are_cut_from_the_first_corner() {
        let square = flat(&[(0.0, 0.0), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0)]);
        assert_eq!(cut(&square), [[0, 1, 2], [0, 2, 3]]);
        // The corner that points inwards must be on the cut.
        let arrow = flat(&[(0.0, 0.0), (2.0, -1.0), (1.0, 0.0), (2.0, 1.0)]);
        assert_eq!(cut(&arrow), [[0, 1, 2], [0, 2, 3]]);
        let turned_arrow = flat(&[(2.0, -1.0), (1.0, 0.0), (2.0, 1.0), (0.0, 0.0)]);
        assert_eq!(cut(&turned_arrow), [[0, 1, 3], [1, 2, 3]]);
    }

    #[test]
    fn convex_polygons_become_fans() {
        let hexagon = flat(&[
            (2.0, 0.0),
            (1.0, 2.0),
            (-1.0, 2.0),
            (-2.0, 0.0),
            (-1.0, -2.0),
            (1.0, -2.0),
        ]);
        assert_eq!(cut(&hexagon), [[0, 1, 2], [0, 2, 3], [0, 3, 4], [0, 4, 5]]);
    }

    #[test]
    fn concave_polygons_are_covered_exactly() {
        let l = [
            (0.0, 0.0),
            (2.0, 0.0),
            (2.0, 1.0),
            (1.0, 1.0),
            (1.0, 2.0),
            (0.0, 2.0),
        ];
        check(&l, 6.0);
        let comb = [
            (0.0, 0.0),
            (5.0, 0.0),
            (5.0, 3.0),
            (4.0, 3.0),
            (4.0, 1.0),
            (3.0, 1.0),
            (3.0, 3.0),
            (2.0, 3.0),
            (2.0, 1.0),
            (1.0, 1.0),
            (1.0, 3.0),
            (0.0, 3.0),
        ];
        check(&comb, 22.0);
        let spiral = [
            (0.0, 0.0),
            (6.0, 0.0),
            (6.0, 6.0),
            (1.0, 6.0),
            (1.0, 2.0),
            (4.0, 2.0),
            (4.0, 4.0),
            (3.0, 4.0),
            (3.0, 3.0),
            (2.0, 3.0),
            (2.0, 5.0),
            (5.0, 5.0),
            (5.0, 1.0),
            (0.0, 1.0),
        ];
        check(&spiral, 42.0);
    }

    #[test]
    fn corners_on_a_straight_line_stay_in_use() {
        let square = [
            (0.0, 0.0),
            (1.0, 0.0),
            (2.0, 0.0),
            (2.0, 1.0),
            (2.0, 2.0),
            (1.0, 2.0),
            (0.0, 2.0),
            (0.0, 1.0),
        ];
        check(&square, 8.0);
        // None of them ends up in the middle of an edge, where it would leave a hairline gap.
        let corners = flat(&square);
        assert!(
            areas(&corners, &cut(&corners))
                .iter()
                .all(|&area| area > 0.0)
        );
    }

    #[test]
    fn a_hole_joined_by_a_doubled_edge_stays_open() {
        // Outline counter-clockwise, then over to the hole, around it clockwise, and back.
        let outer = [(0.0, 0.0), (4.0, 0.0), (4.0, 4.0), (0.0, 4.0)];
        let hole = [(1.0, 1.0), (1.0, 3.0), (3.0, 3.0), (3.0, 1.0)];
        let points = [&outer[..], &outer[..1], &hole[..], &hole[..1]].concat();
        check(&points, 2.0 * (16.0 - 4.0));
    }

    #[test]
    fn a_hole_that_touches_a_corner_stays_open() {
        let points = [
            (0.0, 0.0),
            (4.0, 0.0),
            (4.0, 4.0),
            (0.0, 4.0),
            (0.0, 0.0),
            (1.0, 2.0),
            (2.0, 2.0),
            (2.0, 1.0),
        ];
        check(&points, 2.0 * (16.0 - 2.0));
    }

    #[test]
    fn it_works_from_every_side() {
        let l = [
            (0.0, 0.0),
            (2.0, 0.0),
            (2.0, 1.0),
            (1.0, 1.0),
            (1.0, 2.0),
            (0.0, 2.0),
        ];
        for side in [
            Vec3::X,
            Vec3::Y,
            Vec3::Z,
            Vec3::NEG_X,
            Vec3::NEG_Y,
            Vec3::NEG_Z,
            vec3(1.0, -2.0, 0.5).normalize(),
        ] {
            let (right, up) = side.any_orthonormal_pair();
            let corners: Vec<Vec3> = l.iter().map(|&(x, y)| right * x + up * y).collect();
            let front = right.cross(up);
            let areas = cut(&corners).into_iter().map(|[a, b, c]| {
                (corners[b] - corners[a])
                    .cross(corners[c] - corners[a])
                    .dot(front)
            });
            let areas: Vec<f32> = areas.collect();
            assert!(areas.iter().all(|&area| area > 0.0), "{side}");
            assert!((areas.iter().sum::<f32>() - 6.0).abs() < 1e-5, "{side}");
        }
    }

    #[test]
    fn hopeless_polygons_still_get_their_triangles() {
        // All corners in one place, all on a line, and one that crosses itself.
        assert_eq!(cut(&[Vec3::ONE; 6]).len(), 4);
        assert_eq!(
            cut(&flat(&[
                (0.0, 0.0),
                (1.0, 0.0),
                (2.0, 0.0),
                (3.0, 0.0),
                (1.5, 0.0)
            ]))
            .len(),
            3
        );
        assert_eq!(
            cut(&flat(&[
                (0.0, 0.0),
                (2.0, 2.0),
                (0.0, 2.0),
                (2.0, 0.0),
                (1.0, 3.0)
            ]))
            .len(),
            3
        );
        assert_eq!(cut(&[Vec3::NAN; 5]).len(), 3);
    }
}
