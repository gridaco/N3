use glam::UVec2;
use wgpu::util::DeviceExt;

use crate::gpu::Gpu;
use crate::{Error, SceneError};

/// A picture for materials to put on surfaces.
#[derive(Debug, Clone, Copy)]
pub struct Texture<'a> {
    pub size: UVec2,
    /// Any format whose numbers shaders can read as fractions, and that is not compressed.
    /// `Rgba8UnormSrgb` is what most color pictures are, and `Rgba8Unorm` most others.
    pub format: wgpu::TextureFormat,
    /// Row by row from the top, without gaps.
    pub bytes: &'a [u8],
}

impl Texture<'_> {
    /// Puts it on the card. The scene only needs the view.
    pub(super) fn upload(&self, gpu: &Gpu) -> Result<wgpu::TextureView, Error> {
        let sample_type = self.format.sample_type(None, Some(gpu.device.features()));
        let is_readable = matches!(sample_type, Some(wgpu::TextureSampleType::Float { .. }));
        let pixel = self.format.block_copy_size(None);
        let Some(pixel) = pixel.filter(|_| is_readable && !self.format.is_compressed()) else {
            return Err(SceneError::Format(self.format).into());
        };
        let expected = self.size.as_u64vec2().element_product() * u64::from(pixel);
        let found = self.bytes.len() as u64;
        if expected == 0 || expected != found {
            return Err(SceneError::WrongSize { expected, found }.into());
        }
        let descriptor = wgpu::TextureDescriptor {
            label: Some("texture"),
            size: wgpu::Extent3d {
                width: self.size.x,
                height: self.size.y,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: self.format,
            usage: wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
            texture_binding_view_dimension: None,
        };
        gpu.checked("a texture", || {
            gpu.device
                .create_texture_with_data(&gpu.queue, &descriptor, Default::default(), self.bytes)
                .create_view(&Default::default())
        })
    }
}
