//! A matte floor, and how to tell whether it, or something else, is as bright as it should be.

use super::*;

/// A large floor at height zero.
pub(super) fn floor() -> Mesh {
    let corner = |x: f32, z: f32| vec3(50.0 * x, 0.0, 50.0 * z);
    let points = vec![
        corner(-1.0, -1.0),
        corner(-1.0, 1.0),
        corner(1.0, 1.0),
        corner(1.0, -1.0),
    ];
    (points, vec![[0, 1, 2], [0, 2, 3]])
}

/// A look down at the middle of the floor.
pub(super) fn floor_shot() -> Shot {
    Shot {
        eye: dvec3(0.0, 6.0, 8.0),
        target: DVec3::ZERO,
        half_width: 0.4,
        size: uvec2(192, 128),
    }
}

/// What a picture of the floor should show, or one of anything else that changes smoothly.
pub(super) struct FloorPicture {
    size: UVec2,
    /// Pixels where a light ends have none, because some places in them are bright and
    /// others dark, and a few places cannot stand for all.
    pixels: Vec<Option<Vec3>>,
}

/// How far a picture is from what is right, as shares.
#[derive(Debug, Clone, Copy)]
pub(super) struct Off {
    /// All pixels together.
    pub total: f32,
    /// At a typical spot of a few pixels, and at the worst one.
    pub typical: f32,
    pub worst: f32,
}

impl Off {
    pub fn within(&self, limits: &Off) -> bool {
        self.total < limits.total && self.typical < limits.typical && self.worst < limits.worst
    }
}

impl FloorPicture {
    /// `brightness` tells how bright a point of the floor is.
    pub fn new(shot: &Shot, brightness: impl Fn(DVec3) -> Vec3) -> Self {
        Self::of_sight(shot, |ahead| {
            brightness(shot.eye - shot.eye.y / ahead.y * ahead)
        })
    }

    /// `brightness` tells how bright it is where a line of sight leads to.
    pub fn of_sight(shot: &Shot, brightness: impl Fn(DVec3) -> Vec3) -> Self {
        // Samples of a pixel also land on its neighbors, so there are two more on each side.
        let wide = shot.size + 4;
        let middles: Vec<Vec3> = (0..wide.element_product())
            .map(|i| {
                let place = uvec2(i % wide.x, i / wide.x).as_vec2() - 1.5;
                brightness(shot.ahead(place))
            })
            .collect();
        // Weights that spread as far as samples do are enough for what changes smoothly.
        let beside = spread_of_samples() / 2.0;
        let weights = [0.0, beside, 1.0 - 2.0 * beside, beside, 0.0];
        let of_pixel = |i: u32| {
            let corner = i / shot.size.x * wide.x + i % shot.size.x;
            let (mut sum, mut dark) = (Vec3::ZERO, 0);
            for (y, down) in (0..).zip(weights) {
                for (x, across) in (0..).zip(weights) {
                    let middle = middles[(corner + y * wide.x + x) as usize];
                    sum += down * across * middle;
                    dark += u32::from(middle == Vec3::ZERO);
                }
            }
            (dark % 25 == 0).then_some(sum)
        };
        Self {
            size: shot.size,
            pixels: (0..shot.size.element_product()).map(of_pixel).collect(),
        }
    }

    /// Leaves out all pixels that something else may have to do with.
    pub fn without(&self, shows_something_else: impl Fn(usize) -> bool) -> Self {
        let (wide, high) = (self.size.x as usize, self.size.y as usize);
        let is_near = |pixel: usize| {
            // Samples of a pixel also land on its neighbors.
            let (x, y) = (pixel % wide, pixel / wide);
            let mut rows = y.saturating_sub(2)..(y + 3).min(high);
            rows.any(|y| {
                let mut row = x.saturating_sub(2)..(x + 3).min(wide);
                row.any(|x| shows_something_else(y * wide + x))
            })
        };
        let pixels = (0..self.pixels.len()).map(|at| self.pixels[at].filter(|_| !is_near(at)));
        Self {
            size: self.size,
            pixels: pixels.collect(),
        }
    }

    pub fn compare(&self, colors: &[Vec3]) -> Off {
        const SIDE: u32 = 4;
        let columns = self.size.x / SIDE;
        let mut spots = vec![(Vec3::ZERO, Vec3::ZERO); (columns * self.size.y / SIDE) as usize];
        for (i, (ours, right)) in (0..).zip(colors.iter().zip(&self.pixels)) {
            if let Some(right) = right {
                let spot = i / self.size.x / SIDE * columns + i % self.size.x / SIDE;
                let (all_ours, all_right) = &mut spots[spot as usize];
                *all_ours += ours;
                *all_right += right;
            }
        }
        // Where hardly any light should be, a share of it says little.
        let (ours, right) = spots
            .iter()
            .copied()
            .reduce(|a, b| (a.0 + b.0, a.1 + b.1))
            .unwrap();
        let least = 0.03 * right.max_element() / spots.len() as f32;
        let off = |(ours, right): &(Vec3, Vec3)| {
            (ours - right).abs().max_element() / right.max_element().max(least)
        };
        let squares: f32 = spots.iter().map(|spot| off(spot).powi(2)).sum();
        Off {
            total: (ours / right - 1.0).abs().max_element(),
            typical: (squares / spots.len() as f32).sqrt(),
            worst: spots.iter().map(off).fold(0.0, f32::max),
        }
    }
}

/// The mean square of how far samples land from the middle of their pixel, along one side.
fn spread_of_samples() -> f32 {
    let places = (-150..=150).map(|i| f64::from(i) / 100.0);
    let all: f64 = places.clone().map(filter::window).sum();
    let squares: f64 = places.map(|x| x * x * filter::window(x)).sum();
    (squares / all) as f32
}
