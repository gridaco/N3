use std::num::NonZeroU32;

use glam::UVec2;

use super::texture::Texture;
use crate::Error;
use crate::gpu::{Gpu, storage_entries};
use crate::openpbr::Tables;

/// The card has to know a number when it is opened. Room that is not used costs nothing.
pub(crate) const MOST_TEXTURES: u32 = 1 << 14;

/// What all scenes of one renderer have in common.
#[derive(Debug, Clone)]
pub(crate) struct Common {
    /// How shaders see a scene. Matches `scene.wgsl`.
    pub layout: wgpu::BindGroupLayout,
    tables: Tables,
    /// Goes where a texture was removed, because the list on the card has no gaps.
    no_texture: wgpu::TextureView,
}

impl Common {
    pub fn new(gpu: &Gpu) -> Result<Self, Error> {
        let textures = wgpu::BindGroupLayoutEntry {
            binding: 9,
            visibility: wgpu::ShaderStages::COMPUTE,
            ty: wgpu::BindingType::Texture {
                sample_type: wgpu::TextureSampleType::Float { filterable: false },
                view_dimension: wgpu::TextureViewDimension::D2,
                multisampled: false,
            },
            count: NonZeroU32::new(MOST_TEXTURES),
        };
        let mut entries = storage_entries(0..9, true);
        entries.push(textures);
        entries.extend(Tables::layout_entries());
        let layout = gpu
            .device
            .create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                label: Some("scene"),
                entries: &entries,
            });
        let black = Texture {
            size: UVec2::ONE,
            format: wgpu::TextureFormat::Rgba8Unorm,
            bytes: &[0; 4],
        };
        Ok(Self {
            layout,
            tables: Tables::new(gpu),
            no_texture: black.upload(gpu)?,
        })
    }

    /// `buffers` are in the order of `scene.wgsl`, and so are the textures.
    pub fn bind<'a>(
        &'a self,
        gpu: &Gpu,
        buffers: [&wgpu::Buffer; 9],
        textures: impl Iterator<Item = Option<&'a wgpu::TextureView>>,
    ) -> wgpu::BindGroup {
        let textures = textures.map(|texture| texture.unwrap_or(&self.no_texture));
        let mut textures: Vec<_> = textures.collect();
        if textures.is_empty() {
            textures.push(&self.no_texture);
        }
        let mut entries: Vec<_> = (0..)
            .zip(buffers)
            .map(|(binding, buffer)| wgpu::BindGroupEntry {
                binding,
                resource: buffer.as_entire_binding(),
            })
            .collect();
        entries.push(wgpu::BindGroupEntry {
            binding: 9,
            resource: wgpu::BindingResource::TextureViewArray(&textures),
        });
        entries.extend(self.tables.entries());
        gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("scene"),
            layout: &self.layout,
            entries: &entries,
        })
    }
}
