//! Makes the smooth surface that a cage stands for.
//!
//! In most USD files the faces of a mesh are not what people mean. They are a cage, and a
//! rule says which smooth surface it stands for. OpenSubdiv knows that surface. Here it is
//! cut into triangles that lie on it, as many as the eye needs. What comes out is a mesh
//! like any other, so everything that follows can stay as it is.

use std::borrow::Cow;
use std::collections::HashMap;

use glam::Vec3;

use crate::bridge::{self, ByCorner, Cage};
use crate::mesh::Cut;

/// Values that are spread over a mesh, such as colors.
pub struct Given<'a> {
    /// What they are, for the message when they do not fit.
    pub name: &'a str,
    /// How many numbers make one value.
    pub width: usize,
    pub values: &'a bridge::Values,
    /// The file's own indices, if there are some. For values that belong to corners they say
    /// where these are smooth.
    pub indices: &'a [i32],
}

/// Triangles on the smooth surface.
#[derive(Debug)]
pub struct Smooth {
    /// Not to be smoothed any more, and without holes.
    pub mesh: bridge::Mesh,
    /// At a sharp edge there are several in one place, one for each side.
    pub points: Vec<Vec3>,
    /// One for each point, on the outside. Zero where the surface has none.
    pub normals: Vec<Vec3>,
    /// What was given, in the same order and spread in the same way. Or why it is not used.
    pub values: Vec<Result<bridge::Values, String>>,
    /// For each triangle the face of the cage that it is a part of.
    #[cfg_attr(
        not(test),
        expect(dead_code, reason = "faces do not have materials of their own yet")
    )]
    pub faces: Vec<u32>,
    /// What is not as the file wants it.
    pub missing: Vec<String>,
}

/// How many triangles a surface becomes.
struct Fineness {
    /// How far an edge may be from the surface, as a part of the size of the cage. The middle
    /// of a face that bends in both directions can be off by twice that.
    off: f64,
    /// Every edge gets this many cuts, as long as that makes no more than so many triangles.
    /// Not for the shape, but so that values become smooth on flat meshes too.
    cuts: i32,
    always: usize,
    /// It does not become more triangles than this, unless the cage has more faces already.
    most: usize,
}

const FINE: Fineness = Fineness {
    off: 1.0 / 4000.0,
    cuts: 8,
    always: 2000,
    most: 200_000,
};

/// Smooths a mesh by the rules it brings. Gives a reason when that is impossible.
pub fn smooth(mesh: &bridge::Mesh, points: &[Vec3], given: &[Given]) -> Result<Smooth, String> {
    smooth_as(mesh, points, given, &FINE)
}

fn smooth_as(
    mesh: &bridge::Mesh,
    points: &[Vec3],
    given: &[Given],
    fineness: &Fineness,
) -> Result<Smooth, String> {
    // OpenSubdiv does not notice when a mesh contradicts itself. This does.
    Cut::new(mesh, points)?;
    let faces = Faces::of(mesh);
    if faces.counts.is_empty() {
        return Err("it has no faces".to_owned());
    }
    if mesh.smoothing == "loop"
        && let Some(count) = faces.counts.iter().find(|&&count| count != 3)
    {
        return Err(format!(
            "that is a rule for triangles, and one of its faces has {count} corners"
        ));
    }
    let mut missing = Vec::new();
    let (sharp_points, point_sharpness) = sharp_points(&mesh.rules, points.len(), &mut missing);
    let (sharp_edges, edge_sharpness) = sharp_edges(&mesh.rules, points.len(), &mut missing);

    let mut smooth = Columns::default();
    let mut linear = Columns::default();
    let mut by_corner = Vec::new();
    smooth.add(3, bytemuck::cast_slice(points));
    let mut ways = Vec::with_capacity(given.len());
    for given in given {
        let numbers = &given.values.numbers;
        ways.push(
            check(mesh, points.len(), given).map(|()| match given.values.spread.as_str() {
                "vertex" => Way::Smooth(smooth.add(given.width, numbers)),
                "varying" => Way::Linear(linear.add(given.width, numbers)),
                "faceVarying" => {
                    by_corner.push(faces.share(given));
                    Way::ByCorner(by_corner.len() - 1)
                }
                "uniform" => Way::ByFace,
                _ => Way::Everywhere,
            }),
        );
    }

    let triangles: usize = faces.counts.iter().map(|&count| count as usize - 2).sum();
    let least = (fineness.always as f64 / triangles as f64).sqrt() as i32;
    let finer = bridge::smooth(&Cage {
        counts: &faces.counts,
        corners: &faces.corners,
        holes: &faces.holes,
        left_handed: mesh.left_handed,
        scheme: &mesh.smoothing,
        boundary: &mesh.rules.boundary,
        face_varying: &mesh.rules.face_varying,
        triangles: &mesh.rules.triangles,
        sharp_points: &sharp_points,
        point_sharpness: &point_sharpness,
        sharp_edges: &sharp_edges,
        edge_sharpness: &edge_sharpness,
        smooth: &smooth.rows(),
        smooth_width: smooth.width,
        linear: &linear.rows(),
        linear_width: linear.width,
        by_corner,
        off: faces.off(points, fineness.off),
        least: least.clamp(1, fineness.cuts),
        most: fineness.most,
    })
    .map_err(|error| format!("that cannot be done: {error}"))?;

    if finer.lost_edges > 0 {
        missing.push(format!(
            "Of its creases, {} are not along the edge of a face. They are left out.",
            finer.lost_edges
        ));
    }
    let parts: Vec<u32> = finer
        .faces
        .iter()
        .map(|&face| faces.numbers[face as usize])
        .collect();
    let values = ways.into_iter().zip(given).map(|(way, given)| {
        let numbers = &given.values.numbers;
        let numbers = match way? {
            Way::Smooth(first) => smooth.take(&finer.smooth, first, given.width),
            Way::Linear(first) => linear.take(&finer.linear, first, given.width),
            Way::ByCorner(list) => finer.by_corner[list].numbers.clone(),
            Way::ByFace => {
                let value = |&face: &u32| &numbers[face as usize * given.width..][..given.width];
                parts.iter().flat_map(value).copied().collect()
            }
            Way::Everywhere => numbers.clone(),
        };
        Ok(bridge::Values {
            numbers,
            spread: given.values.spread.clone(),
            color_space: given.values.color_space.clone(),
        })
    });
    Ok(Smooth {
        values: values.collect(),
        points: bytemuck::cast_slice(&smooth.take(&finer.smooth, 0, 3)).to_vec(),
        normals: bytemuck::cast_slice(&finer.normals).to_vec(),
        mesh: bridge::Mesh {
            counts: vec![3; parts.len()],
            corners: finer.corners,
            left_handed: mesh.left_handed,
            smoothing: "none".to_owned(),
            ..Default::default()
        },
        faces: parts,
        missing,
    })
}

/// How some values get to the finer mesh.
enum Way {
    /// They are part of what becomes smooth, from this column on.
    Smooth(usize),
    Linear(usize),
    /// They are the list with this number.
    ByCorner(usize),
    ByFace,
    Everywhere,
}

/// Finds values that do not fit the mesh.
fn check(mesh: &bridge::Mesh, points: usize, given: &Given) -> Result<(), String> {
    let (name, found) = (given.name, given.values.numbers.len());
    let expected = match given.values.spread.as_str() {
        "" => 0,
        "constant" => 1,
        "uniform" => mesh.counts.len(),
        "varying" | "vertex" => points,
        "faceVarying" => mesh.corners.len(),
        other => {
            return Err(format!(
                "Its {name} are spread in an unknown way, `{other}`. They are not used."
            ));
        }
    };
    if found == expected * given.width {
        return Ok(());
    }
    Err(format!(
        "It has {} {name}, but needs {expected}. They are not used.",
        found / given.width
    ))
}

/// The faces of a mesh, without those that are only a line or a point.
struct Faces {
    /// What number each one has in the mesh.
    numbers: Vec<u32>,
    counts: Vec<i32>,
    corners: Vec<i32>,
    /// Where each corner is in the mesh's list of corners.
    places: Vec<usize>,
    holes: Vec<i32>,
}

impl Faces {
    fn of(mesh: &bridge::Mesh) -> Self {
        let mut faces = Self {
            numbers: Vec::with_capacity(mesh.counts.len()),
            counts: Vec::with_capacity(mesh.counts.len()),
            corners: Vec::with_capacity(mesh.corners.len()),
            places: Vec::with_capacity(mesh.corners.len()),
            holes: Vec::new(),
        };
        let mut first = 0;
        for (number, &count) in mesh.counts.iter().enumerate() {
            let places = first..first + count as usize;
            first = places.end;
            if count >= 3 {
                faces.numbers.push(number as u32);
                faces.counts.push(count);
                faces.corners.extend(&mesh.corners[places.clone()]);
                faces.places.extend(places);
            }
        }
        // A hole is not shown, but its neighbors are as smooth as if it were there.
        let hole = |&hole: &i32| faces.numbers.binary_search(&(hole as u32)).ok();
        faces.holes = mesh
            .holes
            .iter()
            .filter_map(hole)
            .map(|hole| hole as i32)
            .collect();
        faces
    }

    /// How far the triangles may be from the surface: a part of the diagonal of the box
    /// around the cage, but not less than what its points are rounded to.
    fn off(&self, points: &[Vec3], part: f64) -> f64 {
        let (mut low, mut high) = (Vec3::INFINITY, Vec3::NEG_INFINITY);
        for &corner in &self.corners {
            low = low.min(points[corner as usize]);
            high = high.max(points[corner as usize]);
        }
        let size = (high.as_dvec3() - low.as_dvec3()).length();
        let rounding = low.abs().max(high.abs()).max_element() * f32::EPSILON;
        (size * part).max(f64::from(rounding))
    }

    /// Finds out where values that belong to corners are smooth, and where they can jump.
    /// USD says that they are smooth between corners with the same index. Without indices
    /// each face stands alone.
    fn share(&self, given: &Given) -> ByCorner {
        let Given { width, values, .. } = *given;
        let mut shared = ByCorner {
            width,
            places: Vec::with_capacity(self.corners.len()),
            numbers: Vec::with_capacity(values.numbers.len()),
        };
        let mut known = HashMap::new();
        for &place in &self.places {
            let index = given.indices.get(place).copied();
            let next = known.len() as i32;
            let number = *known.entry(index.ok_or(place)).or_insert(next);
            if number == next {
                shared
                    .numbers
                    .extend(&values.numbers[place * width..][..width]);
            }
            shared.places.push(number);
        }
        shared
    }
}

/// Several lists of values side by side, with one row for each point.
#[derive(Default)]
struct Columns<'a> {
    lists: Vec<(usize, &'a [f32])>,
    width: usize,
}

impl<'a> Columns<'a> {
    /// Says which column is the first of these.
    fn add(&mut self, width: usize, numbers: &'a [f32]) -> usize {
        self.lists.push((width, numbers));
        self.width += width;
        self.width - width
    }

    fn rows(&self) -> Cow<'a, [f32]> {
        match self.lists[..] {
            [] => Cow::Borrowed(&[]),
            [(_, numbers)] => Cow::Borrowed(numbers),
            [(width, numbers), ..] => {
                let mut rows = Vec::with_capacity(numbers.len() / width * self.width);
                for row in 0..numbers.len() / width {
                    for &(width, numbers) in &self.lists {
                        rows.extend(&numbers[row * width..][..width]);
                    }
                }
                Cow::Owned(rows)
            }
        }
    }

    /// Takes some columns out of other rows of this kind.
    fn take(&self, rows: &[f32], first: usize, width: usize) -> Vec<f32> {
        let rows = rows.chunks_exact(self.width);
        rows.flat_map(|row| &row[first..][..width])
            .copied()
            .collect()
    }
}

/// The points that stay sharp, and how much.
fn sharp_points(
    rules: &bridge::Rules,
    points: usize,
    missing: &mut Vec<String>,
) -> (Vec<i32>, Vec<f32>) {
    if rules.corners.len() != rules.corner_sharpness.len() {
        missing.push(format!(
            "It has {} sharp corners, but says of {} how sharp they are. It is smoothed \
             without them.",
            rules.corners.len(),
            rules.corner_sharpness.len()
        ));
        return Default::default();
    }
    let all = rules.corners.iter().zip(&rules.corner_sharpness);
    let there = all.filter(|&(&point, _)| (point as usize) < points);
    let there: (Vec<_>, Vec<_>) = there.map(|(&point, &how)| (point, sharpness(how))).unzip();
    let lost = rules.corners.len() - there.0.len();
    if lost > 0 {
        missing.push(format!(
            "Of its sharp corners, {lost} name a point that it does not have. They are left out."
        ));
    }
    there
}

/// The edges that stay sharp, with two points each, and how much.
fn sharp_edges(
    rules: &bridge::Rules,
    points: usize,
    missing: &mut Vec<String>,
) -> (Vec<i32>, Vec<f32>) {
    let lengths = &rules.crease_lengths;
    let all: i64 = lengths.iter().map(|&length| i64::from(length)).sum();
    let known = rules.crease_sharpness.len();
    let is_for_each_chain = known == lengths.len();
    if lengths.iter().any(|&length| length < 2)
        || all != rules.creases.len() as i64
        || !(is_for_each_chain || known as i64 == all - lengths.len() as i64)
        || rules.creases.iter().any(|&point| point as usize >= points)
    {
        let what = "The lists of its creases do not fit each other. It is smoothed without them.";
        missing.push(what.to_owned());
        return Default::default();
    }
    let mut chains = &rules.creases[..];
    let (mut ends, mut sharp) = (Vec::new(), Vec::new());
    for (number, &length) in lengths.iter().enumerate() {
        let (chain, rest) = chains.split_at(length as usize);
        chains = rest;
        for edge in chain.windows(2) {
            let place = if is_for_each_chain {
                number
            } else {
                sharp.len()
            };
            ends.extend(edge);
            sharp.push(sharpness(rules.crease_sharpness[place]));
        }
    }
    (ends, sharp)
}

/// Ten is sharp for good, and nothing is more than that. What is not a number is not sharp.
fn sharpness(given: f32) -> f32 {
    if given > 0.0 { given.min(10.0) } else { 0.0 }
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use glam::vec3;

    use super::*;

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
        let turn = std::f32::consts::TAU;
        let points = (0..around * across).map(|i| {
            let (u, v) = (
                (i / across) as f32 / around as f32 * turn,
                (i % across) as f32 / across as f32 * turn,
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

    /// Cuts every edge equally often.
    fn evenly(cuts: usize, mesh: &bridge::Mesh, points: &[Vec3], given: &[Given]) -> Smooth {
        let fineness = Fineness {
            off: f64::INFINITY,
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

        let tetrahedron = [[0, 1, 2], [0, 3, 1], [0, 2, 3], [1, 3, 2]];
        let points = [
            vec3(1.0, 1.0, 1.0),
            vec3(-1.0, -1.0, 1.0),
            vec3(1.0, -1.0, -1.0),
            vec3(-1.0, 1.0, -1.0),
        ];
        let smooth = evenly(
            4,
            &mesh("loop", &[3; 4], tetrahedron.as_flattened()),
            &points,
            &[],
        );
        for corner in points {
            assert_eq!(at(&smooth, corner / 5.0).len(), 1);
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
            if smooth.faces.len() > 5 && triangle.iter().all(|&point| smooth.points[point].z == 1.0)
            {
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
        let two: Vec<f32> = points.iter().flat_map(|point| [point.y, point.x]).collect();
        let lists = [
            values("vertex", numbers),
            values("faceVarying", &at_corners),
            values("uniform", &by_face),
            values("constant", &[1.0, 2.0]),
            values("vertex", &two),
            values("varying", numbers),
            values("", &[]),
        ];
        let widths = [3, 3, 1, 2, 2, 3, 3];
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
            assert_eq!(*value, [point.y, point.x]);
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
    fn there_are_as_many_triangles_as_the_eye_needs() {
        /// How far a point is from a triangle.
        fn distance(point: Vec3, [a, b, c]: [Vec3; 3]) -> f32 {
            let normal = (b - a).cross(c - a).normalize_or_zero();
            let inside = |a: Vec3, b: Vec3| (b - a).cross(point - a).dot(normal) >= 0.0;
            if inside(a, b) && inside(b, c) && inside(c, a) {
                return (point - a).dot(normal).abs();
            }
            let edge = |a: Vec3, b: Vec3| {
                let along = ((point - a).dot(b - a) / (b - a).length_squared()).clamp(0.0, 1.0);
                point.distance(a + (b - a) * along)
            };
            edge(a, b).min(edge(b, c)).min(edge(c, a))
        }
        for (cage, points) in [
            cube("catmullClark"),
            ring("catmullClark", 8, 6),
            ring("loop", 8, 6),
            ring("bilinear", 8, 6),
        ] {
            let coarse = Fineness {
                off: 1.0 / 300.0,
                cuts: 1,
                ..FINE
            };
            let coarse = smooth_as(&cage, &points, &[], &coarse).unwrap();
            assert_closed(&coarse);
            let off = Faces::of(&cage).off(&points, 1.0 / 300.0) as f32;
            let corners: Vec<_> = triangles(&coarse)
                .into_iter()
                .map(|corners| corners.map(|point| coarse.points[point]))
                .collect();
            let fine = evenly(16, &cage, &points, &[]);
            let nearest = |point: &Vec3| {
                corners
                    .iter()
                    .map(|&corners| distance(*point, corners))
                    .fold(f32::MAX, f32::min)
            };
            let worst = fine.points.iter().map(nearest).fold(0.0, f32::max);
            assert!(
                (0.5 * off..2.0 * off).contains(&worst),
                "{}: {worst} of {off}",
                cage.smoothing
            );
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
    }

    #[test]
    fn lists_that_do_not_fit_are_reported() {
        let (cage, points) = cube("catmullClark");
        let with = |change: &dyn Fn(&mut bridge::Rules)| {
            let mut cage = cage.clone();
            change(&mut cage.rules);
            smooth(&cage, &points, &[]).unwrap().missing
        };
        let creases =
            "The lists of its creases do not fit each other. It is smoothed without them.";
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
            [
                "It has 2 sharp corners, but says of 1 how sharp they are. It is smoothed without them."
            ]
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
        let one_place = vec![vec3(0.1, 0.2, 0.3); points.len()];
        let far: Vec<_> = points.iter().map(|&point| point * 1e-3 + 1e3).collect();
        for points in [one_place, far] {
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
}
