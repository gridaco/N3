//! A matte floor, and how to tell whether it is as bright as it should be.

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
        size: uvec2(48, 32),
    }
}

/// How far a picture is from what is right, as shares.
#[derive(Debug, Clone, Copy)]
pub(super) struct Off {
    /// All pixels together.
    pub total: f32,
    /// At a typical pixel, and at the worst one.
    pub typical: f32,
    pub worst: f32,
}

impl Off {
    pub fn within(&self, limits: &Off) -> bool {
        self.total < limits.total && self.typical < limits.typical && self.worst < limits.worst
    }
}

/// Compares a picture of the floor with how bright its points should be.
pub(super) fn off_on_floor(
    shot: &Shot,
    colors: &[Vec3],
    brightness: impl Fn(DVec3) -> Vec3,
) -> Off {
    let brightness = |place: Vec2| {
        let ahead = shot.ahead(place);
        brightness(shot.eye - shot.eye.y / ahead.y * ahead)
    };
    let (mut ours, mut right) = (Vec3::ZERO, Vec3::ZERO);
    let (mut worst, mut squares, mut count) = (0.0f32, 0.0, 0.0);
    for (i, color) in colors.iter().enumerate() {
        let middle = shot.middle_of(i);
        // Where a light ends on the floor, some places in a pixel are bright and others dark.
        // A few of them cannot stand for all.
        let dark = |x: f32, y: f32| brightness(middle + vec2(x, y)) == Vec3::ZERO;
        let reach = [-1.5, 0.0, 1.5];
        let count_dark = reach
            .iter()
            .flat_map(|&x| reach.map(|y| dark(x, y)))
            .filter(|dark| *dark)
            .count();
        if count_dark % 9 != 0 {
            continue;
        }
        let expected = through_filter(|x, y| brightness(middle + vec2(x, y)));
        ours += color;
        right += expected;
        let off = (color - expected).abs().max_element() / expected.max_element().max(0.01);
        worst = worst.max(off);
        squares += off * off;
        count += 1.0;
    }
    Off {
        total: (ours / right - 1.0).abs().max_element(),
        typical: (squares / count).sqrt(),
        worst,
    }
}

/// What a pixel shows of something that changes smoothly. Samples land around its middle as
/// often as the filter says, and with weights like that five places in a row are enough.
fn through_filter(brightness: impl Fn(f32, f32) -> Vec3) -> Vec3 {
    let places = [-1.0f32, -0.5, 0.0, 0.5, 1.0];
    let weights = places.map(|x| filter::window(x.into()) as f32);
    let all: f32 = weights.iter().sum();
    let mut sum = Vec3::ZERO;
    for (x, across) in places.iter().zip(weights) {
        for (y, down) in places.iter().zip(weights) {
            sum += across * down * brightness(*x, *y);
        }
    }
    sum / (all * all)
}
