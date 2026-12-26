use glam::UVec2;

use crate::gpu::Gpu;
use crate::{Error, SceneError};

/// A picture for materials to put on surfaces.
#[derive(Debug, Clone, Copy)]
pub struct Texture<'a> {
    pub size: UVec2,
    /// Any format whose numbers shaders can read as fractions. `Rgba8UnormSrgb` is what most color
    /// pictures are, and `Rgba8Unorm` most others.
    ///
    /// Compressed ones need a feature of the device, see [`Scene::takes`](crate::Scene::takes), and
    /// a size of whole blocks.
    pub format: wgpu::TextureFormat,
    /// Row by row from the top, without gaps. If the format has blocks, these are rows of blocks.
    pub bytes: &'a [u8],
}

impl Texture<'_> {
    /// Puts it on the card. The scene only needs the view.
    pub(super) fn upload(&self, gpu: &Gpu) -> Result<wgpu::TextureView, Error> {
        let format = SceneError::Format(self.format);
        if !takes(gpu, self.format) {
            return Err(format.into());
        }
        let block = UVec2::from(self.format.block_dimensions());
        if self.size % block != UVec2::ZERO {
            return Err(SceneError::WrongTexture("its sides are not whole blocks").into());
        }
        let blocks = (self.size / block).as_u64vec2().element_product();
        let bytes = self.format.block_copy_size(None).ok_or(format)?;
        let expected = blocks * u64::from(bytes);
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
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
            texture_binding_view_dimension: None,
        };
        let texture = gpu.checked("a texture", || gpu.device.create_texture(&descriptor))?;
        gpu.write_texture(&texture, self.bytes);
        Ok(texture.create_view(&Default::default()))
    }
}

/// For a texture that the caller has made.
pub(super) fn view_of(gpu: &Gpu, texture: &wgpu::Texture) -> Result<wgpu::TextureView, Error> {
    if !takes(gpu, texture.format()) {
        return Err(SceneError::Format(texture.format()).into());
    }
    let checks = [
        (
            texture.dimension() == wgpu::TextureDimension::D2,
            "it is not flat",
        ),
        (
            texture.depth_or_array_layers() == 1,
            "it has more than one layer",
        ),
        (
            texture.sample_count() == 1,
            "it has more than one sample for each pixel",
        ),
        (
            texture
                .usage()
                .contains(wgpu::TextureUsages::TEXTURE_BINDING),
            "it was made without the usage TEXTURE_BINDING",
        ),
    ];
    if let Some((_, why)) = checks.into_iter().find(|(is_right, _)| !is_right) {
        return Err(SceneError::WrongTexture(why).into());
    }
    // Nobody can ask a texture for its device, or whether it is still there. But the device refuses
    // to bind it then.
    let bound = gpu.checked("a texture", || {
        let view = texture.create_view(&Default::default());
        let layout = wgpu::BindGroupLayoutDescriptor {
            label: Some("a texture of the caller"),
            entries: &[readable_entry(0)],
        };
        let group = wgpu::BindGroupDescriptor {
            label: Some("a texture of the caller"),
            layout: &gpu.device.create_bind_group_layout(&layout),
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::TextureView(&view),
            }],
        };
        drop(gpu.device.create_bind_group(&group));
        view
    });
    bound.map_err(|error| match error {
        Error::Device(_) => {
            let why = "it is from another device, or somebody has destroyed it";
            SceneError::WrongTexture(why).into()
        }
        other => other,
    })
}

/// Whether shaders can read the numbers in such a texture as fractions.
pub(super) fn takes(gpu: &Gpu, format: wgpu::TextureFormat) -> bool {
    let features = gpu.device.features();
    let read_as = format.sample_type(None, Some(features));
    let is_fraction = matches!(read_as, Some(wgpu::TextureSampleType::Float { .. }));
    is_fraction && features.contains(format.required_features())
}

/// The layout entry for a texture that shaders read. They blend its pixels themselves, so the card
/// need not know how to do that.
pub(super) fn readable_entry(binding: u32) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding,
        visibility: wgpu::ShaderStages::COMPUTE,
        ty: wgpu::BindingType::Texture {
            sample_type: wgpu::TextureSampleType::Float { filterable: false },
            view_dimension: wgpu::TextureViewDimension::D2,
            multisampled: false,
        },
        count: None,
    }
}
