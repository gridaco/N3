//! What a picture knows about the things in its pixels: which light is that of artwork, and how
//! much of each pixel every thing covers.

use super::{Exposed, Seen, storage};
use crate::Error;
use crate::gpu::Gpu;

/// How much of a pixel one thing covers. Matches `Share` in `shares.wgsl`.
#[derive(Debug, Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
#[repr(C)]
pub(super) struct Share {
    /// Zero: that is where nothing is.
    serial: u32,
    /// How many samples have seen it first.
    samples: u32,
}

/// So many things each pixel remembers: `SHARES` in `shares.wgsl`.
pub(super) const SHARES: usize = 4;

const SHARES_BYTES: u64 = (SHARES * size_of::<Share>()) as u64;

/// With fewer samples, smooth edges would flicker.
const CALM: u32 = 16;

/// The buffers have only one empty pixel each until somebody asks for them.
#[derive(Debug)]
pub(super) struct Sorted {
    pub keeps_layers: bool,
    pub keeps_masks: bool,
    /// The first sample that counts in all pixels for the masks.
    first_masked: u32,
    /// The light of artwork. The film of the picture has all other light then.
    pub artwork: wgpu::Buffer,
    /// [`SHARES`] for each pixel, some of them empty.
    pub shares: wgpu::Buffer,
}

impl Sorted {
    pub fn new(gpu: &Gpu) -> Self {
        Self {
            keeps_layers: false,
            keeps_masks: false,
            first_masked: 0,
            artwork: storage(gpu, "artwork", Exposed::BYTES),
            shares: storage(gpu, "shares", SHARES_BYTES),
        }
    }

    /// For a picture with so many `pixels`. When this fails, nothing has changed.
    pub fn keep_layers(&mut self, gpu: &Gpu, keep: bool, pixels: u64) -> Result<(), Error> {
        let bytes = Exposed::BYTES * if keep { pixels } else { 1 };
        self.artwork = buffer(gpu, "the layers of the picture", bytes)?;
        self.keeps_layers = keep;
        Ok(())
    }

    /// The same, from this sample on.
    pub fn keep_masks(
        &mut self,
        gpu: &Gpu,
        keep: bool,
        pixels: u64,
        first: u32,
    ) -> Result<(), Error> {
        let bytes = SHARES_BYTES * if keep { pixels } else { 1 };
        self.shares = buffer(gpu, "the masks of the picture", bytes)?;
        self.keeps_masks = keep;
        self.first_masked = first;
        Ok(())
    }

    /// Whether so many samples of the picture are enough for them.
    pub fn has_smooth_masks(&self, samples: u32) -> bool {
        self.keeps_masks && samples >= self.first_masked + CALM
    }

    /// Whether there is anything to sort.
    pub fn sorts(&self) -> bool {
        self.keeps_layers || self.keeps_masks
    }

    /// The picture begins with its first sample again.
    pub fn start_over(&mut self) {
        self.first_masked = 0;
    }

    pub fn clear(&self, encoder: &mut wgpu::CommandEncoder) {
        encoder.clear_buffer(&self.artwork, 0, None);
        encoder.clear_buffer(&self.shares, 0, None);
    }
}

fn buffer(gpu: &Gpu, what: &'static str, bytes: u64) -> Result<wgpu::Buffer, Error> {
    if bytes > gpu.largest_buffer() {
        return Err(Error::OutOfMemory { what });
    }
    gpu.checked(what, || storage(gpu, what, bytes))
}

/// The serials of some things, the smallest first. Never empty: a zero stands for nothing.
/// Matches `wanted` in `mask.wgsl`.
pub(crate) fn serials_of(things: &[Seen]) -> Vec<u32> {
    let mut serials: Vec<u32> = things.iter().map(|thing| thing.name().serial).collect();
    if serials.is_empty() {
        serials.push(0);
    }
    serials.sort_unstable();
    serials
}

/// How much of a pixel the things with these serials cover. `None`: no sample has counted.
pub(super) fn covered_by(serials: &[u32], shares: &[Share]) -> Option<f32> {
    let is_wanted = |serial: u32| serial != 0 && serials.binary_search(&serial).is_ok();
    let wanted = shares.iter().filter(|share| is_wanted(share.serial));
    let wanted: u32 = wanted.map(|share| share.samples).sum();
    let all: u32 = shares.iter().map(|share| share.samples).sum();
    (all > 0).then(|| wanted as f32 / all as f32)
}
