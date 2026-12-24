//! What surfaces do with light: Adobe's OpenPBR code.
//!
//! `engine/openpbr/make.py` writes all other files of this folder.

use wgpu::util::DeviceExt;

use crate::gpu::Gpu;

/// `openpbr_prepare`, `openpbr_eval`, `openpbr_sample` and `openpbr_pdf`, which look things
/// up in [`Tables`].
pub(crate) const SHADER: &str = include_str!("openpbr.wgsl");

/// Turns the settings of a material into what these functions want.
pub(crate) const INPUTS_SHADER: &str = include_str!("../shaders/inputs.wgsl");

/// Flat tables lie on top of each other, deep ones are textures of their own.
const FLAT: u32 = 8;
/// Every table is as wide, as high and as deep.
const SIDE: u32 = 32;

/// Light that is reflected more than once between the bumps of a rough surface, and what
/// fuzz does with it.
#[derive(Debug, Clone)]
pub(crate) struct Tables {
    flat: wgpu::TextureView,
    ideal: wgpu::TextureView,
    opaque: wgpu::TextureView,
    between: wgpu::Sampler,
}

/// The shader expects four things in bind group 1, from here on.
const FIRST_BINDING: u32 = 10;

impl Tables {
    pub fn new(gpu: &Gpu) -> Self {
        // Half floats, with four numbers in each place of a flat table and one in a deep one.
        let bytes = include_bytes!("tables.bin");
        let (flat, deep) = bytes.split_at((FLAT * SIDE * SIDE * 4 * 2) as usize);
        let (ideal, opaque) = deep.split_at((SIDE * SIDE * SIDE * 2) as usize);
        let texture = |label, depth, dimension, format, content| {
            let descriptor = wgpu::TextureDescriptor {
                label: Some(label),
                size: wgpu::Extent3d {
                    width: SIDE,
                    height: SIDE,
                    depth_or_array_layers: depth,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension,
                format,
                usage: wgpu::TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
                texture_binding_view_dimension: None,
            };
            gpu.device
                .create_texture_with_data(&gpu.queue, &descriptor, Default::default(), content)
                .create_view(&Default::default())
        };
        let (d2, d3) = (wgpu::TextureDimension::D2, wgpu::TextureDimension::D3);
        let (four, one) = (
            wgpu::TextureFormat::Rgba16Float,
            wgpu::TextureFormat::R16Float,
        );
        Self {
            flat: texture("flat tables of OpenPBR", FLAT, d2, four, flat),
            ideal: texture("ideal table of OpenPBR", SIDE, d3, one, ideal),
            opaque: texture("opaque table of OpenPBR", SIDE, d3, one, opaque),
            between: gpu.device.create_sampler(&wgpu::SamplerDescriptor {
                label: Some("tables of OpenPBR"),
                mag_filter: wgpu::FilterMode::Linear,
                min_filter: wgpu::FilterMode::Linear,
                ..Default::default()
            }),
        }
    }

    pub fn layout_entries() -> [wgpu::BindGroupLayoutEntry; 4] {
        let table = |view_dimension| wgpu::BindingType::Texture {
            sample_type: wgpu::TextureSampleType::Float { filterable: true },
            view_dimension,
            multisampled: false,
        };
        let mut binding = FIRST_BINDING;
        [
            table(wgpu::TextureViewDimension::D2Array),
            table(wgpu::TextureViewDimension::D3),
            table(wgpu::TextureViewDimension::D3),
            wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
        ]
        .map(|ty| {
            binding += 1;
            wgpu::BindGroupLayoutEntry {
                binding: binding - 1,
                visibility: wgpu::ShaderStages::COMPUTE,
                ty,
                count: None,
            }
        })
    }

    pub fn entries(&self) -> [wgpu::BindGroupEntry<'_>; 4] {
        let mut binding = FIRST_BINDING;
        [
            wgpu::BindingResource::TextureView(&self.flat),
            wgpu::BindingResource::TextureView(&self.ideal),
            wgpu::BindingResource::TextureView(&self.opaque),
            wgpu::BindingResource::Sampler(&self.between),
        ]
        .map(|resource| {
            binding += 1;
            wgpu::BindGroupEntry {
                binding: binding - 1,
                resource,
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gpu::testing::{ask, test_gpu};

    /// What kinds of materials the cases are about, in this order.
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

    #[derive(Debug, Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
    #[repr(C)]
    struct Case {
        question: [f32; 65],
        answer: Answer,
    }

    #[derive(Debug, Clone, Copy, PartialEq, bytemuck::Pod, bytemuck::Zeroable)]
    #[repr(C)]
    struct Answer {
        direction: [f32; 3],
        weight: [f32; 3],
        chance: f32,
        elsewhere: [f32; 3],
        chance_elsewhere: f32,
        emission: [f32; 3],
        extinction: [f32; 3],
        albedo: [f32; 3],
        anisotropy: f32,
    }

    impl Answer {
        fn numbers(&self) -> [f32; 21] {
            bytemuck::cast(*self)
        }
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

    /// Adobe's code gives the same answers on the card as in C++ on the processor.
    #[test]
    fn the_card_agrees_with_the_processor() {
        let cases: Vec<Case> = bytemuck::pod_collect_to_vec(include_bytes!("cases.bin"));
        let questions: Vec<_> = cases.iter().map(|case| case.question).collect();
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
        let answers: Vec<Answer> = ask(&gpu, &shader, groups, |_| {}, &questions);
        let each = cases.len() / KINDS.len();
        for (i, (case, answer)) in cases.iter().zip(&answers).enumerate() {
            let (right, ours) = (case.answer.numbers(), answer.numbers());
            for part in [
                0..3,
                3..6,
                6..7,
                7..10,
                10..11,
                11..14,
                14..17,
                17..20,
                20..21,
            ] {
                let size = right[part.clone()]
                    .iter()
                    .fold(1e-3f32, |size, number| size.max(number.abs()));
                assert!(
                    part.clone()
                        .all(|n| (ours[n] - right[n]).abs() < 0.01 * size),
                    "{}, case {i}, numbers {part:?}: {answer:?}, not {:?}",
                    KINDS[i / each],
                    case.answer
                );
            }
        }
    }
}
