//! The scene as `shaders/scene.wgsl` sees it.

use glam::{DVec3, Vec3};

use super::light::cone_size;
use super::shape::Values;
use super::{BaseColor, Key, Light, LightForm, Material};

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
    center: [f32; 3],
    form: u32,
    right: [f32; 3],
    width: f32,
    up: [f32; 3],
    height: f32,
    radiance: [f32; 3],
    radius: f32,
    axis: [f32; 3],
    focus: f32,
    focus_tint: [f32; 3],
    fades_from: f32,
    ends_at: f32,
    seen_by_camera: u32,
    index: u32,
    serial: u32,
}

impl LightRow {
    pub fn new(name: Key, light: &Light, origin: DVec3) -> Self {
        let mut row = Self {
            // The numbers that `lights.wgsl` has for the forms.
            form: match light.form {
                LightForm::Rectangle { .. } => 0,
                LightForm::Disk { .. } => 1,
                LightForm::Ball { .. } => 2,
                LightForm::Tube { .. } => 3,
                LightForm::Sun { .. } => 4,
            },
            radiance: light.radiance.into(),
            seen_by_camera: light.seen_by_camera.into(),
            index: name.index,
            serial: name.serial,
            ..bytemuck::Zeroable::zeroed()
        };
        let place = |center: DVec3| (center - origin).as_vec3().into();
        let side = |side: Vec3| (side.normalize().into(), side.length());
        match light.form {
            LightForm::Rectangle { center, right, up } | LightForm::Disk { center, right, up } => {
                row.center = place(center);
                (row.right, row.width) = side(right);
                (row.up, row.height) = side(up);
            }
            LightForm::Ball { center, radius } => {
                row.center = place(center);
                row.radius = radius;
            }
            LightForm::Tube {
                center,
                along,
                radius,
            } => {
                row.center = place(center);
                (row.right, row.width) = side(along);
                row.radius = radius;
            }
            LightForm::Sun { direction, angle } => {
                row.center = (-direction).normalize().into();
                row.radius = cone_size(angle);
            }
        }
        if let Some(beam) = light.beam {
            row.axis = beam.axis.normalize().into();
            row.focus = beam.focus;
            row.focus_tint = beam.focus_tint.into();
            row.fades_from = beam.cone * (1.0 - beam.softness);
            row.ends_at = beam.cone;
        }
        row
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
