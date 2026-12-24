//! What Adobe's code says about single materials. `engine/openpbr/truth.cpp` has asked it on the
//! processor, and here the card can be asked anything else.

use glam::Vec3;

use super::{INPUTS_SHADER, SHADER, Tables};
use crate::OpenPbr;
use crate::gpu::testing::{ask, test_gpu};

/// What the cases are about, in this order, with as many of each.
const KINDS: [&str; 10] = [
    "plastic",
    "metal",
    "coat",
    "fuzz",
    "glass",
    "thin wall",
    "thin film",
    "dispersion",
    "under the skin",
    "everything",
];

/// About a surface that faces +Z and was brushed along +X. Directions point away from it.
#[derive(Debug, Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
#[repr(C)]
pub(crate) struct Question {
    /// Those of [`OpenPbr::numbers`].
    pub settings: [f32; 56],
    pub view: Vec3,
    /// From 0 to 1, for a direction by chance.
    pub random: Vec3,
    /// Another direction, from where light may come.
    pub elsewhere: Vec3,
}

#[derive(Debug, Clone, Copy, PartialEq, bytemuck::Pod, bytemuck::Zeroable)]
#[repr(C)]
pub(crate) struct Answer {
    pub direction: Vec3,
    pub weight: Vec3,
    pub chance: f32,
    /// The share of light from there that goes on to the viewer. The cosine is in it.
    pub elsewhere: Vec3,
    pub chance_elsewhere: f32,
    pub emission: Vec3,
    /// What light meets behind the surface.
    pub extinction: Vec3,
    pub albedo: Vec3,
    pub anisotropy: f32,
}

#[derive(Debug, Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
#[repr(C)]
pub(crate) struct Case {
    pub question: Question,
    pub answer: Answer,
}

impl Question {
    pub fn settings(&self) -> OpenPbr {
        let (rows, single) = self.settings.split_at(36);
        let row = |i: usize| (Vec3::from_slice(&rows[4 * i..]), rows[4 * i + 3]);
        let (base_color, base_weight) = row(0);
        let (specular_color, specular_weight) = row(1);
        let (coat_color, coat_weight) = row(2);
        let (fuzz_color, fuzz_weight) = row(3);
        let (transmission_color, transmission_weight) = row(4);
        let (transmission_scatter, transmission_depth) = row(5);
        let (subsurface_color, subsurface_weight) = row(6);
        let (subsurface_radius_scale, subsurface_radius) = row(7);
        let (emission_color, emission_luminance) = row(8);
        let settings = OpenPbr {
            base_weight,
            base_color,
            base_diffuse_roughness: single[0],
            base_metalness: single[1],
            specular_weight,
            specular_color,
            specular_roughness: single[2],
            specular_roughness_anisotropy: single[3],
            specular_ior: single[4],
            transmission_weight,
            transmission_color,
            transmission_depth,
            transmission_scatter,
            transmission_scatter_anisotropy: single[11],
            transmission_dispersion_scale: single[12],
            transmission_dispersion_abbe_number: single[13],
            subsurface_weight,
            subsurface_color,
            subsurface_radius,
            subsurface_radius_scale,
            subsurface_scatter_anisotropy: single[10],
            fuzz_weight,
            fuzz_color,
            fuzz_roughness: single[9],
            coat_weight,
            coat_color,
            coat_roughness: single[5],
            coat_roughness_anisotropy: single[6],
            coat_ior: single[7],
            coat_darkening: single[8],
            thin_film_weight: single[14],
            thin_film_thickness: single[15],
            thin_film_ior: single[16],
            emission_luminance,
            emission_color,
            geometry_opacity: single[17],
            geometry_thin_walled: single[18] == 1.0,
        };
        assert_eq!(settings.numbers(), self.settings);
        settings
    }
}

/// Materials of all kinds, by the name of their kind.
pub(crate) fn cases() -> impl Iterator<Item = (&'static str, Case)> {
    let cases: Vec<Case> = bytemuck::pod_collect_to_vec(include_bytes!("cases.bin"));
    let each = cases.len() / KINDS.len();
    let kinds = KINDS
        .iter()
        .flat_map(move |kind| std::iter::repeat_n(*kind, each));
    kinds.zip(cases)
}

/// Asks the card, with every part of the code switched on.
pub(crate) fn answers(questions: &[Question]) -> Vec<Answer> {
    let gpu = test_gpu();
    let tables = Tables::new(&gpu);
    let layout = gpu
        .device
        .create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: None,
            entries: &Tables::layout_entries(),
        });
    let bound = gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: None,
        layout: &layout,
        entries: &tables.entries(),
    });
    let material = include_str!("../shaders/material.wgsl");
    let shader = [SHADER, material, INPUTS_SHADER, QUESTION];
    let groups = [None, Some((&layout, &bound)), None];
    ask(&gpu, &shader, groups, |_| {}, questions)
}

const QUESTION: &str = "
struct Question {
    // A material, the direction of view, three random numbers and another direction.
    numbers: array<f32, 65>,
}
struct Answer { numbers: array<f32, 21> }

fn answer(question: Question) -> Answer {
    var q = question.numbers;
    var rows: array<vec4f, 14>;
    for (var i = 0u; i < 56u; i++) {
        rows[i / 4u][i % 4u] = q[i];
    }
    let settings = OpenPbr(
        rows[0].xyz, rows[0].w, rows[1].xyz, rows[1].w, rows[2].xyz, rows[2].w,
        rows[3].xyz, rows[3].w, rows[4].xyz, rows[4].w, rows[5].xyz, rows[5].w,
        rows[6].xyz, rows[6].w, rows[7].xyz, rows[7].w, rows[8].xyz, rows[8].w,
        rows[9].x, rows[9].y, rows[9].z, rows[9].w, rows[10].x, rows[10].y, rows[10].z, rows[10].w,
        rows[11].x, rows[11].y, rows[11].z, rows[11].w, rows[12].x, rows[12].y, rows[12].z, rows[12].w,
        rows[13].x, rows[13].y, rows[13].z, rows[13].w,
    );
    let axes = OpenPBR_Basis(vec3f(1.0, 0.0, 0.0), vec3f(0.0, 1.0, 0.0), vec3f(0.0, 0.0, 1.0));
    let view = vec3f(q[56], q[57], q[58]);
    let random = vec3f(q[59], q[60], q[61]);
    let elsewhere = vec3f(q[62], q[63], q[64]);

    let inputs = openpbr_inputs(settings, axes, axes);
    let prepared = openpbr_prepare(inputs, vec3f(1.0), OpenPBR_BaseRgbWavelengths_nm, OpenPBR_VacuumIor, view);
    var direction: vec3f;
    var weight: OpenPBR_DiffuseSpecular;
    var chance: f32;
    var kind: u32;
    openpbr_sample(prepared, random, &direction, &weight, &chance, &kind);
    var w = weight.diffuse + weight.specular;
    if chance == 0.0 {
        direction = vec3f(0.0);
        w = vec3f(0.0);
    }
    let there = openpbr_eval(prepared, elsewhere);
    let e = there.diffuse + there.specular;
    let inside = prepared.volume;
    return Answer(array(
        direction.x, direction.y, direction.z, w.x, w.y, w.z, chance,
        e.x, e.y, e.z, openpbr_pdf(prepared, elsewhere),
        prepared.emission.x, prepared.emission.y, prepared.emission.z,
        inside.extinction_coefficient.x, inside.extinction_coefficient.y, inside.extinction_coefficient.z,
        inside.albedo.x, inside.albedo.y, inside.albedo.z, inside.anisotropy,
    ));
}
";
