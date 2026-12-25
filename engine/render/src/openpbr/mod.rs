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

    use glam::{DVec2, Vec3, dvec2, vec3};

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

    /// Metal has two colors here, straight on and near the edge, and in nature a refractive index
    /// with two parts. For iron, that makes no difference.
    #[test]
    fn films_on_iron_have_the_colors_of_real_ones() {
        let waves = [620.0, 540.0, 450.0];
        let iron = [
            dvec2(2.9114, 3.0893),
            dvec2(2.9497, 2.9318),
            dvec2(2.5845, 2.7670),
        ];
        let near_edge = 1.0 / 7.0;
        let straight = iron.map(|metal| film_on(metal, 1.0, 0.0, 1.0));
        let edge = iron.map(|metal| film_on(metal, 1.0, 0.0, near_edge));
        let usual = straight.map(|share| share + (1.0 - share) * (1.0 - near_edge).powi(5));
        let mut questions = Vec::new();
        let mut right = Vec::new();
        for index in [1.5, 2.0, 2.4] {
            for thickness in [60.0, 150.0, 250.0, 400.0] {
                for cosine in [1.0, 0.7, 0.4f64] {
                    let settings = OpenPbr {
                        base_color: straight.map(|share| share as f32).into(),
                        base_metalness: 1.0,
                        specular_color: from_fn(|c| (edge[c] / usual[c]) as f32).into(),
                        specular_roughness: 0.0,
                        thin_film_weight: 1.0,
                        thin_film_thickness: thickness as f32 / 1000.0,
                        thin_film_ior: index as f32,
                        ..OpenPbr::default()
                    };
                    questions.push(Question {
                        settings: settings.numbers(),
                        view: vec3((1.0 - cosine * cosine).sqrt() as f32, 0.0, cosine as f32),
                        random: Vec3::splat(0.5),
                        elsewhere: Vec3::Z,
                    });
                    let ways = waves.map(|wave| 2.0 * thickness / wave);
                    let share = |c: usize| film_on(iron[c], index, ways[c], cosine) as f32;
                    right.push(Vec3::from_array(from_fn(share)));
                }
            }
        }
        for (i, (answer, right)) in answers(&questions).iter().zip(right).enumerate() {
            let off = (answer.weight - right).abs().max_element();
            assert!(off < 0.02, "case {i}: {}, not {right}", answer.weight);
        }
    }

    /// The share of light that metal with this refractive index reflects through a film, after
    /// Airy. `way` is there and back through the film, counted in waves in the air.
    fn film_on(metal: DVec2, index: f64, way: f64, cosine: f64) -> f64 {
        let times = |a: DVec2, b: DVec2| dvec2(a.x * b.x - a.y * b.y, a.x * b.y + a.y * b.x);
        let over = |a: DVec2, b: DVec2| times(a, dvec2(b.x, -b.y)) / b.length_squared();
        let root = |a: DVec2| {
            let size = a.length();
            dvec2(((size + a.x) / 2.0).sqrt(), ((size - a.x) / 2.0).sqrt())
        };
        let [air, film] = [1.0, index].map(|index| dvec2(index, 0.0));
        let [in_air, in_film, in_metal] = [air, film, metal].map(|to| {
            let sine = over(dvec2((1.0 - cosine * cosine).sqrt(), 0.0), to);
            root(DVec2::X - times(sine, sine))
        });
        let back = |a: DVec2, b: DVec2| over(a - b, a + b);
        let turn = std::f64::consts::TAU * index * way * in_film.x;
        let turned = dvec2(turn.cos(), turn.sin());
        // Light that swings across the plane of its way, and light that swings in it.
        let across = [
            back(times(air, in_air), times(film, in_film)),
            back(times(film, in_film), times(metal, in_metal)),
        ];
        let within = [
            back(times(film, in_air), times(air, in_film)),
            back(times(metal, in_film), times(film, in_metal)),
        ];
        let share = |[first, second]: [DVec2; 2]| {
            let second = times(second, turned);
            over(first + second, DVec2::X + times(first, second)).length_squared()
        };
        (share(across) + share(within)) / 2.0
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
