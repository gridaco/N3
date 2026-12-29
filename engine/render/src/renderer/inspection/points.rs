//! Pick the marker that the GPU placed. The spatial index is rebuilt once
//! per projection and only if a host starts looking for points.

use glam::{UVec2, Vec2};

#[derive(Debug)]
pub struct PointMap {
    /// x and y from the top left, depth straight ahead, visibility
    /// (negative outside the view, zero behind something, one in front).
    points: Vec<[f32; 4]>,
    grid: UVec2,
    buckets: Vec<Vec<u32>>,
}

impl PointMap {
    pub(super) fn new(points: Vec<[f32; 4]>, size: UVec2) -> Self {
        let grid = (size + UVec2::splat(23)) / 24;
        let mut map = Self {
            points,
            grid,
            buckets: vec![Vec::new(); (grid.x * grid.y) as usize],
        };
        for (i, &[x, y, _, visible]) in map.points.iter().enumerate() {
            if visible < 0. {
                continue;
            }
            let cell = map.cell(Vec2::new(x, y));
            map.buckets[(cell.y * grid.x + cell.x) as usize].push(i as u32);
        }
        map
    }

    fn cell(&self, at: Vec2) -> UVec2 {
        (at * self.grid.as_vec2())
            .as_uvec2()
            .min(self.grid - UVec2::ONE)
    }

    /// Where the point is in the image, from the top left (0,0) to the
    /// bottom right (1,1), and whether the picture sees it.
    pub fn at(&self, index: u32) -> Option<(Vec2, bool)> {
        let &[x, y, _, visible] = self.points.get(index as usize)?;
        (visible >= 0.).then(|| (Vec2::new(x, y), visible > 0.))
    }

    /// All eligible centers inside a rectangle in image coordinates.
    /// Source order gives forward and backward cycling a stable order.
    pub fn within(&self, low: Vec2, high: Vec2, through: bool) -> Vec<u32> {
        self.points
            .iter()
            .enumerate()
            .filter_map(|(i, &[x, y, _, v])| {
                (v >= 0.
                    && (through || v > 0.)
                    && x >= low.x
                    && x <= high.x
                    && y >= low.y
                    && y <= high.y)
                    .then_some(i as u32)
            })
            .collect()
    }

    /// A generous ellipse in the same coordinates as [`Self::at`]. At
    /// coincident centers the closest to the camera wins even in X-ray.
    pub fn nearest(&self, at: Vec2, radius: Vec2, through: bool) -> Option<u32> {
        if radius.min_element() <= 0. {
            return None;
        }
        let start = self.cell(at - radius);
        let end = self.cell(at + radius);
        let mut best = None;
        for y in start.y..=end.y {
            for x in start.x..=end.x {
                for &index in &self.buckets[(y * self.grid.x + x) as usize] {
                    let [px, py, z, front] = self.points[index as usize];
                    if front == 0. && !through {
                        continue;
                    }
                    let distance = ((Vec2::new(px, py) - at) / radius).length_squared();
                    let score = (distance, z, index);
                    if distance <= 1. && best.is_none_or(|b| score < b) {
                        best = Some(score);
                    }
                }
            }
        }
        best.map(|(_, _, i)| i)
    }
}
