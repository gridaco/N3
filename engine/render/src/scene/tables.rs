//! The scene as `shaders/scene.wgsl` sees it.

use glam::{DVec3, Vec3};

use super::shape::Values;
use super::{BaseColor, Key, Material, RectangleLight};

#[derive(Debug, Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
#[repr(C)]
pub(super) struct ShapeRow {
    pub first_point: u32,
    pub first_triangle: u32,
    pub normals: AttributeRow,
    pub colors: AttributeRow,
    padding: [u32; 2],
}

impl ShapeRow {
    pub const EMPTY: Self = Self {
        first_point: 0,
        first_triangle: 0,
        normals: AttributeRow::NONE,
        colors: AttributeRow::NONE,
        padding: [0; 2],
    };
}

/// Where values start in the pool, and how they are spread.
#[derive(Debug, Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
#[repr(C)]
pub(super) struct AttributeRow {
    pub first_word: u32,
    pub spread: u32,
}

impl AttributeRow {
    const NONE: Self = Self {
        first_word: 0,
        spread: 0,
    };

    pub fn new(first_word: usize, values: &Values) -> Self {
        Self {
            first_word: first_word as u32,
            spread: match values {
                Values::Everywhere(_) => 1,
                Values::Triangles(_) => 2,
                Values::Points(_) => 3,
                Values::Corners(_) => 4,
            },
        }
    }
}

#[derive(Debug, Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
#[repr(C)]
pub(super) struct ObjectRow {
    pub to_world: [f32; 12],
    pub shape: u32,
    pub material: u32,
    pub handedness: f32,
    /// Together with the row's index, the object's name.
    pub serial: u32,
}

#[derive(Debug, Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
#[repr(C)]
pub(super) struct MaterialRow {
    base_color: [f32; 3],
    uses_shape_color: u32,
}

impl MaterialRow {
    pub fn new(material: &Material) -> Self {
        let (color, uses_shape_color) = match material.base_color {
            BaseColor::Value(color) => (color, 0),
            BaseColor::Shape => (Vec3::ONE, 1),
        };
        Self {
            base_color: color.into(),
            uses_shape_color,
        }
    }
}

#[derive(Debug, Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
#[repr(C)]
pub(super) struct LightRow {
    corner: [f32; 3],
    width: f32,
    right: [f32; 3],
    height: f32,
    up: [f32; 3],
    seen_by_camera: u32,
    radiance: [f32; 3],
    index: u32,
    serial: u32,
    padding: [u32; 3],
}

impl LightRow {
    pub fn new(name: Key, light: &RectangleLight, origin: DVec3) -> Self {
        let center = (light.center - origin).as_vec3();
        Self {
            corner: (center - 0.5 * (light.right + light.up)).into(),
            width: light.right.length(),
            right: light.right.normalize().into(),
            height: light.up.length(),
            up: light.up.normalize().into(),
            seen_by_camera: light.seen_by_camera.into(),
            radiance: light.radiance.into(),
            index: name.index,
            serial: name.serial,
            padding: [0; 3],
        }
    }
}

#[derive(Debug, Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
#[repr(C)]
pub(super) struct SurroundingsRow {
    pub sky: [f32; 3],
    pub light_count: u32,
    pub backdrop: [f32; 3],
    pub padding: u32,
}

/// A direction in one word: a point on an octahedron unfolded into a square, 16 bits a
/// side. Off by less than a hundredth of a degree. After Cigolle and others, "A Survey
/// of Efficient Representations for Independent Unit Vectors" (2014).
pub(super) fn pack_direction(direction: Vec3) -> u32 {
    let sum = direction.abs().element_sum();
    if sum == 0.0 {
        // No direction at all. The shader takes this word as "use the flat normal".
        return NO_DIRECTION;
    }
    let mut p = direction.truncate() / sum;
    if direction.z < 0.0 {
        let side = |v: f32| if v < 0.0 { -1.0 } else { 1.0 };
        p = glam::Vec2::new((1.0 - p.y.abs()) * side(p.x), (1.0 - p.x.abs()) * side(p.y));
    }
    let to_16_bits = |v: f32| (v.clamp(-1.0, 1.0) * 32767.0).round() as i16 as u16 as u32;
    to_16_bits(p.x) | to_16_bits(p.y) << 16
}

/// The one word no direction packs to, because both halves are out of range.
const NO_DIRECTION: u32 = 0x8000_8000;
