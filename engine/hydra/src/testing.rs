//! What several tests need.

use std::sync::atomic::{AtomicU32, Ordering};

use glam::Vec3;
use n3_render::{Error as DrawError, Needs, RaySearch, Renderer, wgpu};

use crate::stage::{Error, Stage};

/// Figures that bones move.
pub const SKELETONS: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/src/follow/tests/skeletons.usda"
);

/// The real renderer, on the graphics card.
pub fn renderer() -> Renderer {
    let search = RaySearch::Software;
    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
    let adapter = pollster::block_on(instance.request_adapter(&Default::default())).unwrap();
    let needs = Needs::of(&adapter, search);
    let device = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
        label: Some("n3-hydra tests"),
        required_features: needs.features,
        required_limits: needs.limits,
        ..Default::default()
    }));
    let (device, queue) = device.unwrap();
    Renderer::new(&device, &queue, search).unwrap()
}

/// Asks again when the card was restarted, which any program on the computer can cause.
pub fn patiently<T>(mut ask: impl FnMut() -> Result<T, DrawError>) -> T {
    for _ in 0..3 {
        match ask() {
            Err(DrawError::LostWork) => {}
            answer => return answer.unwrap(),
        }
    }
    ask().unwrap()
}

/// Numbers that look random, but are the same every time.
pub struct Random(pub u64);

impl Random {
    /// SplitMix64, which is in the public domain.
    pub fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mixed = (self.0 ^ (self.0 >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        let mixed = (mixed ^ (mixed >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        mixed ^ (mixed >> 31)
    }

    pub fn below(&mut self, count: usize) -> usize {
        (self.next() % count as u64) as usize
    }

    pub fn one_of<'a, T>(&mut self, list: &'a [T]) -> &'a T {
        &list[self.below(list.len())]
    }
}

/// Opens a scene that is written down in a test. Each one is a file of its own, because tests run at
/// the same time.
pub fn try_to_open_text(name: &str, text: &str) -> Result<Stage, Error> {
    static COUNT: AtomicU32 = AtomicU32::new(0);
    let (program, number) = (std::process::id(), COUNT.fetch_add(1, Ordering::Relaxed));
    let path = std::env::temp_dir().join(format!("n3-hydra-{program}-{number}-{name}.usda"));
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
