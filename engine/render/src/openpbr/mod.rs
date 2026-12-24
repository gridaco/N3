//! What surfaces do with light: Adobe's OpenPBR code.
//!
//! `engine/openpbr/make.py` writes all other files of this folder.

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
            let texture = gpu.device.create_texture(&wgpu::TextureDescriptor {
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
                usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
                view_formats: &[],
                texture_binding_view_dimension: None,
            });
            gpu.write_texture(&texture, content);
            texture.create_view(&Default::default())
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
pub(crate) mod known;

#[cfg(test)]
mod tests {
    use std::array::from_fn;

    use glam::{Vec3, vec3};

    use super::known::{Case, Question, answers, cases};
    use crate::OpenPbr;

    /// Adobe's code gives the same answers on the card as in C++ on the processor.
    #[test]
    fn the_card_agrees_with_the_processor() {
        let (kinds, cases): (Vec<_>, Vec<Case>) = cases().unzip();
        let questions: Vec<Question> = cases.iter().map(|case| case.question).collect();
        for (i, (case, answer)) in cases.iter().zip(answers(&questions)).enumerate() {
            let [right, ours]: [[f32; 21]; 2] = [case.answer, answer].map(bytemuck::cast);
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
                    kinds[i],
                    case.answer
                );
            }
        }
    }

    /// Networks can come up with anything. What is beyond the smallest or the largest number that
    /// a setting can have counts as that number.
    #[test]
    fn settings_stay_where_they_mean_something() {
        const NO_END: f32 = f32::INFINITY;
        let (share, any, ior) = ((0.0, 1.0), (0.0, NO_END), (1e-3, NO_END));
        // In the order of `OpenPbr::numbers`: nine colors with the number behind them, and then
        // single ones. The opacity and all behind it are not for this code.
        let colors = [
            [share, share],
            [share, any],
            [share, share],
            [share, share],
            [share, share],
            [share, any],
            [share, share],
            [share, any],
            [any, any],
        ];
        let single = [
            share,
            share,
            share,
            share,
            ior,
            share,
            share,
            ior,
            share,
            share,
            (-1.0, 1.0),
            (-1.0, 1.0),
            share,
            (1.0, NO_END),
            share,
            any,
            ior,
        ];
        let each = |[color, number]: [(f32, f32); 2]| [color, color, color, number];
        let ranges = colors.into_iter().flat_map(each).chain(single);

        // A material that has some of everything, seen from both sides.
        let rich = OpenPbr {
            base_weight: 0.7,
            base_color: vec3(0.8, 0.5, 0.3),
            base_diffuse_roughness: 0.4,
            base_metalness: 0.3,
            specular_weight: 0.6,
            specular_color: vec3(0.9, 0.7, 0.4),
            specular_roughness: 0.5,
            specular_roughness_anisotropy: 0.4,
            transmission_weight: 0.4,
            transmission_color: vec3(0.6, 0.7, 0.8),
            transmission_depth: 0.7,
            transmission_scatter: vec3(0.2, 0.1, 0.3),
            transmission_scatter_anisotropy: 0.3,
            transmission_dispersion_scale: 0.5,
            subsurface_weight: 0.5,
            subsurface_scatter_anisotropy: 0.2,
            fuzz_weight: 0.3,
            fuzz_color: vec3(0.5, 0.6, 0.7),
            coat_weight: 0.6,
            coat_color: vec3(0.7, 0.8, 0.6),
            coat_roughness: 0.3,
            coat_roughness_anisotropy: 0.5,
            coat_darkening: 0.5,
            thin_film_weight: 0.5,
            emission_luminance: 2.0,
            emission_color: vec3(0.5, 0.25, 0.75),
            ..Default::default()
        };
        let view = vec3(0.4, 0.3, 0.8);
        let seen = [view, -view].map(|view| Question {
            settings: rich.numbers(),
            view: view.normalize(),
            random: Vec3::splat(0.5),
            elsewhere: vec3(-0.5, 0.2, 0.7).normalize(),
        });
        let ranges: Vec<(f32, f32)> = ranges.collect();
        // At its smallest and below, and at its largest and beyond, or twice somewhere far up.
        let values = |(low, high): (f32, f32)| {
            let [highest, beyond] = if high == NO_END {
                [5.0, 9.0]
            } else {
                [high, high + 3.0]
            };
            [low, low - 3.0, highest, beyond]
        };
        let questions: Vec<Question> = (0..)
            .zip(&ranges)
            .flat_map(|(i, range)| values(*range).map(|value| (i, value)))
            .flat_map(|(i, value): (usize, f32)| {
                seen.map(|mut question| {
                    question.settings[i] = value;
                    question
                })
            })
            .collect();
        let answers = answers(&questions);
        let (settings, _) = answers.as_chunks::<8>();
        for (i, (settings, (low, high))) in settings.iter().zip(&ranges).enumerate() {
            // Some of them are no numbers, and are not equal to themselves.
            let [lowest, below, highest, beyond] =
                from_fn(|at| [settings[2 * at], settings[2 * at + 1]].map(|a| format!("{a:?}")));
            assert!(lowest != highest, "number {i} makes no difference");
            assert_eq!(lowest, below, "number {i} is less than {low}");
            assert_eq!(
                highest == beyond,
                *high != NO_END,
                "number {i} ends at {high}"
            );
        }
    }
}
