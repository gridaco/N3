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
    pub faces: Vec<u32>,
    /// What is not as the file wants it.
    pub missing: Vec<String>,
}

/// How many triangles a surface becomes.
struct Fineness {
    /// How far an edge may be from the surface, as a part of the size of the cage. The middle
    /// of a face that bends in both directions can be off by twice that.
    off: f64,
    /// How far the normals between two points may be from those of the surface, as an angle. When
    /// the points are closer than `seen`, a part of the size as well, that may be more: twice as
    /// much at half the distance.
    turned: f64,
    seen: f64,
    /// Every edge gets this many cuts, as long as that makes no more than so many triangles.
    /// Not for the shape, but so that values become smooth on flat meshes too.
    cuts: i32,
    always: usize,
    /// It does not become more triangles than this, unless the cage has more faces already.
    most: usize,
}

/// When eleven meshes filled a screen 1080 pixels high, no spot of them looked more than 0.026
/// different from a mesh eight times as close to the surface, on the scale on which `n3-compare`
/// allows 0.02. Twice as far from the surface it was 0.052, and half as far 0.014, but with 1.6
/// times as many triangles.
///
/// A triangle takes about a hundred bytes on the graphics card, so that a hundred meshes with
/// `most` triangles need two gigabytes. The eleven had 35,000 on average.
///
/// None of that shows a wide face beside a narrow one, which is as flat as it can be and still
/// mirrors the wrong things: the light on it turned over a tenth of the way instead of right at
/// the edge. On a golden ball full of tight edges, such places looked up to 0.35 different, and
/// with these normals like all others. With half of `turned` nothing got better that chance does
/// not explain, but a chess set had a quarter more triangles. Like this it has 7 % more.
const FINE: Fineness = Fineness {
    off: 1.0 / 8000.0,
    turned: 0.04,
    seen: 1.0 / 250.0,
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
        off: faces.part(points, fineness.off),
        turned: fineness.turned,
        seen: faces.part(points, fineness.seen),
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
            width: given.width,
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

    /// A part of the diagonal of the box around the cage, but not less than what its points are
    /// rounded to.
    fn part(&self, points: &[Vec3], part: f64) -> f64 {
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
mod tests;
