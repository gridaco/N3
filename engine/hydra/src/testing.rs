//! What several tests need.

use glam::Vec3;

use crate::stage::{Error, Stage};

/// Opens a scene that is written down in a test. Every scene has its own name.
pub fn try_to_open_text(name: &str, text: &str) -> Result<Stage, Error> {
    let path = std::env::temp_dir().join(format!("n3-hydra-{}-{name}.usda", std::process::id()));
    std::fs::write(&path, format!("#usda 1.0\n{text}")).unwrap();
    let stage = Stage::open(&path);
    std::fs::remove_file(&path).unwrap();
    stage
}

pub fn open_text(name: &str, text: &str) -> Stage {
    try_to_open_text(name, text).unwrap()
}

/// How far a point is from a triangle.
pub fn distance(point: Vec3, [a, b, c]: [Vec3; 3]) -> f32 {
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
