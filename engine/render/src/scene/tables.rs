//! The scene as `shaders/scene.wgsl` sees it.

use std::ops::Range;

use glam::{DVec3, Vec3};

use super::chances::SkyTables;
use super::light::cone_size;
use super::material::Kind;
use super::{Key, Light, LightForm, OpenPbr};

#[derive(Debug, Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
#[repr(C)]
pub(super) struct ShapeRow {
    pub first_point: u32,
    pub first_triangle: u32,
    /// Where the normals start in the pool, and how they are spread. Zero: there are none.
    pub first_normal: u32,
    pub normals_spread: u32,
    pub first_named: u32,
    pub named_count: u32,
    /// The tree of lights over its triangles: the first node, and the one after the last.
    pub light_nodes: [u32; 2],
    pub point_count: u32,
    pub padding: u32,
}

/// Values that materials ask for by name.
#[derive(Debug, Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
#[repr(C)]
pub(super) struct NamedRow {
    pub name: u32,
    pub first_word: u32,
    /// The spread in the lowest eight bits, and above it how many numbers make one value.
    pub spread_and_width: u32,
}

#[derive(Debug, Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
#[repr(C)]
pub(super) struct ObjectRow {
    pub to_world: [f32; 12],
    pub shape: u32,
    pub material: u32,
    /// Together with the row's index, the object's name.
    pub serial: u32,
    /// See [`Role::word_with`](super::Role::word_with). The number is that in the tree of all
    /// lights, counted from 1. Zero: it is not in there.
    pub role_and_glow: u32,
}

#[derive(Debug, Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
#[repr(C)]
pub(super) struct MaterialRow {
    settings: [f32; 56],
    first_step: u32,
    step_count: u32,
    kind: u32,
    hole_step_count: u32,
}

impl MaterialRow {
    /// The last `hole_steps` of `steps` are for the opacity.
    pub fn new(settings: &OpenPbr, steps: &Range<usize>, hole_steps: usize, kind: Kind) -> Self {
        Self {
            settings: settings.numbers(),
            first_step: steps.start as u32,
            step_count: (steps.len() - hole_steps) as u32,
            kind: kind as u32,
            hole_step_count: hole_steps as u32,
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
    picture: u32,
    chances: u32,
    facings: u32,
    leaf: u32,
}

impl LightRow {
    /// `tables` are those of a dome.
    pub fn new(name: Key, light: &Light, tables: Option<SkyTables<Key>>, origin: DVec3) -> Self {
        let mut row = Self {
            // The numbers that `lights.wgsl` has for the forms.
            form: match light.form {
                LightForm::Rectangle { .. } => 0,
                LightForm::Disk { .. } => 1,
                LightForm::Ball { .. } => 2,
                LightForm::Tube { .. } => 3,
                LightForm::Sun { .. } => 4,
                LightForm::Dome { .. } => 5,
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
            LightForm::Dome { picture, to_world } => {
                row.right = to_world.x_axis.normalize().into();
                row.up = to_world.y_axis.normalize().into();
                row.center = to_world.z_axis.normalize().into();
                row.picture = picture.0.index;
                if let Some(SkyTables { chances, facings }) = tables {
                    (row.chances, row.facings) = (chances.index, facings.index);
                }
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

    /// `leaf` is its node in the tree of all lights.
    pub fn with_leaf(self, leaf: u32) -> Self {
        Self { leaf, ..self }
    }
}

#[derive(Debug, Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
#[repr(C)]
pub(super) struct SurroundingsRow {
    pub sky: [f32; 3],
    pub kind_of_nothing: u32,
    pub backdrop: [f32; 3],
    /// The tree of all lights: its first node, the one after the last, and the first of what is
    /// infinitely far away.
    pub first_light_node: u32,
    pub zero: [f32; 3],
    pub light_nodes_end: u32,
    pub first_far: u32,
    pub padding: [u32; 3],
}

/// The color of a backdrop that is not there. Matches `scene.wgsl`.
pub(super) const NO_BACKDROP: Vec3 = Vec3::splat(-1e30);

/// In one buffer, the rows of all lights follow after the [`SurroundingsRow`]. This divides both.
pub(super) type Piece = [u32; 4];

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
