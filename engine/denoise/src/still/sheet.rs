use objc2_metal::{
    MTLBuffer, MTLPixelFormat, MTLStorageMode, MTLTextureDescriptor, MTLTextureType,
    MTLTextureUsage,
};
use wgpu::hal;

use crate::Error;
use crate::metal::{self, Memory};

/// Memory that wgpu paints on like a texture and that Intel's library reads like a buffer, so
/// that nobody has to copy it.
///
/// Around the picture is a margin. Beyond the end of its memory the library sees black, and
/// makes mistakes near it that are two or three times as large as elsewhere. So the margin is
/// filled with a mirror image of the picture, and nobody sees what comes out there.
pub(super) struct Sheet {
    pub texture: wgpu::Texture,
    pub view: wgpu::TextureView,
    pub memory: Memory,
    /// Bytes from one row to the next.
    pub row: usize,
    /// Pixels to the right and down, with the margin.
    pub whole: [usize; 2],
}

/// The pixels to the left and above. Twice as many make nothing better.
pub(super) const MARGIN: usize = 8;

/// To the right and below there are up to so many more, until the whole is a multiple of this.
/// Otherwise the library adds black itself.
const STEP: usize = 16;

/// What the numbers of a sheet are made of.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Grain {
    /// 32 bits for each. Light in nits does not fit into fewer.
    Fine,
    /// 16 bits for each.
    Coarse,
}

impl Grain {
    pub fn format(self) -> wgpu::TextureFormat {
        match self {
            Self::Fine => wgpu::TextureFormat::Rgba32Float,
            Self::Coarse => wgpu::TextureFormat::Rgba16Float,
        }
    }

    fn metal_format(self) -> MTLPixelFormat {
        match self {
            Self::Fine => MTLPixelFormat::RGBA32Float,
            Self::Coarse => MTLPixelFormat::RGBA16Float,
        }
    }

    /// The bytes of a pixel with red, green, blue and alpha.
    pub fn pixel(self) -> usize {
        match self {
            Self::Fine => 16,
            Self::Coarse => 8,
        }
    }
}

impl Sheet {
    pub fn new(
        device: &wgpu::Device,
        metal: &metal::Device,
        [width, height]: [u32; 2],
        grain: Grain,
    ) -> Result<Self, Error> {
        const WHAT: &str = "the picture";
        let whole = [width, height].map(|side| (side as usize + 2 * MARGIN).next_multiple_of(STEP));
        // Metal wants rows and beginnings at multiples of 16 bytes at most.
        let row = whole[0] * grain.pixel();
        let memory = Memory::new(metal, row * whole[1], WHAT)?;

        // SAFETY: the size is not zero, and textures of this kind have no smaller copies.
        let shape = unsafe {
            MTLTextureDescriptor::texture2DDescriptorWithPixelFormat_width_height_mipmapped(
                grain.metal_format(),
                width as usize,
                height as usize,
                false,
            )
        };
        shape.setStorageMode(MTLStorageMode::Shared);
        shape.setUsage(MTLTextureUsage::RenderTarget | MTLTextureUsage::ShaderRead);
        let raw = memory
            .newTextureWithDescriptor_offset_bytesPerRow(
                &shape,
                MARGIN * row + MARGIN * grain.pixel(),
                row,
            )
            .ok_or(Error::OutOfMemory { what: WHAT })?;

        let size = wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        };
        let same = wgpu::TextureDescriptor {
            label: Some("picture without noise"),
            size,
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: grain.format(),
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT
                | wgpu::TextureUsages::TEXTURE_BINDING
                | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
            texture_binding_view_dimension: None,
        };
        let extent = hal::CopyExtent {
            width,
            height,
            depth: 1,
        };
        // SAFETY: the texture is from this device and has the shape that we say. It counts as
        // written, because every `start` writes to all of it before anybody can read it.
        let texture = unsafe {
            let raw = hal::metal::Device::texture_from_raw(
                raw,
                grain.format(),
                MTLTextureType::Type2D,
                1,
                1,
                extent,
                None,
            );
            device.create_texture_from_hal::<hal::api::Metal>(
                raw,
                &same,
                wgpu::TextureUses::UNINITIALIZED,
                true,
            )
        };
        Ok(Self {
            view: texture.create_view(&wgpu::TextureViewDescriptor::default()),
            texture,
            memory,
            row,
            whole,
        })
    }

    pub fn size(&self) -> [u32; 2] {
        [self.texture.width(), self.texture.height()]
    }

    pub fn bytes(&self) -> usize {
        self.memory.length()
    }
}
