//! Draws what egui makes of the interface.
//!
//! `egui-wgpu` usually does this, but its newest release still asks for wgpu 30.

use std::collections::HashMap;
use std::ops::Range;

use egui::epaint::{ClippedPrimitive, ImageData, ImageDelta, Primitive, Vertex};
use egui::{Rect, TextureFilter, TextureId, TextureOptions, TextureWrapMode, TexturesDelta};
use glam::UVec2;
use wgpu::util::DeviceExt;

/// Paints interfaces over textures of one format.
#[derive(Debug)]
pub struct Painter {
    device: wgpu::Device,
    queue: wgpu::Queue,
    pipeline: wgpu::RenderPipeline,
    size_layout: wgpu::BindGroupLayout,
    image_layout: wgpu::BindGroupLayout,
    images: HashMap<TextureId, Image>,
}

#[derive(Debug)]
struct Image {
    texture: wgpu::Texture,
    group: wgpu::BindGroup,
}

/// One interface, ready to be painted.
#[derive(Debug)]
pub struct Painted {
    size_group: wgpu::BindGroup,
    corners: wgpu::Buffer,
    indices: wgpu::Buffer,
    draws: Vec<Draw>,
}

#[derive(Debug)]
struct Draw {
    image: TextureId,
    /// Left, top, width and height, in pixels.
    clip: [u32; 4],
    indices: Range<u32>,
    first_corner: i32,
}

impl Painter {
    /// `format` holds colors as a screen takes them. It must not convert them itself.
    pub fn new(device: &wgpu::Device, queue: &wgpu::Queue, format: wgpu::TextureFormat) -> Self {
        assert!(
            !format.has_srgb_suffix(),
            "the interface is already in sRGB"
        );
        let shader = device.create_shader_module(wgpu::include_wgsl!("interface.wgsl"));
        let layout = |entries: &[(wgpu::ShaderStages, wgpu::BindingType)]| {
            let entries: Vec<_> = entries
                .iter()
                .zip(0..)
                .map(|(&(visibility, ty), binding)| wgpu::BindGroupLayoutEntry {
                    binding,
                    visibility,
                    ty,
                    count: None,
                })
                .collect();
            device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                label: Some("interface"),
                entries: &entries,
            })
        };
        let size_layout = layout(&[(
            wgpu::ShaderStages::VERTEX,
            wgpu::BindingType::Buffer {
                ty: wgpu::BufferBindingType::Uniform,
                has_dynamic_offset: false,
                min_binding_size: None,
            },
        )]);
        let image_layout = layout(&[
            (
                wgpu::ShaderStages::FRAGMENT,
                wgpu::BindingType::Texture {
                    sample_type: wgpu::TextureSampleType::Float { filterable: true },
                    view_dimension: wgpu::TextureViewDimension::D2,
                    multisampled: false,
                },
            ),
            (
                wgpu::ShaderStages::FRAGMENT,
                wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
            ),
        ]);
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("interface"),
            bind_group_layouts: &[Some(&size_layout), Some(&image_layout)],
            immediate_size: 0,
        });
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("interface"),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("place"),
                compilation_options: Default::default(),
                buffers: &[Some(wgpu::VertexBufferLayout {
                    array_stride: size_of::<Vertex>() as u64,
                    step_mode: wgpu::VertexStepMode::Vertex,
                    attributes: &wgpu::vertex_attr_array![0 => Float32x2, 1 => Float32x2, 2 => Unorm8x4],
                })],
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("paint"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format,
                    blend: Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            primitive: Default::default(),
            depth_stencil: None,
            multisample: Default::default(),
            multiview_mask: None,
            cache: None,
        });
        Self {
            device: device.clone(),
            queue: queue.clone(),
            pipeline,
            size_layout,
            image_layout,
            images: HashMap::new(),
        }
    }

    /// Hands an interface to the card, for a target of `size` pixels. Call it for every
    /// interface, in order, because each one only brings the images that changed.
    pub fn prepare(
        &mut self,
        primitives: &[ClippedPrimitive],
        images: &TexturesDelta,
        size: UVec2,
        pixels_per_point: f32,
    ) -> Painted {
        for (id, changes) in &images.set {
            for change in changes {
                self.set_image(*id, change);
            }
        }
        let (mut corners, mut indices, mut draws) = (Vec::new(), Vec::new(), Vec::new());
        for ClippedPrimitive {
            clip_rect,
            primitive,
        } in primitives
        {
            let Primitive::Mesh(mesh) = primitive else {
                unreachable!("the viewer's interface has no other parts");
            };
            let clip = pixels(*clip_rect * pixels_per_point, size);
            if mesh.indices.is_empty() || clip[2] == 0 || clip[3] == 0 {
                continue;
            }
            let start = indices.len() as u32;
            draws.push(Draw {
                image: mesh.texture_id,
                clip,
                indices: start..start + mesh.indices.len() as u32,
                first_corner: corners.len() as i32,
            });
            corners.extend_from_slice(&mesh.vertices);
            indices.extend_from_slice(&mesh.indices);
        }
        let buffer = |label, contents: &[u8], usage| {
            let content = wgpu::util::BufferInitDescriptor {
                label: Some(label),
                contents,
                usage,
            };
            self.device.create_buffer_init(&content)
        };
        let in_points = size.as_vec2() / pixels_per_point;
        let in_points = buffer(
            "size of the interface",
            bytemuck::bytes_of(&in_points),
            wgpu::BufferUsages::UNIFORM,
        );
        Painted {
            size_group: self.device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("size of the interface"),
                layout: &self.size_layout,
                entries: &[wgpu::BindGroupEntry {
                    binding: 0,
                    resource: in_points.as_entire_binding(),
                }],
            }),
            corners: buffer(
                "corners of the interface",
                bytemuck::cast_slice(&corners),
                wgpu::BufferUsages::VERTEX,
            ),
            indices: buffer(
                "triangles of the interface",
                bytemuck::cast_slice(&indices),
                wgpu::BufferUsages::INDEX,
            ),
            draws,
        }
    }

    pub fn paint(&self, interface: &Painted, pass: &mut wgpu::RenderPass) {
        if interface.draws.is_empty() {
            return;
        }
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(0, &interface.size_group, &[]);
        pass.set_vertex_buffer(0, interface.corners.slice(..));
        pass.set_index_buffer(interface.indices.slice(..), wgpu::IndexFormat::Uint32);
        for draw in &interface.draws {
            let [left, top, width, height] = draw.clip;
            pass.set_scissor_rect(left, top, width, height);
            let image = self.images.get(&draw.image);
            let image = image.expect("the interface brings its images before it uses them");
            pass.set_bind_group(1, &image.group, &[]);
            pass.draw_indexed(draw.indices.clone(), draw.first_corner, 0..1);
        }
    }

    /// Forgets the images an interface does not need any more. Comes after it was painted.
    pub fn forget(&mut self, images: &TexturesDelta) {
        for id in &images.free {
            self.images.remove(id);
        }
    }

    fn set_image(&mut self, id: TextureId, change: &ImageDelta) {
        let ImageData::Color(image) = &change.image;
        let [width, height] = image.resolution().map(|side| side as u32);
        let size = wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        };
        if change.pos.is_none() {
            let texture = self.device.create_texture(&wgpu::TextureDescriptor {
                label: Some("image of the interface"),
                size,
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::Rgba8Unorm,
                usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
                view_formats: &[],
                texture_binding_view_dimension: None,
            });
            let group = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("image of the interface"),
                layout: &self.image_layout,
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: wgpu::BindingResource::TextureView(
                            &texture.create_view(&Default::default()),
                        ),
                    },
                    wgpu::BindGroupEntry {
                        binding: 1,
                        resource: wgpu::BindingResource::Sampler(
                            &self.device.create_sampler(&sampler(change.options)),
                        ),
                    },
                ],
            });
            self.images.insert(id, Image { texture, group });
        }
        let known = self.images.get(&id);
        let known = known.expect("only images that are there are changed in parts");
        let [x, y] = change.pos.unwrap_or_default().map(|at| at as u32);
        self.queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture: &known.texture,
                mip_level: 0,
                origin: wgpu::Origin3d { x, y, z: 0 },
                aspect: wgpu::TextureAspect::All,
            },
            bytemuck::cast_slice(image.pixels()),
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(4 * width),
                rows_per_image: None,
            },
            size,
        );
    }
}

/// The part of a target of `size` pixels that lies in a rectangle: left, top, width and
/// height.
pub fn pixels(rect: Rect, size: UVec2) -> [u32; 4] {
    // Casting ends negative numbers at zero.
    let inside = |at: f32, end: u32| (at.round() as u32).min(end);
    let [left, right] = [rect.min.x, rect.max.x].map(|x| inside(x, size.x));
    let [top, bottom] = [rect.min.y, rect.max.y].map(|y| inside(y, size.y));
    [
        left,
        top,
        right.saturating_sub(left),
        bottom.saturating_sub(top),
    ]
}

fn sampler(options: TextureOptions) -> wgpu::SamplerDescriptor<'static> {
    let filter = |filter| match filter {
        TextureFilter::Nearest => wgpu::FilterMode::Nearest,
        TextureFilter::Linear => wgpu::FilterMode::Linear,
    };
    let beyond = match options.wrap_mode {
        TextureWrapMode::ClampToEdge => wgpu::AddressMode::ClampToEdge,
        TextureWrapMode::Repeat => wgpu::AddressMode::Repeat,
        TextureWrapMode::MirroredRepeat => wgpu::AddressMode::MirrorRepeat,
    };
    wgpu::SamplerDescriptor {
        label: Some("image of the interface"),
        mag_filter: filter(options.magnification),
        min_filter: filter(options.minification),
        address_mode_u: beyond,
        address_mode_v: beyond,
        ..Default::default()
    }
}

#[cfg(test)]
mod tests {
    use egui::{Color32, FontId, RawInput, ViewportInfo, pos2, vec2};

    use super::*;
    use crate::testing::{FORMAT, Target, gpu};

    const SIZE: UVec2 = UVec2::new(200, 100);
    const PIXELS_PER_POINT: f32 = 2.0;
    const BEHIND: Color32 = Color32::from_rgb(200, 100, 50);

    /// Paints what `paint` does over a target of 100 by 50 points, and returns the pixel
    /// at each of `points`.
    fn painted(points: &[egui::Pos2], paint: impl Fn(&egui::Painter)) -> Vec<[u8; 3]> {
        let (device, queue) = gpu();
        let target = Target::new(SIZE);
        let context = egui::Context::default();
        let mut painter = Painter::new(device, queue, FORMAT);
        // The first frame brings the font, and the second one only what changed.
        for _ in 0..2 {
            let mut input = RawInput {
                screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(100.0, 50.0))),
                ..Default::default()
            };
            let window = ViewportInfo {
                native_pixels_per_point: Some(PIXELS_PER_POINT),
                ..Default::default()
            };
            input.viewports.insert(egui::ViewportId::ROOT, window);
            let mut output = context.run_ui(input, |ui| {
                ui.painter().rect_filled(ui.max_rect(), 0.0, BEHIND);
                paint(ui.painter());
            });
            assert_eq!(output.pixels_per_point, PIXELS_PER_POINT);
            let shapes = std::mem::take(&mut output.shapes);
            let primitives = context.tessellate(shapes, PIXELS_PER_POINT);
            let interface =
                painter.prepare(&primitives, &output.textures_delta, SIZE, PIXELS_PER_POINT);
            let mut encoder = device.create_command_encoder(&Default::default());
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &target.view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: Default::default(),
                })],
                ..Default::default()
            });
            painter.paint(&interface, &mut pass);
            drop(pass);
            queue.submit([encoder.finish()]);
            painter.forget(&output.textures_delta);
            output.textures_delta.clear();
        }
        let pixels = target.read();
        let at = |point: &egui::Pos2| {
            let pixel = *point * PIXELS_PER_POINT;
            pixels[pixel.y as usize * SIZE.x as usize + pixel.x as usize]
        };
        points.iter().map(at).collect()
    }

    #[test]
    fn colors_arrive_as_they_were_chosen() {
        let area = Rect::from_min_max(pos2(10.0, 10.0), pos2(30.0, 20.0));
        let points = [pos2(8.0, 15.0), pos2(20.0, 15.0), pos2(32.0, 15.0)];
        let blue = Color32::from_rgb(12, 34, 156);
        let shown = painted(&points, |painter| {
            painter.rect_filled(area, 0.0, blue);
        });
        let behind = [BEHIND.r(), BEHIND.g(), BEHIND.b()];
        assert_eq!(shown, [behind, [12, 34, 156], behind]);

        // Half white over it lies in the middle, in the numbers a screen takes.
        let half = Color32::from_rgba_unmultiplied(255, 255, 255, 128);
        let shown = painted(&points[1..2], |painter| {
            painter.rect_filled(area, 0.0, half);
        });
        assert_eq!(shown, [[228, 178, 153]]);
    }

    #[test]
    fn what_is_cut_off_is_not_painted() {
        let part = Rect::from_min_max(pos2(0.0, 0.0), pos2(50.0, 25.0));
        let points = [pos2(48.0, 23.0), pos2(52.0, 23.0), pos2(48.0, 27.0)];
        let shown = painted(&points, |painter| {
            let everywhere = painter.clip_rect();
            let painter = painter.with_clip_rect(part);
            painter.rect_filled(everywhere, 0.0, Color32::BLACK);
        });
        let behind = [BEHIND.r(), BEHIND.g(), BEHIND.b()];
        assert_eq!(shown, [[0; 3], behind, behind]);
    }

    #[test]
    fn letters_can_be_seen() {
        let points: Vec<_> = (0..200).map(|x| pos2(x as f32 * 0.5, 25.0)).collect();
        let shown = painted(&points, |painter| {
            let font = FontId::proportional(20.0);
            let middle = pos2(50.0, 25.0);
            painter.text(
                middle,
                egui::Align2::CENTER_CENTER,
                "HHHH",
                font,
                Color32::WHITE,
            );
        });
        assert!(shown.contains(&[255; 3]), "{shown:?}");
    }

    #[test]
    fn rectangles_end_where_the_target_ends() {
        let size = UVec2::new(100, 50);
        let rect =
            |left, top, right, bottom| Rect::from_min_max(pos2(left, top), pos2(right, bottom));
        for (rect, expected) in [
            (rect(10.4, 9.6, 20.0, 30.0), [10, 10, 10, 20]),
            (rect(-20.0, -5.0, 300.0, 300.0), [0, 0, 100, 50]),
            (rect(120.0, 10.0, 130.0, 20.0), [100, 10, 0, 10]),
            (rect(30.0, 30.0, 20.0, 20.0), [30, 30, 0, 0]),
            (Rect::EVERYTHING, [0, 0, 100, 50]),
        ] {
            assert_eq!(pixels(rect, size), expected, "{rect:?}");
        }
    }
}
