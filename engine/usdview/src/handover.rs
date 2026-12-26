//! From the graphics card into the buffers of the host.

use glam::{UVec2, Vec4};
use n3_live::CleanPicture;
use n3_render::Renderer;
use wgpu::{BufferUsages, TextureFormat, TextureUsages};

/// Pictures of one size on their way to the host.
pub struct Handover {
    device: wgpu::Device,
    queue: wgpu::Queue,
    pub size: UVec2,
    colors: wgpu::TextureView,
    coverage: wgpu::TextureView,
    depths: wgpu::TextureView,
    terms: wgpu::Buffer,
    pipeline: wgpu::ComputePipeline,
    bindings: wgpu::BindGroup,
    made: [wgpu::Buffer; 2],
    /// Copies of these for the processor. After the first picture they are always open.
    copies: [wgpu::Buffer; 2],
    /// The number of the last picture that got here.
    receipt: u32,
}

/// Matches `Terms` in the shader.
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
#[repr(C)]
struct Terms {
    background: [f32; 4],
    depth: [f32; 4],
    size: [u32; 2],
    exposure: f32,
    receipt: u32,
}

const COLOR: TextureFormat = TextureFormat::Rgba16Float;
const DEPTH: TextureFormat = TextureFormat::R32Float;

impl Handover {
    pub fn new(device: &wgpu::Device, queue: &wgpu::Queue, size: UVec2) -> Self {
        let texture = |label, format| {
            let texture = device.create_texture(&wgpu::TextureDescriptor {
                label: Some(label),
                size: wgpu::Extent3d {
                    width: size.x,
                    height: size.y,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format,
                usage: TextureUsages::RENDER_ATTACHMENT | TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
                texture_binding_view_dimension: None,
            });
            texture.create_view(&Default::default())
        };
        let buffer = |label, size, usage| {
            device.create_buffer(&wgpu::BufferDescriptor {
                label: Some(label),
                size,
                usage,
                mapped_at_creation: false,
            })
        };
        let pixels = u64::from(size.x) * u64::from(size.y);
        // Behind the last depth comes the receipt.
        let sizes = [pixels * 8, pixels * 4 + 4];
        let [colors, coverage] = ["host colors", "host coverage"].map(|name| texture(name, COLOR));
        let depths = texture("host depths", DEPTH);
        let terms = buffer(
            "host terms",
            size_of::<Terms>() as u64,
            BufferUsages::UNIFORM | BufferUsages::COPY_DST,
        );
        let made = sizes.map(|size| {
            buffer(
                "for the host",
                size,
                BufferUsages::STORAGE | BufferUsages::COPY_SRC,
            )
        });
        let copies = sizes.map(|size| {
            buffer(
                "the host's",
                size,
                BufferUsages::MAP_READ | BufferUsages::COPY_DST,
            )
        });
        let pipeline = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
            label: Some("hand over"),
            layout: None,
            module: &device.create_shader_module(wgpu::include_wgsl!("handover.wgsl")),
            entry_point: None,
            compilation_options: Default::default(),
            cache: None,
        });
        let resources = [
            terms.as_entire_binding(),
            wgpu::BindingResource::TextureView(&colors),
            wgpu::BindingResource::TextureView(&coverage),
            wgpu::BindingResource::TextureView(&depths),
            made[0].as_entire_binding(),
            made[1].as_entire_binding(),
        ];
        let entries: Vec<_> = (0..)
            .zip(resources)
            .map(|(binding, resource)| wgpu::BindGroupEntry { binding, resource })
            .collect();
        let bindings = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("hand over"),
            layout: &pipeline.get_bind_group_layout(0),
            entries: &entries,
        });
        Self {
            device: device.clone(),
            queue: queue.clone(),
            size,
            colors,
            coverage,
            depths,
            terms,
            pipeline,
            bindings,
            made,
            copies,
            receipt: 0,
        }
    }

    /// Brings the best picture there is to the processor, and waits for it. `depth` is what
    /// [`depth`](crate::view::depth) says.
    ///
    /// False: there is none, or the card has lost it. The last one is gone then as well.
    pub fn take(
        &mut self,
        renderer: &mut Renderer,
        picture: &mut CleanPicture,
        background: Vec4,
        exposure: f32,
        depth: [f32; 4],
    ) -> bool {
        let mut encoder = self.device.create_command_encoder(&Default::default());
        if !picture.paint(renderer, &mut encoder, &self.colors, COLOR) {
            return false;
        }
        // The clean picture has no alpha, but that has next to no noise anyway.
        let best = picture.live().best().expect("something was painted");
        renderer.paint(best, &mut encoder, &self.coverage, COLOR);
        renderer.paint_depth(best, &mut encoder, &self.depths, DEPTH);

        let before = std::mem::replace(&mut self.receipt, 0);
        let receipt = before.wrapping_add(1).max(1);
        let terms = Terms {
            background: background.into(),
            depth,
            size: self.size.into(),
            exposure,
            receipt,
        };
        if before != 0 {
            self.copies.iter().for_each(wgpu::Buffer::unmap);
        }
        self.queue
            .write_buffer(&self.terms, 0, bytemuck::bytes_of(&terms));
        let mut pass = encoder.begin_compute_pass(&Default::default());
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(0, &self.bindings, &[]);
        let groups = self.size.map(|side| side.div_ceil(8));
        pass.dispatch_workgroups(groups.x, groups.y, 1);
        drop(pass);
        for (made, copy) in self.made.iter().zip(&self.copies) {
            encoder.copy_buffer_to_buffer(made, 0, copy, 0, made.size());
            encoder.map_buffer_on_submit(copy, wgpu::MapMode::Read, .., |_| {});
        }
        self.queue.submit([encoder.finish()]);
        let waited = self.device.poll(wgpu::PollType::wait_indefinitely());
        self.receipt = receipt;
        if waited.is_err() || !self.has_arrived() {
            // Whatever is there, it is not this picture.
            self.copies.iter().for_each(wgpu::Buffer::unmap);
            self.receipt = 0;
            return false;
        }
        true
    }

    /// When the card loses work, nobody says so. Then the receipt is not the right one.
    fn has_arrived(&self) -> bool {
        // Not only the end, because parts may only begin at every eighth byte.
        let depths = self.copies[1].slice(..).get_mapped_range();
        depths.is_ok_and(|depths| depths.ends_with(&self.receipt.to_ne_bytes()))
    }

    /// Half floats for red, green, blue and alpha. False when `to` has another size, or nothing is
    /// there.
    pub fn copy_colors(&self, to: &mut [u8]) -> bool {
        self.copy(0, to)
    }

    /// A float for every pixel.
    pub fn copy_depths(&self, to: &mut [u8]) -> bool {
        self.copy(1, to)
    }

    fn copy(&self, which: usize, to: &mut [u8]) -> bool {
        let pixels = self.size.x as usize * self.size.y as usize;
        if self.receipt == 0 || to.len() != pixels * [8, 4][which] {
            return false;
        }
        let from = self.copies[which]
            .slice(..to.len() as u64)
            .get_mapped_range();
        from.map(|from| to.copy_from_slice(&from)).is_ok()
    }
}

#[cfg(test)]
mod tests;
