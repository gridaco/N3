//! Asks the card how materials look at single places.

use glam::Vec4;

use super::*;
use crate::gpu::testing::{LONELY_WORK_SHADER, ask};
use crate::scene::{self, Demands, Kind};
use crate::trace::RAY_SHADER;
use crate::{Network, ObjectId, Setting, Step, Wire};

/// A place on an object, and the ray that met it.
#[derive(Debug, Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
#[repr(C)]
pub struct Place {
    pub origin: Vec3,
    pub distance: f32,
    pub direction: Vec3,
    pub object: u32,
    /// Of the second and the third corner.
    pub weights: Vec2,
    pub triangle: u32,
    pub padding: u32,
}

impl Place {
    /// On a triangle, seen from far above.
    pub fn new(object: ObjectId, triangle: usize, weights: Vec2) -> Self {
        Self {
            origin: 1e3 * Vec3::Y,
            distance: 1e3,
            direction: Vec3::NEG_Y,
            object: object.0.index,
            weights,
            triangle: triangle as u32,
            padding: 0,
        }
    }
}

/// `Look` in `look.wgsl`.
#[derive(Debug, Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
#[repr(C)]
pub struct Look {
    pub settings: [f32; 56],
    pub normal: Vec4,
    pub coat_normal: Vec4,
    pub tangent: Vec4,
    pub absorption: Vec4,
    pub tints: [Vec4; 3],
    pub roughness: [Vec2; 3],
    pub ior: f32,
    pub cuticle: f32,
    pub weight: Vec4,
    pub reflection: Vec4,
    pub transmission: Vec4,
}

impl Look {
    /// What [`Setting::BaseColor`] and [`Setting::BaseWeight`] are, which are next to each
    /// other.
    pub fn base(&self) -> Vec4 {
        Vec4::from_slice(&self.settings[..4])
    }
}

const QUESTION: &str = "
struct Question {
    origin: vec3f,
    distance: f32,
    direction: vec3f,
    object: u32,
    weights: vec2f,
    triangle: u32,
    padding: u32,
}
alias Answer = Look;

fn answer(q: Question) -> Answer {
    let ray = Ray(q.origin, 0.0, q.direction, FARTHEST);
    return look_at(surface_at(ray, Hit(q.distance, q.object, q.triangle, 0u, q.weights)));
}
";

/// How the scene looks there, for a camera at `eye`.
pub fn looks(renderer: &Renderer, scene: &mut Scene, eye: DVec3, places: &[Place]) -> Vec<Look> {
    let ready = Demands {
        kinds: Kind::ALL.into_iter().collect(),
        ..Default::default()
    };
    let bound = scene.bind(eye, ready).unwrap();
    let shader = [
        scene::ENABLE_TEXTURES,
        RAY_SHADER,
        LONELY_WORK_SHADER,
        sampling::SHADER,
        scene::TABLES_SHADER,
        scene::SURFACE_SHADER,
        scene::LOOK_SHADER,
        QUESTION,
    ];
    let groups = [None, Some((&renderer.scenes.layout, &bound.tables)), None];
    ask(&renderer.gpu, &shader, groups, |_| {}, places)
}

/// A material that shows all four numbers of a wire in [`Look::base`].
pub fn showing(make: impl FnOnce(&mut Network) -> Wire) -> Material {
    let mut material = Material::default();
    let network = &mut material.network;
    let wire = make(network);
    let fourth = network.add(Step::Pick(wire, [3; 4]));
    network.set(Setting::BaseColor, wire);
    network.set(Setting::BaseWeight, fourth);
    material
}

/// Triangles that lie flat side by side, each with its own three points.
pub fn tiles(count: usize) -> Mesh {
    let corners = [
        vec3(0.0, 0.0, 0.0),
        vec3(0.0, 0.0, 1.0),
        vec3(1.0, 0.0, 0.0),
    ];
    let points = (0..count).flat_map(|i| corners.map(|corner| corner + i as f32 * Vec3::X));
    let triangles = (0..count as u32).map(|i| [3 * i, 3 * i + 1, 3 * i + 2]);
    (points.collect(), triangles.collect())
}
