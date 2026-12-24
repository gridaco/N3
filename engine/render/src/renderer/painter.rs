use std::collections::HashMap;

use crate::Picture;
use crate::gpu::{Gpu, shader_module, storage_entries, uniform_entry};

/// Paints pictures over textures of the caller.
#[derive(Debug)]
pub(super) struct Painter {
    shader: wgpu::ShaderModule,
    layout: wgpu::BindGroupLayout,
    /// One for each format that was asked for so far.
    pipelines: HashMap<wgpu::TextureFormat, wgpu::RenderPipeline>,
}

impl Painter {
    pub fn new(gpu: &Gpu) -> Self {
        let mut entries = storage_entries(0..1, true);
        entries.push(uniform_entry(1));
        for entry in &mut entries {
            entry.visibility = wgpu::ShaderStages::VERTEX_FRAGMENT;
        }
        Self {
            shader: shader_module(
                &gpu.device,
                "paint",
                &[include_str!("../shaders/paint.wgsl")],
            ),
            layout: gpu
                .device
                .create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                    label: Some("paint"),
                    entries: &entries,
                }),
            pipelines: HashMap::new(),
        }
    }

    pub fn paint(
        &mut self,
        gpu: &Gpu,
        picture: &Picture,
        encoder: &mut wgpu::CommandEncoder,
        target: &wgpu::TextureView,
        format: wgpu::TextureFormat,
    ) {
        let Self {
            shader,
            layout,
            pipelines,
        } = self;
        let pipeline = pipelines
            .entry(format)
            .or_insert_with(|| pipeline(gpu, shader, layout, format));
        let group = gpu.bind_group("paint", layout, &[picture.film(), picture.size_on_card()]);
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("paint"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: target,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                    store: wgpu::StoreOp::Store,
                },
            })],
            ..Default::default()
        });
        pass.set_pipeline(pipeline);
        pass.set_bind_group(0, &group, &[]);
        pass.draw(0..3, 0..1);
    }
}

fn pipeline(
    gpu: &Gpu,
    shader: &wgpu::ShaderModule,
    layout: &wgpu::BindGroupLayout,
    format: wgpu::TextureFormat,
) -> wgpu::RenderPipeline {
    let layout = gpu
        .device
        .create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("paint"),
            bind_group_layouts: &[Some(layout)],
            immediate_size: 0,
        });
    gpu.device
        .create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("paint"),
            layout: Some(&layout),
            vertex: wgpu::VertexState {
                module: shader,
                entry_point: Some("cover"),
                compilation_options: Default::default(),
                buffers: &[],
            },
            fragment: Some(wgpu::FragmentState {
                module: shader,
                entry_point: Some("paint"),
                compilation_options: Default::default(),
                targets: &[Some(format.into())],
            }),
            primitive: Default::default(),
            depth_stencil: None,
            multisample: Default::default(),
            multiview_mask: None,
            cache: None,
        })
}

#[cfg(test)]
mod tests {
    use glam::{DAffine3, Vec3, uvec2, vec3};

    use super::super::{Camera, Renderer};
    use crate::gpu::testing::test_gpu;
    use crate::{Projection, RaySearch, Sky};

    const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba32Float;

    /// What a texture of this size holds after a picture of 8 by 4 pixels was painted
    /// over it.
    fn painted(width: u32, height: u32, samples: u32) -> Vec<[f32; 4]> {
        let gpu = test_gpu();
        let mut renderer = Renderer::new(&gpu.device, &gpu.queue, RaySearch::Software).unwrap();
        let mut scene = renderer.new_scene();
        scene.set_sky(Sky::even(vec3(0.25, 0.5, 100.0)));
        let camera = Camera::centered(DAffine3::IDENTITY, Projection::Perspective, 1.0, 2.0);
        let mut picture = renderer.new_picture(uvec2(8, 4), camera).unwrap();
        renderer.finish(&mut scene, &mut picture, samples).unwrap();

        let size = wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        };
        let texture = gpu.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("target"),
            size,
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: FORMAT,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
            texture_binding_view_dimension: None,
        });
        let row = (16 * width).next_multiple_of(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT);
        let copy = gpu.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("copy"),
            size: u64::from(row * height),
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::COPY_SRC,
            mapped_at_creation: false,
        });
        let mut encoder = gpu.device.create_command_encoder(&Default::default());
        let view = texture.create_view(&Default::default());
        renderer.paint(&picture, &mut encoder, &view, FORMAT);
        encoder.copy_texture_to_buffer(
            texture.as_image_copy(),
            wgpu::TexelCopyBufferInfo {
                buffer: &copy,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(row),
                    rows_per_image: None,
                },
            },
            size,
        );
        gpu.queue.submit([encoder.finish()]);
        let content: Vec<[f32; 4]> = gpu.read(&copy).unwrap();
        let rows = content.chunks_exact(row as usize / 16);
        rows.flat_map(|row| &row[..width as usize])
            .copied()
            .collect()
    }

    #[test]
    fn paint_covers_targets_of_every_size() {
        for (width, height) in [(8, 4), (16, 8), (37, 5), (1, 1)] {
            let pixels = painted(width, height, 3);
            assert_eq!(pixels.len(), (width * height) as usize);
            for pixel in pixels {
                let off = Vec3::from_slice(&pixel) - vec3(0.25, 0.5, 100.0);
                assert!(
                    off.abs().max_element() < 1e-4 && pixel[3] == 1.0,
                    "{pixel:?}"
                );
            }
        }
    }

    #[test]
    fn nothing_drawn_is_see_through() {
        assert!(painted(16, 8, 0).iter().all(|&pixel| pixel == [0.0; 4]));
    }
}
