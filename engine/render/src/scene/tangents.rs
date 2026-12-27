//! How normal maps lie on shapes.
//!
//! The programs that make such maps follow the rules of [MikkTSpace], so this does as well. Any other
//! tangents would show the edges of the triangles.
//!
//! [MikkTSpace]: http://www.mikktspace.com

#[cfg(test)]
mod tests;

use bytemuck::Zeroable;
use glam::{Vec2, Vec3, Vec4};

use super::shape::{Shape, Values};
use crate::SceneError;
use crate::threads::each;

/// Works out how normal maps lie on a shape.
///
/// A good part of the work is to find out which corners go together, and that rarely changes when
/// only points and normals do. So this remembers it, for a shape that bends again and again. What
/// comes out does not depend on what was there before.
#[derive(Debug, Default)]
pub struct Tangents {
    known: Option<(Seams, Groups)>,
}

impl Tangents {
    /// `places` are those where the shape reads the map. Returns a tangent for each corner of each
    /// triangle, for [`Step::Bend`](crate::Step::Bend).
    pub fn of(&mut self, shape: &Shape, places: Values<Vec2>) -> Result<Vec<Vec4>, SceneError> {
        shape.check()?;
        shape.check_values("places on the map", &places)?;
        let corners = corners_of(shape, &places);
        let seams = Seams::of(&corners);
        let known = self.known.take_if(|(known, _)| *known == seams);
        let groups = known.map_or_else(|| Groups::of(&seams), |(_, groups)| groups);
        let (seams, groups) = self.known.insert((seams, groups));
        Ok(groups.tangents(&corners, &seams.sides))
    }
}

/// No corner, triangle or group has this number.
const NONE: u32 = u32::MAX;

/// Where the map has no direction, any will do.
const ANY: Vec4 = Vec4::new(1.0, 0.0, 0.0, -1.0);

/// A corner of a triangle. Each has three, and shares none of them.
#[derive(Debug, Clone, Copy, bytemuck::Pod, Zeroable)]
#[repr(C)]
struct Corner {
    point: Vec3,
    normal: Vec3,
    /// On the map.
    place: Vec2,
}

fn corners_of(shape: &Shape, places: &Values<Vec2>) -> Vec<[Corner; 3]> {
    each(shape.triangles.len(), |triangle| {
        let points = shape.triangles[triangle].map(|point| shape.points[point as usize]);
        let [a, b, c] = points;
        std::array::from_fn(|corner| {
            let normal = match &shape.normals {
                Some(normals) => normals.at(triangle, corner, shape.triangles),
                None => (b - a).cross(c - a),
            };
            Corner {
                point: points[corner],
                normal: normal.normalize_or_zero(),
                place: places.at(triangle, corner, shape.triangles),
            }
            .with_one_zero()
        })
    })
}

impl Corner {
    /// There are two zeros. Adding one of them makes the other the same, so equal corners have equal bits.
    fn with_one_zero(self) -> Self {
        Self {
            point: self.point + 0.0,
            normal: self.normal + 0.0,
            place: self.place + 0.0,
        }
    }

    fn bits(&self) -> [u64; 4] {
        bytemuck::cast(*self)
    }
}

/// How a triangle lies on the map.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Side {
    Front,
    /// The map is mirrored there.
    Back,
    /// It has no area on the map, so it goes along with its neighbors.
    Either,
    /// Two of its corners are in the same place, and nobody sees it.
    Gone,
}

/// Where the map goes to the right and where it goes up on a triangle, and twice the area that the
/// triangle has on the map. That is negative where the map is mirrored.
fn directions([a, b, c]: &[Corner; 3]) -> ([Vec3; 2], f32) {
    let (one, two) = (b.place - a.place, c.place - a.place);
    let right = two.y * (b.point - a.point) - one.y * (c.point - a.point);
    let up = one.x * (c.point - a.point) - two.x * (b.point - a.point);
    ([right, up], one.perp_dot(two))
}

fn side(corners: &[Corner; 3]) -> Side {
    let [a, b, c] = corners.map(|corner| corner.point);
    if a == b || b == c || c == a {
        return Side::Gone;
    }
    let (directions, area) = directions(corners);
    let is_there = |length: f32| length.abs() > f32::MIN_POSITIVE;
    if !is_there(area) || !directions.iter().all(|to| is_there(to.length())) {
        Side::Either
    } else if area > 0.0 {
        Side::Front
    } else {
        Side::Back
    }
}

/// Where a map can have seams on a shape.
#[derive(Debug, PartialEq, Eq)]
struct Seams {
    /// For each corner the first one that has the same point, normal and place on the map.
    first: Vec<u32>,
    /// One for each triangle.
    sides: Vec<Side>,
}

impl Seams {
    fn of(triangles: &[[Corner; 3]]) -> Self {
        let corners = triangles.as_flattened();
        Self {
            first: first_alike(corners.len(), |corner| corners[corner].bits()),
            sides: each(triangles.len(), |triangle| side(&triangles[triangle])),
        }
    }

    /// For each edge the triangle on its other side, if the map goes on there. The edge has the number of
    /// the corner where it starts.
    fn neighbors(&self) -> Vec<u32> {
        // Both triangles name the same two corners, in the other order.
        let ends = |start: usize| {
            let end = start - start % 3 + (start + 1) % 3;
            let [a, b] = [self.first[start], self.first[end]];
            (a.min(b) as usize, a.max(b))
        };
        let starts = || (0..self.first.len()).filter(|start| self.sides[start / 3] != Side::Gone);
        // All edges of the first lower corner, then those of the second, and so on. That takes a third
        // of the time of sorting them all.
        let mut places = vec![0; self.first.len()];
        for start in starts() {
            places[ends(start).0] += 1;
        }
        let mut count = 0;
        for place in &mut places {
            count += std::mem::replace(place, count);
        }
        let mut edges = vec![(NONE, NONE); count];
        for start in starts() {
            let (low, high) = ends(start);
            edges[places[low]] = (high, start as u32);
            places[low] += 1;
        }

        let mut neighbors = vec![NONE; self.first.len()];
        let mut rest = &mut edges[..];
        let mut done = 0;
        for (low, end) in (0..).zip(places) {
            let (of_low, others) = std::mem::take(&mut rest).split_at_mut(end - done);
            (rest, done) = (others, end);
            of_low.sort_unstable();
            for between in of_low.chunk_by(|(one, _), (other, _)| one == other) {
                let that_start = |low_end: bool| {
                    let starts = between.iter().map(|(_, start)| *start);
                    starts.filter(move |start| (self.first[*start as usize] == low) == low_end)
                };
                // Where more than two triangles meet at an edge, the first go with the first.
                for (one, other) in that_start(true).zip(that_start(false)) {
                    neighbors[one as usize] = other / 3;
                    neighbors[other as usize] = one / 3;
                }
            }
        }
        neighbors
    }
}

/// For each item the first one that is the same.
fn first_alike(count: usize, item: impl Fn(usize) -> [u64; 4]) -> Vec<u32> {
    // At least half of it stays empty, so the place of an item, or the end of the search, is always near.
    let mut places = vec![NONE; (2 * count).next_power_of_two()];
    let mask = places.len() - 1;
    let mix = |hash: u64, word: u64| {
        let hash = (hash ^ word).wrapping_mul(0x9e37_79b9_7f4a_7c15);
        hash ^ hash >> 32
    };
    let first = |number: usize| {
        let this = item(number);
        let mut place = this.into_iter().fold(0, mix) as usize & mask;
        loop {
            match places[place] {
                NONE => {
                    places[place] = number as u32;
                    return number as u32;
                }
                known if item(known as usize) == this => return known,
                _ => place = (place + 1) & mask,
            }
        }
    };
    (0..count).map(first).collect()
}

/// Corners that share a tangent: they are the same, and between their triangles is no seam.
#[derive(Debug, Default)]
struct Groups {
    /// All corners of the first group, then those of the second, and so on.
    corners: Vec<u32>,
    /// Where each group ends in this list, and whether the map is mirrored there.
    ends: Vec<(u32, bool)>,
    /// For each corner its group, if it has one.
    group: Vec<u32>,
}

impl Groups {
    /// Walks around every point, from triangle to triangle, until there is a seam.
    fn of(seams: &Seams) -> Self {
        let neighbors = seams.neighbors();
        let mut sides = seams.sides.clone();
        let mut groups = Self {
            group: vec![NONE; seams.first.len()],
            ..Self::default()
        };
        let mut todo = Vec::new();
        for start in 0..seams.first.len() {
            let side = seams.sides[start / 3];
            if groups.group[start] != NONE || matches!(side, Side::Either | Side::Gone) {
                continue;
            }
            let number = groups.ends.len() as u32;
            todo.push(start as u32 / 3);
            while let Some(triangle) = todo.pop() {
                let triangle = triangle as usize;
                let mut corners = 3 * triangle..3 * triangle + 3;
                let is_here = |corner: &usize| seams.first[*corner] == seams.first[start];
                let Some(corner) = corners.find(is_here) else {
                    continue;
                };
                if groups.group[corner] != NONE {
                    continue;
                }
                if sides[triangle] == Side::Either {
                    // The first group that gets here decides.
                    sides[triangle] = side;
                }
                if sides[triangle] != side {
                    continue;
                }
                groups.group[corner] = number;
                groups.corners.push(corner as u32);
                let before = 3 * triangle + (corner + 2) % 3;
                let beside = [before, corner].map(|edge| neighbors[edge]);
                todo.extend(beside.into_iter().filter(|&triangle| triangle != NONE));
            }
            let end = groups.corners.len() as u32;
            groups.ends.push((end, side == Side::Back));
        }
        groups
    }

    /// The corners of a group, and whether the map is mirrored there.
    fn at(&self, group: usize) -> (&[u32], bool) {
        let start = group.checked_sub(1).map_or(0, |before| self.ends[before].0);
        let (end, is_mirrored) = self.ends[group];
        (&self.corners[start as usize..end as usize], is_mirrored)
    }

    /// Around a point, every triangle counts by how much of the way around it takes.
    fn tangents(&self, triangles: &[[Corner; 3]], sides: &[Side]) -> Vec<Vec4> {
        let shares = each(triangles.len(), |triangle| match sides[triangle] {
            Side::Front | Side::Back => shares(&triangles[triangle]),
            Side::Either | Side::Gone => Zeroable::zeroed(),
        });
        let shares = shares.as_flattened();
        let sum = |of: &dyn Fn(&Share) -> bool, group: usize| {
            let (corners, is_mirrored) = self.at(group);
            let shares = corners.iter().map(|&corner| &shares[corner as usize]);
            let shares = shares.filter(|share| of(share));
            let sum: Vec3 = shares.map(|share| share.angle * share.right).sum();
            let sign = if is_mirrored { -1.0 } else { 1.0 };
            sum.normalize_or_zero().extend(sign)
        };
        let whole = each(self.ends.len(), |group| {
            let (corners, _) = self.at(group);
            let is_folded = (1..).zip(corners).any(|(next, &one)| {
                let mut others = corners[next..].iter();
                others.any(|&other| shares[one as usize].is_against(&shares[other as usize]))
            });
            (!is_folded).then(|| sum(&|_| true, group))
        });
        each(shares.len(), |corner| match self.group[corner] {
            NONE => ANY,
            group => whole[group as usize].unwrap_or_else(|| {
                let own = &shares[corner];
                sum(&|other| !own.is_against(other), group as usize)
            }),
        })
    }
}

/// What a corner adds to the tangent of its group, seen along the normal.
#[derive(Debug, Clone, Copy, Zeroable)]
struct Share {
    right: Vec3,
    up: Vec3,
    /// How much of the way around the point the triangle takes.
    angle: f32,
}

fn shares(corners: &[Corner; 3]) -> [Share; 3] {
    let ([right, up], area) = directions(corners);
    let [right, up] = [right, up].map(|to| to.normalize_or_zero() * area.signum());
    std::array::from_fn(|corner| {
        let Corner { point, normal, .. } = corners[corner];
        let along = |to: Vec3| (to - normal * normal.dot(to)).normalize_or_zero();
        let [next, last] = [1, 2].map(|on| along(corners[(corner + on) % 3].point - point));
        Share {
            right: along(right),
            up: along(up),
            angle: next.dot(last).clamp(-1.0, 1.0).acos(),
        }
    })
}

impl Share {
    /// Triangles that are folded onto each other do not count for each other.
    fn is_against(&self, other: &Self) -> bool {
        self.right.dot(other.right) <= -1.0 || self.up.dot(other.up) <= -1.0
    }
}
