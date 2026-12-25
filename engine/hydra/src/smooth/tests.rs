use std::collections::HashSet;
use std::f32::consts::TAU;

use glam::{Vec2, vec3};

use super::*;
use crate::testing::distance;

/// The rules USD goes by when a file says nothing.
fn mesh(smoothing: &str, counts: &[i32], corners: &[i32]) -> bridge::Mesh {
    bridge::Mesh {
        counts: counts.to_vec(),
        corners: corners.to_vec(),
        smoothing: smoothing.to_owned(),
        rules: bridge::Rules {
            boundary: "edgeAndCorner".to_owned(),
            face_varying: "cornersPlus1".to_owned(),
            triangles: "catmullClark".to_owned(),
            ..Default::default()
        },
        ..Default::default()
    }
}

/// From -1 to 1. The last four corners are those of the top.
fn cube(smoothing: &str) -> (bridge::Mesh, Vec<Vec3>) {
    let points = [-1.0, 1.0].into_iter().flat_map(|z| {
        [[-1.0, -1.0], [1.0, -1.0], [1.0, 1.0], [-1.0, 1.0]].map(|[x, y]| vec3(x, y, z))
    });
    let corners = [
        [0, 3, 2, 1],
        [0, 1, 5, 4],
        [1, 2, 6, 5],
        [2, 3, 7, 6],
        [3, 0, 4, 7],
        [4, 5, 6, 7],
    ];
    (
        mesh(smoothing, &[4; 6], corners.as_flattened()),
        points.collect(),
    )
}

/// Its corners add up to zero.
fn tetrahedron(smoothing: &str) -> (bridge::Mesh, [Vec3; 4]) {
    let corners = [[0, 1, 2], [0, 3, 1], [0, 2, 3], [1, 3, 2]];
    let points = [
        vec3(1.0, 1.0, 1.0),
        vec3(-1.0, -1.0, 1.0),
        vec3(1.0, -1.0, -1.0),
        vec3(-1.0, 1.0, -1.0),
    ];
    (mesh(smoothing, &[3; 4], corners.as_flattened()), points)
}

/// A flat square of `n` times `n` faces, from 0 to `n`.
fn grid(n: usize) -> (bridge::Mesh, Vec<Vec3>) {
    let points =
        (0..(n + 1) * (n + 1)).map(|i| vec3((i % (n + 1)) as f32, (i / (n + 1)) as f32, 0.0));
    let corner = |x: usize, y: usize| (y * (n + 1) + x) as i32;
    let faces = (0..n * n).map(|i| (i % n, i / n));
    let corners: Vec<_> = faces
        .flat_map(|(x, y)| {
            [
                corner(x, y),
                corner(x + 1, y),
                corner(x + 1, y + 1),
                corner(x, y + 1),
            ]
        })
        .collect();
    (
        mesh("catmullClark", &vec![4; n * n], &corners),
        points.collect(),
    )
}

/// Numbers between -1 and 1 that look like chance, but are the same every time.
struct Chance(u64);

impl Chance {
    fn next(&mut self) -> f32 {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        (self.0 >> 40) as f32 / (1 << 23) as f32 - 1.0
    }

    fn below(&mut self, limit: usize) -> usize {
        ((self.next() + 1.0) / 2.0 * limit as f32) as usize % limit
    }
}

/// A bumpy ring. Some of its faces are triangles, so in some points three, five or six
/// faces meet.
fn ring(smoothing: &str, around: usize, across: usize) -> (bridge::Mesh, Vec<Vec3>) {
    let mut chance = Chance(7);
    let points = (0..around * across).map(|i| {
        let (u, v) = (
            (i / across) as f32 / around as f32 * TAU,
            (i % across) as f32 / across as f32 * TAU,
        );
        let bump = vec3(chance.next(), chance.next(), chance.next()) * 0.7 / around as f32;
        let out = 1.0 + 0.4 * v.cos();
        vec3(out * u.cos(), out * u.sin(), 0.4 * v.sin()) + bump
    });
    let points = points.collect();
    let corner = |x: usize, y: usize| ((x % around) * across + y % across) as i32;
    let (mut counts, mut corners) = (Vec::new(), Vec::new());
    for i in 0..around * across {
        let (x, y) = (i / across, i % across);
        let [a, b, c, d] = [
            corner(x, y),
            corner(x + 1, y),
            corner(x + 1, y + 1),
            corner(x, y + 1),
        ];
        if smoothing == "loop" || i % 11 == 3 {
            counts.extend([3, 3]);
            corners.extend([a, b, c, a, c, d]);
        } else {
            counts.push(4);
            corners.extend([a, b, c, d]);
        }
    }
    (mesh(smoothing, &counts, &corners), points)
}

/// An open cone with straight sides. Its wide end bends more than its narrow one. Every second
/// face begins at another corner, so they lie both ways.
fn cone() -> (bridge::Mesh, Vec<Vec3>) {
    let around = |(radius, height): (f32, f32)| {
        (0..6).map(move |i| (Vec2::from_angle(i as f32 * TAU / 6.0) * radius).extend(height))
    };
    let points = [(1.0, 0.0), (0.2, 2.0)].into_iter().flat_map(around);
    let corners = (0..6).flat_map(|i| {
        let mut face = [i, (i + 1) % 6, 6 + (i + 1) % 6, 6 + i];
        face.rotate_left(i as usize % 2);
        face
    });
    let corners: Vec<_> = corners.collect();
    (mesh("catmullClark", &[4; 6], &corners), points.collect())
}

/// Cuts every edge equally often.
fn evenly(cuts: usize, mesh: &bridge::Mesh, points: &[Vec3], given: &[Given]) -> Smooth {
    let fineness = Fineness {
        off: f64::INFINITY,
        turned: f64::INFINITY,
        seen: 1.0,
        cuts: cuts as i32,
        always: usize::MAX,
        most: usize::MAX,
    };
    smooth_as(mesh, points, given, &fineness).unwrap()
}

fn values(spread: &str, numbers: &[f32]) -> bridge::Values {
    bridge::Values {
        numbers: numbers.to_vec(),
        spread: spread.to_owned(),
        color_space: "lin_rec709_scene".to_owned(),
        ..Default::default()
    }
}

fn given<'a>(width: usize, values: &'a bridge::Values) -> Given<'a> {
    Given {
        name: "colors",
        width,
        values,
        indices: &[],
    }
}

fn triangles(smooth: &Smooth) -> Vec<[usize; 3]> {
    let cut = Cut::new(&smooth.mesh, &smooth.points).unwrap();
    let triangles = cut.triangles.iter();
    triangles
        .map(|corners| corners.map(|corner| corner as usize))
        .collect()
}

/// The points that are not further from a place than rounding explains.
fn at(smooth: &Smooth, place: Vec3) -> Vec<usize> {
    let points = smooth.points.iter().enumerate();
    points
        .filter(|(_, point)| point.distance(place) < 1e-6)
        .map(|(index, _)| index)
        .collect()
}

fn assert_near(found: Vec3, expected: Vec3) {
    assert!(found.distance(expected) < 1e-6, "{found} is not {expected}");
}

/// Every edge has two triangles that go along it in opposite directions, so there is
/// no gap. Points at the same place count as one, but not points that are only close.
fn assert_closed(smooth: &Smooth) {
    let place = |point: usize| {
        (smooth.points[point] + Vec3::ZERO)
            .to_array()
            .map(f32::to_bits)
    };
    let mut edges = HashMap::new();
    for triangle in triangles(smooth) {
        for i in 0..3 {
            let [from, to] = [triangle[i], triangle[(i + 1) % 3]].map(place);
            if from != to {
                *edges.entry((from, to)).or_insert(0) += 1;
            }
        }
    }
    for ((from, to), count) in &edges {
        assert_eq!(edges.get(&(*to, *from)), Some(count), "there is a gap");
    }
}

#[test]
fn a_cube_becomes_round() {
    // The rule says where a point ends up when n faces meet in it:
    // (n^2 * itself + 4 * its neighbors + the points across its faces) / (n * (n + 5)).
    // At a corner that is (9 + 4 - 1) / 24. The other two need one round before: it puts
    // the corners at 5/9 and the middles of the edges at 3/4.
    let (cage, points) = cube("catmullClark");
    let smooth = evenly(4, &cage, &points, &[]);
    assert_eq!(smooth.faces.len(), 6 * 4 * 4 * 2);
    for corner in points {
        let [point] = at(&smooth, corner / 2.0)[..] else {
            panic!("one point for each corner");
        };
        assert_near(smooth.normals[point], corner.normalize());
    }
    for axis in Vec3::AXES {
        for side in [axis, -axis] {
            let [point] = at(&smooth, side * 68.0 / 81.0)[..] else {
                panic!("one point in the middle of each face");
            };
            assert_near(smooth.normals[point], side);
        }
    }
    let [point] = at(&smooth, vec3(1.0, 0.0, 1.0) * 395.0 / 648.0)[..] else {
        panic!("one point in the middle of each edge");
    };
    assert_near(smooth.normals[point], vec3(1.0, 0.0, 1.0).normalize());
    assert_closed(&smooth);
}

#[test]
fn points_close_to_a_corner_are_exact_too() {
    // Towards a point where n faces meet, the surface repeats itself ever smaller. Halfway
    // to it, everything is (5 + c + sqrt((9 + c) * (1 + c))) / 16 times as far from it, with
    // c = cos(tau / n). That is only a half where n is 4. At a corner of a cube it is 0.41.
    let (cage, points) = cube("catmullClark");
    let smooth = evenly(64, &cage, &points, &[]);
    // The points of the edge that goes down from there, without the corner itself.
    let is_below = |point: &&Vec3| {
        (point.x - point.y).abs() < 1e-6 && (0.0..point.x - 1e-4).contains(&point.z)
    };
    let along = smooth.points.iter().filter(is_below);
    let mut along: Vec<_> = along.map(|point| point.distance(points[6] / 2.0)).collect();
    along.sort_by(f32::total_cmp);
    let part = along[0] / along[1];
    let expected = (4.5 + 4.25_f32.sqrt()) / 16.0;
    assert!((part - expected).abs() < 0.005, "{part} is not {expected}");
}

#[test]
fn what_is_symmetric_stays_so() {
    let (cage, points) = cube("catmullClark");
    let smooth = evenly(6, &cage, &points, &[]);
    let place = |point: Vec3| (point * 1e5).round().as_ivec3();
    let places: HashSet<_> = smooth.points.iter().copied().map(place).collect();
    for &point in &smooth.points {
        for other in [
            vec3(-point.x, point.y, point.z),
            vec3(point.y, point.z, point.x),
            vec3(point.y, point.x, point.z),
        ] {
            assert!(places.contains(&place(other)), "{other}");
        }
    }
}

#[test]
fn triangles_become_smooth_by_loops_rule() {
    // Loop's rule: a point where n triangles meet ends up at (1 - n w) * itself + w * its
    // neighbors, with w = 1 / (n + 3 / (8 b)) and b = (5/8 - (3/8 + cos(tau / n) / 4)^2) / n.
    // For an octahedron w is 31/220 and its neighbors cancel out. For a tetrahedron w is
    // 1/5 and its neighbors add up to its opposite.
    let octahedron = [
        [0, 2, 4],
        [2, 1, 4],
        [1, 3, 4],
        [3, 0, 4],
        [2, 0, 5],
        [1, 2, 5],
        [3, 1, 5],
        [0, 3, 5],
    ];
    let points: Vec<_> = Vec3::AXES.iter().flat_map(|&axis| [axis, -axis]).collect();
    let smooth = evenly(
        4,
        &mesh("loop", &[3; 8], octahedron.as_flattened()),
        &points,
        &[],
    );
    assert_eq!(smooth.faces.len(), 8 * 4 * 4);
    for &corner in &points {
        let [point] = at(&smooth, corner * 24.0 / 55.0)[..] else {
            panic!("one point for each corner");
        };
        assert_near(smooth.normals[point], corner);
    }
    assert_closed(&smooth);

    let (cage, points) = tetrahedron("loop");
    let smooth = evenly(4, &cage, &points, &[]);
    for corner in points {
        assert_eq!(at(&smooth, corner / 5.0).len(), 1);
    }
}

#[test]
fn the_rule_for_triangles_can_be_chosen() {
    // One round by hand. It puts a corner c at 7/27 c. The middles of the faces at it add up
    // to c / 3, and those of its edges to 2/3 c. As for the cube, it ends up at
    // (9 * 7/27 + 4 * 2/3 + 1/3) / 24 = 2/9 of c. The other rule puts the middle of an edge
    // closer to those of its faces, with 0.47 of each instead of a quarter. Then those of the
    // edges add up to 28/75 c, and it ends up at 13/75 of c.
    for (rule, part) in [("catmullClark", 2.0 / 9.0), ("smooth", 13.0 / 75.0)] {
        let (mut cage, points) = tetrahedron("catmullClark");
        cage.rules.triangles = rule.to_owned();
        let smooth = evenly(4, &cage, &points, &[]);
        for corner in points {
            assert_eq!(at(&smooth, corner * part).len(), 1, "{rule}");
        }
    }
}

#[test]
fn a_flat_mesh_stays_flat() {
    let (cage, mut points) = grid(5);
    let mut chance = Chance(3);
    for point in &mut points {
        if point.x % 5.0 != 0.0 && point.y % 5.0 != 0.0 {
            *point += vec3(chance.next(), chance.next(), 0.0) * 0.2;
        }
    }
    let smooth = smooth(&cage, &points, &[]).unwrap();
    for (point, normal) in smooth.points.iter().zip(&smooth.normals) {
        assert_eq!(point.z, 0.0);
        assert_near(*normal, Vec3::Z);
    }
    // Its outline is straight, so it still fills the square.
    let area = |[a, b, c]: [usize; 3]| {
        let [a, b, c] = [a, b, c].map(|point| smooth.points[point]);
        (b - a).cross(c - a).z / 2.0
    };
    let area: f32 = triangles(&smooth).into_iter().map(area).sum();
    assert!((area - 25.0).abs() < 1e-4, "{area}");
}

#[test]
fn bilinear_keeps_the_shape_and_the_edges() {
    let (cage, points) = cube("bilinear");
    let smooth = evenly(4, &cage, &points, &[]);
    for triangle in triangles(&smooth) {
        let [a, b, c] = triangle.map(|point| smooth.points[point]);
        let front = (b - a).cross(c - a).normalize();
        assert!(
            (front.dot(a) - 1.0).abs() < 1e-6,
            "it is on a side of the cube"
        );
        for point in triangle {
            assert_near(smooth.normals[point], front);
        }
    }
    assert_closed(&smooth);

    // One raised corner: between its straight edges, the face is twisted.
    let points = [Vec3::ZERO, Vec3::X, vec3(1.0, 1.0, 1.0), Vec3::Y];
    let twisted = evenly(4, &mesh("bilinear", &[4], &[0, 1, 2, 3]), &points, &[]);
    for (point, normal) in twisted.points.iter().zip(&twisted.normals) {
        assert!((point.z - point.x * point.y).abs() < 1e-6);
        assert_near(*normal, vec3(-point.y, -point.x, 1.0).normalize());
    }
}

#[test]
fn a_sharp_edge_stays_sharp() {
    let (mut cage, points) = cube("catmullClark");
    cage.rules.creases = vec![4, 5, 6, 7, 4];
    cage.rules.crease_lengths = vec![5];
    cage.rules.crease_sharpness = vec![10.0];
    let smooth = evenly(4, &cage, &points, &[]);
    assert_eq!(smooth.missing, [""; 0]);
    // Along the crease only its own points count: two thirds of each and a sixth of its
    // neighbors.
    let [top, side] = at(&smooth, vec3(2.0 / 3.0, 2.0 / 3.0, 1.0))[..] else {
        panic!("two points, one for each side of the edge");
    };
    let is_up = |point: usize| smooth.normals[point].distance(Vec3::Z) < 1e-6;
    assert!(is_up(top) != is_up(side));
    let on_top: Vec<_> = smooth
        .points
        .iter()
        .filter(|point| point.z == 1.0)
        .collect();
    assert_eq!(
        on_top.len(),
        5 * 5 + 4 * 4,
        "the lid, and once more its edge"
    );
    for triangle in triangles(&smooth) {
        if smooth.faces.len() > 5 && triangle.iter().all(|&point| smooth.points[point].z == 1.0) {
            assert!(triangle.into_iter().all(is_up));
        }
    }
    assert_closed(&smooth);

    // The same with a number for each edge of the chain, and with more than enough.
    let mut each = cage.clone();
    each.rules.crease_sharpness = vec![10.0, 11.0, f32::INFINITY, 10.0];
    assert_eq!(evenly(4, &each, &points, &[]).points, smooth.points);
    // One of its edges is smooth. That is the same as two chains without it.
    each.rules.crease_sharpness = vec![10.0, 0.0, 10.0, 10.0];
    let mut two = cage.clone();
    two.rules.creases = vec![4, 5, 6, 7, 4];
    two.rules.crease_lengths = vec![2, 3];
    two.rules.crease_sharpness = vec![10.0, 10.0];
    let [each, two] = [each, two].map(|cage| evenly(4, &cage, &points, &[]).points);
    assert_eq!(each, two);
    assert_ne!(each, smooth.points);

    // Half sharp is smooth in the end, but reaches further than without.
    cage.rules.crease_sharpness = vec![2.0];
    let half = evenly(4, &cage, &points, &[]);
    let soft = evenly(4, &cube("catmullClark").0, &points, &[]);
    let reach = |smooth: &Smooth| {
        let along = smooth.points.iter().map(|point| point.element_sum());
        along.fold(0.0, f32::max)
    };
    assert!(reach(&soft) < reach(&half) && reach(&half) < reach(&smooth));
    assert_eq!(
        half.points.len(),
        soft.points.len(),
        "no point is there twice"
    );
    assert_closed(&half);
}

#[test]
fn a_sharp_corner_stays_where_it_is() {
    let (mut cage, points) = cube("catmullClark");
    cage.rules.corners = vec![6];
    cage.rules.corner_sharpness = vec![10.0];
    let smooth = evenly(4, &cage, &points, &[]);
    assert_eq!(
        at(&smooth, points[6]).len(),
        3,
        "one point for each face at it"
    );
    assert_eq!(at(&smooth, points[0] / 2.0).len(), 1);
    assert_closed(&smooth);
}

#[test]
fn an_outline_follows_its_rule() {
    let square = |boundary: &str| {
        let (mut cage, points) = grid(3);
        cage.rules.boundary = boundary.to_owned();
        evenly(2, &cage, &points, &[])
    };
    let sharp = square("edgeAndCorner");
    assert_eq!(at(&sharp, Vec3::ZERO).len(), 1);
    // The outline alone decides: two thirds of the corner and a sixth of its neighbors.
    let round = square("edgeOnly");
    assert_eq!(at(&round, vec3(1.0 / 6.0, 1.0 / 6.0, 0.0)).len(), 1);
    // The faces at the outline are not there at all.
    let none = square("none");
    assert_eq!(none.faces, [4; 8]);
}

#[test]
fn a_hole_is_not_there_but_counts() {
    let (mut cage, points) = cube("catmullClark");
    let whole = evenly(4, &cage, &points, &[]);
    cage.holes = vec![2];
    let smooth = evenly(4, &cage, &points, &[]);
    let expected: Vec<_> = whole
        .faces
        .iter()
        .copied()
        .filter(|&face| face != 2)
        .collect();
    assert_eq!(smooth.faces, expected);
    for corner in points {
        assert_eq!(at(&smooth, corner / 2.0).len(), 1);
    }
}

#[test]
fn the_other_hand_has_the_same_outside() {
    let (mut cage, points) = cube("catmullClark");
    for face in cage.corners.as_chunks_mut::<4>().0 {
        face.reverse();
    }
    cage.left_handed = true;
    let smooth = evenly(4, &cage, &points, &[]);
    for triangle in triangles(&smooth) {
        let [a, b, c] = triangle.map(|point| smooth.points[point]);
        assert!((b - a).cross(c - a).dot(a) > 0.0);
        for point in triangle {
            assert!(smooth.normals[point].dot(smooth.points[point]) > 0.0);
        }
    }
}

#[test]
fn normals_stand_on_the_surface() {
    for smoothing in ["catmullClark", "loop"] {
        let (cage, points) = ring(smoothing, 12, 8);
        // The finer the triangles, the closer are their edges to a right angle with the
        // normals.
        let worst = [16, 32].map(|cuts| {
            let smooth = evenly(cuts, &cage, &points, &[]);
            assert_closed(&smooth);
            let mut worst = 0.0_f32;
            for triangle in triangles(&smooth) {
                for i in 0..3 {
                    let [from, to] = [triangle[i], triangle[(i + 1) % 3]];
                    let along = (smooth.points[to] - smooth.points[from]).normalize();
                    let normal = smooth.normals[from];
                    assert!((normal.length() - 1.0).abs() < 1e-5);
                    worst = worst.max(along.dot(normal).abs());
                }
            }
            worst
        });
        // On most of the surface it would be half as much. But where five faces meet, the
        // surface is less smooth. The rule then only makes it 0.34 / 0.55 as much, which
        // are its third and its second eigenvalue there.
        assert!(worst[1] < 0.06 && worst[1] < 0.63 * worst[0], "{worst:?}");
    }
}

#[test]
fn values_follow_the_surface() {
    let (cage, points) = ring("catmullClark", 8, 6);
    let numbers: &[f32] = bytemuck::cast_slice(&points);
    let at_corners: Vec<f32> = cage
        .corners
        .iter()
        .flat_map(|&corner| points[corner as usize].to_array())
        .collect();
    let by_face: Vec<f32> = (0..cage.counts.len()).map(|face| face as f32).collect();
    let other = |point: &Vec3| [point.y, point.x, point.z, 1.0];
    let four: Vec<f32> = points.iter().flat_map(other).collect();
    let lists = [
        values("vertex", numbers),
        values("faceVarying", &at_corners),
        values("uniform", &by_face),
        values("constant", &[1.0, 2.0]),
        values("vertex", &four),
        values("varying", numbers),
        values("", &[]),
    ];
    let widths = [3, 3, 1, 2, 4, 3, 3];
    let mut all: Vec<_> = widths
        .into_iter()
        .zip(&lists)
        .map(|(width, list)| given(width, list))
        .collect();
    all[1].indices = &cage.corners;
    let mut free = cage.clone();
    free.rules.face_varying = "none".to_owned();
    let smooth = evenly(3, &free, &points, &all);
    let out: Vec<_> = smooth
        .values
        .iter()
        .map(|values| values.as_ref().unwrap())
        .collect();
    for (out, list) in out.iter().zip(&lists) {
        assert_eq!(
            (&out.spread, &out.color_space),
            (&list.spread, &list.color_space)
        );
    }
    let place = |numbers: &[f32], index: usize| Vec3::from_slice(&numbers[index * 3..]);

    // Values that are equal to the places before are so afterwards.
    assert_eq!(
        out[0].numbers,
        bytemuck::cast_slice::<_, f32>(&smooth.points)
    );
    for (corner, &point) in smooth.mesh.corners.iter().enumerate() {
        assert_near(
            place(&out[1].numbers, corner),
            smooth.points[point as usize],
        );
    }
    assert_eq!(
        out[2].numbers,
        smooth
            .faces
            .iter()
            .map(|&face| face as f32)
            .collect::<Vec<_>>()
    );
    assert_eq!(out[3].numbers, [1.0, 2.0]);
    for (value, point) in out[4].numbers.as_chunks().0.iter().zip(&smooth.points) {
        assert_eq!(*value, other(point));
    }
    assert!(out[6].numbers.is_empty());

    // Linear ones are on the faces of the cage. Those are not flat, but at the points of
    // the cage there is no doubt.
    for &point in &points {
        assert!((0..smooth.points.len()).any(|index| place(&out[5].numbers, index) == point));
    }
    let without: Vec<_> = smooth_as(&cage, &points, &[], &FINE).unwrap().points;
    let with: Vec<_> = smooth_as(&cage, &points, &all, &FINE).unwrap().points;
    assert_eq!(without, with, "values do not change the shape");
}

#[test]
fn values_at_corners_can_jump() {
    // Two squares side by side.
    let mut cage = mesh("catmullClark", &[4, 4], &[0, 1, 4, 3, 1, 2, 5, 4]);
    cage.rules.face_varying = "cornersPlus1".to_owned();
    let points: Vec<_> = (0..6)
        .map(|i| vec3((i % 3) as f32, (i / 3) as f32, 0.0))
        .collect();
    // What the values become, each with the face it is in and the place it is at.
    let become_smooth = |numbers: &[f32], indices: &[i32]| {
        let list = values("faceVarying", numbers);
        let list = Given {
            indices,
            ..given(1, &list)
        };
        let smooth = evenly(4, &cage, &points, &[list]);
        let numbers = &smooth.values[0].as_ref().unwrap().numbers;
        let corners = smooth.mesh.corners.iter().enumerate();
        let all = corners.map(|(corner, &point)| {
            let place = smooth.points[point as usize];
            (smooth.faces[corner / 3], place.x, numbers[corner])
        });
        all.collect::<Vec<_>>()
    };

    // Each has its own values, from 0 to 1 and from 5 to 6.
    let numbers = [0.0, 1.0, 1.0, 0.0, 5.0, 6.0, 6.0, 5.0];
    for (face, x, value) in become_smooth(&numbers, &[0, 1, 1, 0, 2, 3, 3, 2]) {
        let start = [0.0, 5.0][face as usize];
        assert!((start..=start + 1.0).contains(&value), "{value}");
        assert!(x != 1.0 || value == [1.0, 5.0][face as usize], "{value}");
    }
    // With one index at the edge between them, that becomes smooth. By hand: the middle
    // one of 0, 1, 3 ends up at (0 + 4 * 1 + 3) / 6.
    let numbers = [0.0, 1.0, 1.0, 0.0, 1.0, 3.0, 3.0, 1.0];
    let middle = |all: Vec<(u32, f32, f32)>| {
        let middle: Vec<_> = all.into_iter().filter(|(_, x, _)| *x == 1.0).collect();
        assert!(!middle.is_empty());
        middle.into_iter().map(|(.., value)| value)
    };
    for value in middle(become_smooth(&numbers, &[0, 1, 1, 0, 1, 2, 2, 1])) {
        assert!((value - 7.0 / 6.0).abs() < 1e-6, "{value}");
    }
    // Equal values alone do not say that they belong together.
    assert!(middle(become_smooth(&numbers, &[])).all(|value| value == 1.0));
}

#[test]
fn each_word_makes_values_at_corners_linear_in_one_more_place() {
    // Four squares meet in the middle. There the value of the first one is 1, and all others
    // are 0, so it only stays 1 where it is linear. Squares with the same number share it.
    let places = [
        ("a corner", [0, 1, 1, 1], 2.0 / 3.0),
        ("three values meet", [0, 0, 1, 2], 2.0 / 3.0),
        ("others have a corner", [0, 0, 0, 1], 2.0 / 3.0),
        ("an edge", [0, 0, 1, 1], 2.0 / 3.0),
        ("no edge", [0, 0, 0, 0], 4.0 / 9.0),
    ];
    let words = [
        "none",
        "cornersOnly",
        "cornersPlus1",
        "cornersPlus2",
        "boundaries",
        "all",
    ];
    let (mut cage, points) = grid(2);
    const MIDDLE: i32 = 4;
    for (linear, word) in words.into_iter().enumerate() {
        cage.rules.face_varying = word.to_owned();
        for (number, (place, shares, smooth)) in places.into_iter().enumerate() {
            let corners = cage.corners.iter().enumerate();
            let indices = corners.map(|(corner, point)| shares[corner / 4] * 9 + point);
            let indices: Vec<_> = indices.collect();
            let numbers: Vec<_> = indices.iter().map(|&i| f32::from(i == MIDDLE)).collect();
            let list = values("faceVarying", &numbers);
            let list = Given {
                indices: &indices,
                ..given(1, &list)
            };
            let made = evenly(1, &cage, &points, &[list]);
            let middle = at(&made, points[MIDDLE as usize]);
            let mut corners = made.mesh.corners.iter().enumerate();
            let corner = corners.position(|(corner, &point)| {
                made.faces[corner / 3] == 0 && middle.contains(&(point as usize))
            });
            let found = made.values[0].as_ref().unwrap().numbers[corner.unwrap()];
            let expected = if number < linear { 1.0 } else { smooth };
            assert!((found - expected).abs() < 1e-6, "{word}, {place}: {found}");
        }
    }
}

#[test]
fn linear_values_stay_linear() {
    // The cube becomes round, but its values stay on its sides.
    let (mut cage, points) = cube("catmullClark");
    let corners = cage.corners.clone();
    let at_corners: Vec<_> = corners
        .iter()
        .map(|&point| points[point as usize])
        .collect();
    for (spread, numbers, rule, indices) in [
        ("varying", &points, "none", &[][..]),
        ("faceVarying", &at_corners, "all", &corners),
        ("faceVarying", &at_corners, "cornersPlus1", &[]),
    ] {
        cage.rules.face_varying = rule.to_owned();
        let list = values(spread, bytemuck::cast_slice(numbers));
        let list = Given {
            indices,
            ..given(3, &list)
        };
        let smooth = evenly(4, &cage, &points, &[list]);
        let out = smooth.values[0].as_ref().unwrap();
        for value in bytemuck::cast_slice::<_, Vec3>(&out.numbers) {
            assert!((value.abs().max_element() - 1.0).abs() < 1e-6);
        }
    }
}

#[test]
fn values_are_smooth_on_flat_meshes_too() {
    // Away from an outline, the rule makes x * x + 1/3 of the squares of 0, 1, 2 and so on.
    // The shape alone would not need any cuts.
    let (cage, points) = grid(4);
    let squares: Vec<f32> = points.iter().map(|point| point.x * point.x).collect();
    let list = values("vertex", &squares);
    let smooth = smooth(&cage, &points, &[given(1, &list)]).unwrap();
    let numbers = &smooth.values[0].as_ref().unwrap().numbers;
    for corners in triangles(&smooth) {
        let middle = |of: &dyn Fn(usize) -> f32| corners.map(of).iter().sum::<f32>() / 3.0;
        let x = middle(&|point| smooth.points[point].x);
        let found = middle(&|point| numbers[point]);
        if (1.0..3.0).contains(&x) {
            let expected = x * x + 1.0 / 3.0;
            assert!((found - expected).abs() < 0.01, "{found} at {x}");
        }
    }
    assert!(smooth.faces.len() <= FINE.always);
}

/// Cuts a surface so that it is off by a part of its size, and sees whether that is so.
fn as_needed((cage, points): (bridge::Mesh, Vec<Vec3>), part: f64) -> Smooth {
    let fineness = Fineness {
        off: part,
        turned: f64::INFINITY,
        cuts: 1,
        ..FINE
    };
    let coarse = smooth_as(&cage, &points, &[], &fineness).unwrap();
    let corners: Vec<_> = triangles(&coarse)
        .into_iter()
        .map(|corners| corners.map(|point| coarse.points[point]))
        .collect();
    let nearest = |point: &Vec3| {
        corners
            .iter()
            .map(|&corners| distance(*point, corners))
            .fold(f32::MAX, f32::min)
    };
    let fine = evenly(16, &cage, &points, &[]);
    let worst = fine.points.iter().map(nearest).fold(0.0, f32::max);
    let off = Faces::of(&cage).part(&points, part) as f32;
    assert!(
        (0.5 * off..2.0 * off).contains(&worst),
        "{}: {worst} of {off}",
        cage.smoothing
    );
    coarse
}

#[test]
fn there_are_as_many_triangles_as_the_eye_needs() {
    for closed in [
        cube("catmullClark"),
        ring("catmullClark", 8, 6),
        ring("loop", 8, 6),
        ring("bilinear", 8, 6),
    ] {
        assert_closed(&as_needed(closed, 1.0 / 300.0));
    }
    // Its faces have many cuts at one end, fewer at the other, and none at the sides.
    as_needed(cone(), 1.0 / 3000.0);

    // When it bends evenly, the light on it is even as well.
    for (cage, points) in [cube("catmullClark"), ring("catmullClark", 8, 6)] {
        let by_shape = Fineness {
            turned: f64::INFINITY,
            ..FINE
        };
        let [by_shape, by_both] = [by_shape, FINE].map(|fineness| {
            let smooth = smooth_as(&cage, &points, &[], &fineness).unwrap();
            smooth.faces.len()
        });
        assert_eq!(by_both, by_shape);
    }
}

/// A box from -1 to 1 with narrow faces along its edges. That is how people keep edges tight.
fn tight_box(narrow: f32) -> (bridge::Mesh, Vec<Vec3>) {
    let places = [-1.0, narrow - 1.0, 1.0 - narrow, 1.0];
    let mut points: Vec<Vec3> = Vec::new();
    let mut corners = Vec::new();
    for axis in 0..3 {
        for side in [-1.0, 1.0] {
            for face in 0..9 {
                let (i, j) = (face % 3, face / 3);
                let around = [(i, j), (i + 1, j), (i + 1, j + 1), (i, j + 1)];
                let mut around = around.map(|(i, j)| {
                    let mut point = [0.0; 3];
                    point[axis] = side;
                    point[(axis + 1) % 3] = places[i];
                    point[(axis + 2) % 3] = places[j];
                    Vec3::from(point)
                });
                if side < 0.0 {
                    around.reverse();
                }
                corners.extend(around.map(|point| {
                    let known = points.iter().position(|known| *known == point);
                    known.unwrap_or_else(|| {
                        points.push(point);
                        points.len() - 1
                    }) as i32
                }));
            }
        }
    }
    (mesh("catmullClark", &[4; 54], &corners), points)
}

/// Neither every edge nor small meshes get more cuts than they need.
const NO_MORE: Fineness = Fineness { cuts: 1, ..FINE };

/// Places inside of all triangles, each with the normal that the renderer makes for it.
fn inside(smooth: &Smooth) -> Vec<(Vec3, Vec3)> {
    let shares = (0..=10).flat_map(|a| (0..=10 - a).map(move |b| [a, b, 10 - a - b]));
    let shares: Vec<_> = shares
        .map(|shares| shares.map(|share| share as f32 / 10.0))
        .collect();
    let mut all = Vec::new();
    for corners in triangles(smooth) {
        for shares in &shares {
            let blend = |of: &[Vec3]| {
                let parts = corners.iter().zip(shares);
                parts.map(|(&corner, share)| of[corner] * share).sum()
            };
            let normal: Vec3 = blend(&smooth.normals);
            all.push((blend(&smooth.points), normal.normalize()));
        }
    }
    all
}

#[test]
fn light_is_even_up_to_a_tight_edge() {
    let look = |narrow: f32, fineness: &Fineness| {
        let (cage, points) = tight_box(narrow);
        let smooth = smooth_as(&cage, &points, &[], fineness).unwrap();
        assert_closed(&smooth);
        // The lid is flat nearly up to its edges, but the last point before each is far away.
        let is_on_lid = |place: Vec3| place.z > 0.99 && place.truncate().abs().max_element() < 0.98;
        let normals = inside(&smooth).into_iter();
        let on_lid = normals.filter(|(place, _)| is_on_lid(*place));
        let angles = on_lid.map(|(_, normal)| normal.angle_between(Vec3::Z));
        (angles.fold(0.0, f32::max), smooth.faces.len())
    };
    let by_shape = Fineness {
        turned: f64::INFINITY,
        ..NO_MORE
    };
    let (turned, _) = look(0.001, &by_shape);
    assert!(turned > 0.5, "there is nothing to repair: {turned}");
    let (turned, triangles) = look(0.001, &NO_MORE);
    assert!(turned < 0.01, "{turned}");
    // Only the faces at the corners of the box have to be cut in both directions. And in the end
    // the pieces are so small that nobody sees which way they face.
    let both_ways = 24 * 2 * 8 * 8;
    assert!(
        (both_ways..both_ways * 5 / 4).contains(&triangles),
        "{triangles}"
    );
    assert_eq!(look(1e-6, &NO_MORE).1, triangles);
}

#[test]
fn both_sides_of_a_sharp_edge_count() {
    // A sheet with a fold in the middle. One half is flat, the other turns up like a page, all
    // of it close to one place.
    for lifted in [3.0, 1.0] {
        let (mut cage, mut points) = grid(4);
        for point in &mut points {
            if point.x == 3.0 {
                point.x = 2.01;
            }
            if point.x > 2.0 && point.y == lifted {
                point.z = 1.0;
            }
        }
        cage.rules.creases = (10..15).collect();
        cage.rules.crease_lengths = vec![5];
        cage.rules.crease_sharpness = vec![10.0];
        let smooth = smooth_as(&cage, &points, &[], &NO_MORE).unwrap();
        let mut along: Vec<_> = smooth
            .points
            .iter()
            .filter(|point| point.y == 2.0 && (1.0..=2.0).contains(&point.x))
            .map(|point| point.x)
            .collect();
        along.sort_by(f32::total_cmp);
        along.dedup();
        assert!(along.len() > 3, "{lifted}: {along:?}");
    }
}

#[test]
fn a_wild_cage_does_not_become_endless() {
    let (cage, mut points) = ring("catmullClark", 60, 40);
    let mut chance = Chance(1);
    for point in &mut points {
        *point = vec3(chance.next(), chance.next(), chance.next());
    }
    let limited = Fineness {
        most: 20_000,
        ..FINE
    };
    let smooth = smooth_as(&cage, &points, &[], &limited).unwrap();
    assert!(
        (10_000..=20_000).contains(&smooth.faces.len()),
        "{}",
        smooth.faces.len()
    );
    assert_closed(&smooth);
    // It cannot have fewer than the cage.
    let limited = Fineness { most: 100, ..FINE };
    assert!(
        smooth_as(&cage, &points, &[], &limited)
            .unwrap()
            .faces
            .len()
            >= cage.counts.len()
    );

    // Nearly flat, but with edges that take many triangles to look right.
    let (cage, points) = tight_box(0.001);
    let limited = Fineness {
        most: 1000,
        ..NO_MORE
    };
    let smooth = smooth_as(&cage, &points, &[], &limited).unwrap();
    assert!(
        (500..=1000).contains(&smooth.faces.len()),
        "{}",
        smooth.faces.len()
    );
    assert_closed(&smooth);
}

#[test]
fn lists_that_do_not_fit_are_reported() {
    let (cage, points) = cube("catmullClark");
    let with = |change: &dyn Fn(&mut bridge::Rules)| {
        let mut cage = cage.clone();
        change(&mut cage.rules);
        smooth(&cage, &points, &[]).unwrap().missing
    };
    let creases = "The lists of its creases do not fit each other. It is smoothed without them.";
    let crease = |creases: &'static [i32], lengths: &'static [i32], sharp: &'static [f32]| {
        with(&move |rules| {
            rules.creases = creases.to_vec();
            rules.crease_lengths = lengths.to_vec();
            rules.crease_sharpness = sharp.to_vec();
        })
    };
    assert_eq!(crease(&[0, 1, 2], &[3], &[10.0]), [""; 0]);
    assert_eq!(crease(&[0, 1, 2], &[3], &[10.0, 5.0]), [""; 0]);
    assert_eq!(crease(&[0, 1, 2], &[2], &[10.0]), [creases]);
    assert_eq!(crease(&[0, 1, 2], &[3], &[10.0, 5.0, 1.0]), [creases]);
    assert_eq!(crease(&[0, 1, 2], &[3], &[]), [creases]);
    assert_eq!(crease(&[0, 1, 2], &[1, 2], &[1.0, 1.0]), [creases]);
    assert_eq!(crease(&[0, 1, 2], &[-1, 4], &[1.0, 1.0]), [creases]);
    assert_eq!(crease(&[0, 1, 8], &[3], &[10.0]), [creases]);
    assert_eq!(crease(&[0, 1, -1], &[3], &[10.0]), [creases]);
    assert_eq!(
        crease(&[0, 1, 0, 2, 3, 3], &[2, 2, 2], &[10.0, 10.0, 10.0]),
        ["Of its creases, 2 are not along the edge of a face. They are left out."]
    );
    let corner = |corners: &'static [i32], sharp: &'static [f32]| {
        with(&move |rules| {
            rules.corners = corners.to_vec();
            rules.corner_sharpness = sharp.to_vec();
        })
    };
    assert_eq!(corner(&[0, 1], &[10.0, f32::NAN]), [""; 0]);
    assert_eq!(
        corner(&[0, 1], &[10.0]),
        ["It has 2 sharp corners, but says of 1 how sharp they are. It is smoothed without them."]
    );
    assert_eq!(
        corner(&[0, 8, -1], &[10.0, 10.0, 10.0]),
        ["Of its sharp corners, 2 name a point that it does not have. They are left out."]
    );

    let error = |change: &dyn Fn(&mut bridge::Mesh)| {
        let mut cage = cage.clone();
        change(&mut cage);
        smooth(&cage, &points, &[]).unwrap_err()
    };
    assert_eq!(
        error(&|cage| cage.smoothing = "loop".to_owned()),
        "that is a rule for triangles, and one of its faces has 4 corners"
    );
    assert_eq!(
        error(&|cage| cage.smoothing = "round".to_owned()),
        "that cannot be done: `round` is not one of USD's words for how a mesh is smoothed"
    );
    assert_eq!(
        error(&|cage| cage.rules.boundary = String::new()),
        "that cannot be done: `` is not one of USD's words for the outline of a smooth mesh"
    );
    assert_eq!(
        error(&|cage| cage.corners[3] = 9),
        "It uses the point 9, but has only 8."
    );
    assert_eq!(
        error(&|cage| (cage.counts, cage.corners) = Default::default()),
        "it has no faces"
    );

    let few = values("vertex", &[0.0; 6]);
    let odd = values("sideways", &[]);
    let list = [given(3, &few), given(3, &odd)];
    let smooth = smooth(&cage, &points, &list).unwrap();
    assert_eq!(
        smooth.values[0].as_ref().unwrap_err(),
        "It has 2 colors, but needs 8. They are not used."
    );
    assert_eq!(
        smooth.values[1].as_ref().unwrap_err(),
        "Its colors are spread in an unknown way, `sideways`. They are not used."
    );
}

#[test]
fn odd_meshes_do_no_harm() {
    // A line, a square, a point, and a triangle that uses a point twice, next to points
    // that nobody uses.
    let points: Vec<_> = (0..12)
        .map(|i| vec3((i % 3) as f32, (i / 3) as f32, 0.0))
        .collect();
    let mut odd = mesh(
        "catmullClark",
        &[2, 4, 1, 3],
        &[0, 1, 0, 1, 4, 3, 7, 1, 1, 4],
    );
    odd.holes = vec![0];
    let list = values("uniform", &[10.0, 11.0, 12.0, 13.0]);
    let smooth = evenly(1, &mesh("catmullClark", &[3], &[0, 1, 3]), &points, &[]);
    assert_eq!(smooth.faces, [0]);
    let odd = smooth_as(&odd, &points, &[given(1, &list)], &FINE).unwrap();
    assert!(odd.faces.contains(&1) && !odd.faces.contains(&0) && !odd.faces.contains(&2));
    let numbers = &odd.values[0].as_ref().unwrap().numbers;
    assert!(
        numbers
            .iter()
            .zip(&odd.faces)
            .all(|(value, &face)| *value == 10.0 + face as f32)
    );

    // Three faces at one edge, like the pages of a book.
    let points = [
        Vec3::ZERO,
        Vec3::Y,
        Vec3::X,
        vec3(1.0, 1.0, 0.0),
        Vec3::Z,
        vec3(0.0, 1.0, 1.0),
        -Vec3::X,
        vec3(-1.0, 1.0, 0.0),
    ];
    let book = mesh(
        "catmullClark",
        &[4; 3],
        &[0, 2, 3, 1, 0, 4, 5, 1, 0, 6, 7, 1],
    );
    let smooth = evenly(4, &book, &points, &[]);
    assert_eq!(smooth.faces.len(), 3 * 4 * 4 * 2);
    assert_eq!(
        at(&smooth, Vec3::ZERO).len(),
        3,
        "each page has its own normal"
    );

    // All points in one place, which has no size, and a mesh far away from zero, where
    // numbers are rounded so much that it is not smooth at all.
    let (cage, points) = ring("catmullClark", 60, 40);
    let zero = vec![Vec3::ZERO; points.len()];
    let one_place = vec![vec3(0.1, 0.2, 0.3); points.len()];
    let far: Vec<_> = points.iter().map(|&point| point * 1e-3 + 1e3).collect();
    for points in [zero, one_place, far] {
        let smooth = super::smooth(&cage, &points, &[]).unwrap();
        assert!(
            smooth.faces.len() < 4 * cage.corners.len(),
            "{}",
            smooth.faces.len()
        );
    }

    // Anything else that only chance could think of.
    let mut chance = Chance(11);
    for round in 0..3000 {
        let smoothing = ["catmullClark", "loop", "bilinear"][round % 3];
        let counts: Vec<i32> = (0..1 + chance.below(8))
            .map(|_| {
                if smoothing == "loop" {
                    3
                } else {
                    chance.below(7) as i32
                }
            })
            .collect();
        let corners: Vec<i32> = (0..counts.iter().sum())
            .map(|_| chance.below(9) as i32)
            .collect();
        let points: Vec<_> = (0..9)
            .map(|_| vec3(chance.next(), chance.next(), chance.next()))
            .collect();
        let mut odd = mesh(smoothing, &counts, &corners);
        odd.left_handed = round % 2 == 0;
        odd.rules.boundary = ["none", "edgeOnly", "edgeAndCorner"][chance.below(3)].to_owned();
        odd.rules.face_varying = [
            "none",
            "cornersOnly",
            "cornersPlus1",
            "cornersPlus2",
            "boundaries",
            "all",
        ][chance.below(6)]
        .to_owned();
        odd.rules.triangles = ["catmullClark", "smooth"][chance.below(2)].to_owned();
        odd.holes = (0..chance.below(2))
            .map(|_| chance.below(counts.len()) as i32)
            .collect();
        odd.rules.creases = (0..2 * chance.below(4))
            .map(|_| chance.below(9) as i32)
            .collect();
        odd.rules.crease_lengths = vec![2; odd.rules.creases.len() / 2];
        odd.rules.crease_sharpness = odd
            .rules
            .crease_lengths
            .iter()
            .map(|_| chance.next() * 12.0)
            .collect();
        odd.rules.corners = (0..chance.below(3))
            .map(|_| chance.below(9) as i32)
            .collect();
        odd.rules.corner_sharpness = odd
            .rules
            .corners
            .iter()
            .map(|_| chance.next() * 12.0)
            .collect();
        let numbers: Vec<f32> = corners.iter().map(|_| chance.below(3) as f32).collect();
        let lists = [
            values("faceVarying", &numbers),
            values("vertex", &[1.0; 9]),
            values("varying", &[2.0; 9]),
        ];
        let indices: Vec<i32> = numbers.iter().map(|&number| number as i32).collect();
        let mut list: Vec<_> = lists.iter().map(|list| given(1, list)).collect();
        list[0].indices = &indices[..indices.len() * chance.below(2)];
        let Ok(smooth) = super::smooth(&odd, &points, &list) else {
            assert!(counts.iter().all(|&count| count < 3), "{odd:?}");
            continue;
        };
        assert!(
            smooth
                .points
                .iter()
                .chain(&smooth.normals)
                .all(|point| point.is_finite()),
            "{odd:?}"
        );
        for triangle in triangles(&smooth) {
            assert!(
                triangle
                    .into_iter()
                    .all(|point| point < smooth.points.len())
            );
        }
        assert_eq!(smooth.normals.len(), smooth.points.len());
        let count = |list: usize| smooth.values[list].as_ref().unwrap().numbers.len();
        assert_eq!(
            [count(0), count(1), count(2)],
            [
                3 * smooth.faces.len(),
                smooth.points.len(),
                smooth.points.len()
            ]
        );
    }
}
