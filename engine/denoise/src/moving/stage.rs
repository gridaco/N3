use std::array;

use objc2::rc::Retained;
use objc2_metal::{
    MTLCommandBuffer, MTLCommandQueue, MTLDevice, MTLPixelFormat, MTLStorageMode,
    MTLTextureDescriptor, MTLTextureUsage,
};

use super::Frame;
use super::apple::{Layers, Scaler};
use super::levels::Levels;
use super::programs::{self, Found, Programs};
use crate::metal::{self, Handed, Memory};
use crate::{Error, Layer};

/// What the caller paints, and with how many numbers for each pixel.
pub(super) const LAYERS: Layers<(Layer, wgpu::TextureFormat, MTLPixelFormat)> = {
    use wgpu::TextureFormat as Format;
    [
        (
            Layer::Color,
            Format::Rgba32Float,
            MTLPixelFormat::RGBA32Float,
        ),
        (
            Layer::SurfaceColor,
            Format::Rgba16Float,
            MTLPixelFormat::RGBA16Float,
        ),
        (
            Layer::MirrorColor,
            Format::Rgba16Float,
            MTLPixelFormat::RGBA16Float,
        ),
        (
            Layer::Normal,
            Format::Rgba16Float,
            MTLPixelFormat::RGBA16Float,
        ),
        (Layer::Roughness, Format::R16Float, MTLPixelFormat::R16Float),
        (Layer::Depth, Format::R32Float, MTLPixelFormat::R32Float),
        (Layer::Motion, Format::Rg16Float, MTLPixelFormat::RG16Float),
    ]
};

/// Everything that depends on how large the pictures are.
pub(super) struct Stage {
    pub from: [u32; 2],
    pub to: [u32; 2],
    /// In the order of [`LAYERS`].
    pub layers: Vec<Painted>,
    /// Light without the color of what it fell on. Two of them, to go from one to the other.
    pub light: [Retained<metal::Texture>; 2],
    /// Alternating pairs of light with uncertainty and color with log depth.
    /// The old pair stays readable until all reprojections finish.
    pub history: [[Retained<metal::Texture>; 2]; 2],
    /// Where the current picture matters more than the earlier ones.
    pub reactive: Retained<metal::Texture>,
    pub scaler: Scaler,
    /// What the scaler gives back.
    pub scaled: Retained<metal::Texture>,
    /// The same with its light, for the caller.
    pub finished: Retained<metal::Texture>,
    pub result: wgpu::Texture,
    /// Holds [`Levels`].
    pub levels: Memory,
    /// One pixel, from which the scaler reads the exposure.
    pub exposure: Retained<metal::Texture>,
}

// SAFETY: Metal does not care which thread uses its things, as long as one at a time does. First
// that is the one that makes this, and from then on `Moving::next`, which has one caller.
unsafe impl Send for Stage {}
// SAFETY: as above.
unsafe impl Sync for Stage {}

/// A layer that the caller paints.
pub(super) struct Painted {
    pub layer: Layer,
    pub raw: Retained<metal::Texture>,
    pub view: wgpu::TextureView,
}

impl Stage {
    /// Takes about 50 ms, and a second or two when this Mac has never done it before.
    ///
    /// The sizes have to be allowed.
    pub fn new(
        device: &wgpu::Device,
        metal: &metal::Device,
        programs: &Programs,
        [from, to]: [[u32; 2]; 2],
    ) -> Result<Self, Error> {
        const FULL: Error = Error::OutOfMemory {
            what: "pictures in motion",
        };
        // The colors are dark enough for 16 bits then.
        let scaled = MTLPixelFormat::RGBA16Float;
        let finished = MTLPixelFormat::RGBA32Float;
        let scaler = Scaler::new(metal, [from, to], LAYERS.map(|layer| layer.2), scaled);
        let scaler = scaler.ok_or(FULL)?;
        let ours = MTLTextureUsage::ShaderRead | MTLTextureUsage::ShaderWrite;
        let (usages, scaled_usage, reactive_usage) = scaler.usages();

        let mut layers = Vec::new();
        for ((layer, format, raw), usage) in LAYERS.into_iter().zip(usages) {
            let usage = usage | ours | MTLTextureUsage::RenderTarget;
            let raw = texture(metal, from, raw, usage).ok_or(FULL)?;
            let usage =
                wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING;
            let texture = metal::wrap(device, raw.clone(), format, usage);
            layers.push(Painted {
                layer,
                raw,
                view: texture.create_view(&wgpu::TextureViewDescriptor::default()),
            });
        }
        let light = || texture(metal, from, MTLPixelFormat::RGBA16Float, ours).ok_or(FULL);
        let history = [[light()?, light()?], [light()?, light()?]];
        let light = [light()?, light()?];
        let scaled = texture(metal, to, scaled, scaled_usage | ours).ok_or(FULL)?;
        let finished = texture(metal, to, finished, ours).ok_or(FULL)?;
        let usage = wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_SRC;
        let stage = Self {
            from,
            to,
            result: metal::wrap(
                device,
                finished.clone(),
                wgpu::TextureFormat::Rgba32Float,
                usage,
            ),
            levels: Memory::new(metal, size_of::<Levels>(), "a few numbers")?,
            exposure: texture(metal, [1, 1], MTLPixelFormat::R16Float, ours).ok_or(FULL)?,
            layers,
            light,
            history,
            reactive: texture(metal, from, MTLPixelFormat::R8Unorm, reactive_usage | ours)
                .ok_or(FULL)?,
            scaler,
            scaled,
            finished,
        };
        let layers = array::from_fn(|index| &*stage.layers[index].raw);
        let result = &stage.scaled;
        stage
            .scaler
            .connect(layers, &stage.exposure, result, &stage.reactive);
        stage.practice(metal, programs)?;
        Ok(stage)
    }

    /// Works on a black picture that nobody gets to see. The scaler needs ten times as long for
    /// its first picture as for all others, and it is not the caller who should wait for that.
    /// It also paints the result for the first time.
    fn practice(&self, device: &metal::Device, programs: &Programs) -> Result<(), Error> {
        let found = Found::memory(device)?;
        let frame = Frame {
            from: self.from,
            to: self.to,
            place_in_pixel: [0.0; 2],
            is_cut: true,
        };
        let queue = device.newCommandQueue().ok_or(Error::DeviceLost)?;
        let commands = queue.commandBuffer().ok_or(Error::DeviceLost)?;
        Programs::clear(&commands, self);
        let history = super::History {
            read: 0,
            change: [0.0; 2],
            fresh: true,
        };
        programs.work(
            &commands,
            self,
            &found,
            &frame,
            history,
            super::Settings::default(),
        );
        commands.commit();
        Handed::new(commands).end()?;
        programs::read(&found).map(|_| ())
    }

    pub fn sizes(&self) -> [[u32; 2]; 2] {
        [self.from, self.to]
    }
}

fn texture(
    device: &metal::Device,
    [width, height]: [u32; 2],
    format: MTLPixelFormat,
    usage: MTLTextureUsage,
) -> Option<Retained<metal::Texture>> {
    // SAFETY: the size is not zero, and textures of this kind have no smaller copies.
    let shape = unsafe {
        MTLTextureDescriptor::texture2DDescriptorWithPixelFormat_width_height_mipmapped(
            format,
            width as usize,
            height as usize,
            false,
        )
    };
    shape.setStorageMode(MTLStorageMode::Private);
    shape.setUsage(usage);
    device.newTextureWithDescriptor(&shape)
}
