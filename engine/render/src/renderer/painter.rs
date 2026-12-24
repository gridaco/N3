use std::collections::HashMap;

use wgpu::util::DeviceExt;

use crate::gpu::{Gpu, shader_module, storage_entries, uniform_entry};
use crate::picture::FIRST_HIT_SHADER;
use crate::{ObjectId, Picture};

/// Paints what a picture shows over textures of the caller.
#[derive(Debug)]
pub(super) struct Painter {
    paint: Brush,
    mask: Brush,
}

impl Painter {
    pub fn new(gpu: &Gpu) -> Self {
        let cover = include_str!("../shaders/cover.wgsl");
        // Size, content and the wanted objects.
        let mut entries = vec![uniform_entry(0)];
        entries.extend(storage_entries(1..3, true));
        let paint = &[cover, include_str!("../shaders/paint.wgsl")];
        let mask = &[
            cover,
            FIRST_HIT_SHADER,
            include_str!("../shaders/mask.wgsl"),
        ];
        Self {
            paint: Brush::new(gpu, "paint", paint, &mut entries[..2]),
            mask: Brush::new(gpu, "mask", mask, &mut entries),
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
        let content = [picture.size_on_card(), picture.film()];
        self.paint.cover(gpu, &content, encoder, target, format);
    }

    pub fn mask(
        &mut self,
        gpu: &Gpu,
        picture: &Picture,
        objects: &[ObjectId],
        encoder: &mut wgpu::CommandEncoder,
        target: &wgpu::TextureView,
        format: wgpu::TextureFormat,
    ) {
        let wanted = gpu
            .device
            .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("objects to mask"),
                contents: bytemuck::cast_slice(&wanted(objects)),
                usage: wgpu::BufferUsages::STORAGE,
            });
        let content = [picture.size_on_card(), picture.first_hits(), &wanted];
        self.mask.cover(gpu, &content, encoder, target, format);
    }
}

/// Matches `Wanted` in `mask.wgsl`.
fn wanted(objects: &[ObjectId]) -> Vec<u32> {
    let places = objects.iter().map(|ObjectId(name)| name.index);
    let (first, last) = (places.clone().min(), places.max());
    let first = first.unwrap_or(0);
    // The shader needs at least one entry.
    let mut words = vec![0; (last.unwrap_or(0) - first) as usize + 2];
    words[0] = first;
    for ObjectId(name) in objects {
        words[(name.index - first) as usize + 1] = name.serial;
    }
    words
}

/// One way to cover a texture.
#[derive(Debug)]
struct Brush {
    /// Also the name of the step in the shader.
    label: &'static str,
    shader: wgpu::ShaderModule,
    layout: wgpu::BindGroupLayout,
    /// One for each format that was asked for so far.
    pipelines: HashMap<wgpu::TextureFormat, wgpu::RenderPipeline>,
}

impl Brush {
    fn new(
        gpu: &Gpu,
        label: &'static str,
        shader: &[&str],
        entries: &mut [wgpu::BindGroupLayoutEntry],
    ) -> Self {
        for entry in &mut *entries {
            entry.visibility = wgpu::ShaderStages::VERTEX_FRAGMENT;
        }
        let layout = wgpu::BindGroupLayoutDescriptor {
            label: Some(label),
            entries,
        };
        Self {
            label,
            shader: shader_module(&gpu.device, label, shader),
            layout: gpu.device.create_bind_group_layout(&layout),
            pipelines: HashMap::new(),
        }
    }

    fn cover(
        &mut self,
        gpu: &Gpu,
        content: &[&wgpu::Buffer],
        encoder: &mut wgpu::CommandEncoder,
        target: &wgpu::TextureView,
        format: wgpu::TextureFormat,
    ) {
        let group = gpu.bind_group(self.label, &self.layout, content);
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some(self.label),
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
        pass.set_pipeline(self.pipeline(gpu, format));
        pass.set_bind_group(0, &group, &[]);
        pass.draw(0..3, 0..1);
    }

    fn pipeline(&mut self, gpu: &Gpu, format: wgpu::TextureFormat) -> &wgpu::RenderPipeline {
        let Self {
            label,
            shader,
            layout,
            pipelines,
        } = self;
        pipelines.entry(format).or_insert_with(|| {
            let layout = gpu
                .device
                .create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                    label: Some(label),
                    bind_group_layouts: &[Some(layout)],
                    immediate_size: 0,
                });
            gpu.device
                .create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                    label: Some(label),
                    layout: Some(&layout),
                    vertex: wgpu::VertexState {
                        module: shader,
                        entry_point: Some("cover"),
                        compilation_options: Default::default(),
                        buffers: &[],
                    },
                    fragment: Some(wgpu::FragmentState {
                        module: shader,
                        entry_point: Some(label),
                        compilation_options: Default::default(),
                        targets: &[Some(format.into())],
                    }),
                    primitive: Default::default(),
                    depth_stencil: None,
                    multisample: Default::default(),
                    multiview_mask: None,
                    cache: None,
                })
        })
    }
}

#[cfg(test)]
mod tests {
    use glam::{DAffine3, UVec2, Vec3, uvec2, vec3};

    use super::super::{Camera, Renderer};
    use crate::gpu::testing::test_gpu;
    use crate::{BaseColor, Material, Object, Picture, Projection, RaySearch, Scene, Shape, Sky};

    const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba32Float;

    fn open() -> (Renderer, Scene) {
        let gpu = test_gpu();
        let renderer = Renderer::new(&gpu.device, &gpu.queue, RaySearch::Software).unwrap();
        let scene = renderer.new_scene().unwrap();
        (renderer, scene)
    }

    /// Eight by four pixels.
    fn picture(renderer: &mut Renderer, scene: &mut Scene, samples: u32) -> Picture {
        let camera = Camera::centered(DAffine3::IDENTITY, Projection::Perspective, 1.0, 2.0);
        let mut picture = renderer.new_picture(uvec2(8, 4), camera).unwrap();
        renderer.finish(scene, &mut picture, samples).unwrap();
        picture
    }

    /// What a texture of this size holds after `paint` went over it.
    fn covered(
        size: UVec2,
        paint: impl FnOnce(&mut wgpu::CommandEncoder, &wgpu::TextureView),
    ) -> Vec<[f32; 4]> {
        let gpu = test_gpu();
        let extent = wgpu::Extent3d {
            width: size.x,
            height: size.y,
            depth_or_array_layers: 1,
        };
        let texture = gpu.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("target"),
            size: extent,
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: FORMAT,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
            texture_binding_view_dimension: None,
        });
        let row = (16 * size.x).next_multiple_of(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT);
        let copy = gpu.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("copy"),
            size: u64::from(row * size.y),
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::COPY_SRC,
            mapped_at_creation: false,
        });
        let mut encoder = gpu.device.create_command_encoder(&Default::default());
        paint(&mut encoder, &texture.create_view(&Default::default()));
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
            extent,
        );
        gpu.queue.submit([encoder.finish()]);
        let content: Vec<[f32; 4]> = gpu.read(&copy).unwrap();
        let rows = content.chunks_exact(row as usize / 16);
        rows.flat_map(|row| &row[..size.x as usize])
            .copied()
            .collect()
    }

    const SKY: Vec3 = vec3(0.25, 0.5, 100.0);

    #[test]
    fn paint_covers_targets_of_every_size() {
        let (mut renderer, mut scene) = open();
        scene.set_sky(Sky::even(SKY)).unwrap();
        let picture = picture(&mut renderer, &mut scene, 3);
        for size in [uvec2(8, 4), uvec2(16, 8), uvec2(37, 5), uvec2(1, 1)] {
            let pixels = covered(size, |encoder, target| {
                renderer.paint(&picture, encoder, target, FORMAT)
            });
            assert_eq!(pixels.len(), size.element_product() as usize);
            for pixel in pixels {
                let off = Vec3::from_slice(&pixel) - SKY;
                assert!(
                    off.abs().max_element() < 1e-4 && pixel[3] == 1.0,
                    "{pixel:?}"
                );
            }
        }
    }

    #[test]
    fn nothing_drawn_is_see_through() {
        let (mut renderer, mut scene) = open();
        let picture = picture(&mut renderer, &mut scene, 0);
        let pixels = covered(uvec2(16, 8), |encoder, target| {
            renderer.paint(&picture, encoder, target, FORMAT)
        });
        assert!(pixels.iter().all(|&pixel| pixel == [0.0; 4]));
    }

    /// Two walls side by side, and masks for each, for both and for none.
    #[test]
    fn a_mask_shows_the_asked_objects_only() {
        let (mut renderer, mut scene) = open();
        let points = [
            vec3(-1.0, -1.0, -1.0),
            vec3(0.0, -1.0, -1.0),
            vec3(0.0, 1.0, -1.0),
            vec3(-1.0, 1.0, -1.0),
        ];
        let shape = Shape {
            points: &points,
            triangles: &[[0, 1, 2], [0, 2, 3]],
            normals: None,
            colors: None,
        };
        let shape = scene.add_shape(&shape).unwrap();
        let material = scene
            .add_material(Material {
                base_color: BaseColor::Value(Vec3::ONE),
            })
            .unwrap();
        let [left, right] = [0.0, 1.0].map(|x| {
            let object = Object {
                shape,
                material,
                to_world: DAffine3::from_translation(glam::dvec3(x, 0.0, 0.0)),
            };
            scene.add_object(object).unwrap()
        });
        let picture = picture(&mut renderer, &mut scene, 1);
        // An object that is gone does not come back with the next one in its place.
        scene.remove_object(left).unwrap();
        let other = scene.add_object(*scene.object(right).unwrap()).unwrap();
        let masks: [(&[_], _); 5] = [
            (&[left], [true, false]),
            (&[right], [false, true]),
            (&[right, left], [true, true]),
            (&[other], [false, false]),
            (&[], [false, false]),
        ];
        for (objects, sides) in masks {
            let pixels = covered(uvec2(16, 8), |encoder, target| {
                renderer.paint_mask(&picture, objects, encoder, target, FORMAT)
            });
            for (i, pixel) in pixels.into_iter().enumerate() {
                let is_there = sides[i % 16 / 8];
                assert_eq!(pixel, [f32::from(is_there); 4], "{objects:?}, pixel {i}");
            }
        }
    }
}
