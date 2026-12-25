use std::ptr::NonNull;

use objc2::rc::Retained;
use objc2_metal::{
    MTLBuffer, MTLClearColor, MTLCommandBuffer, MTLCommandEncoder, MTLComputeCommandEncoder,
    MTLLoadAction, MTLRenderPassDescriptor, MTLStoreAction,
};

use super::Frame;
use super::stage::Stage;
use crate::Error;
use crate::metal::{self, Memory};

/// What happens to the pictures before and after Apple's scaler.
///
/// It makes some light disappear, most where there is much noise and where the picture is
/// bright. If the picture is dark, it becomes too bright instead, because the numbers in between
/// are coarse. So the light is brought to the brightness where both errors are small.
///
/// The scale stays what it is as long as the scaler remembers pictures, because each change
/// can be seen for a while. When the light has changed so much that the scale does not fit any
/// more, the pictures start afresh.
pub(super) struct Programs {
    look: Retained<metal::Program>,
    decide: Retained<metal::Program>,
    prepare: Retained<metal::Program>,
    finish: Retained<metal::Program>,
}

/// Every pixel is marked with this before the caller paints. No layer has such numbers, and all
/// formats can hold it.
const MARK: f64 = -54336.0;

/// What the card finds out about a picture.
#[derive(Debug, Default, Clone, Copy)]
#[repr(C)]
pub(super) struct Found {
    light: f32,
    roots: f32,
    shares: f32,
    lit: f32,
    is_left: u32,
    is_off: u32,
}

impl Found {
    /// Memory for it, with nothing found yet. The commands themselves say whether they ended
    /// well.
    pub fn memory(device: &metal::Device) -> Result<Memory, Error> {
        let memory = Memory::new(device, size_of::<Self>(), "a few numbers")?;
        let nothing = Self::default();
        // SAFETY: the memory is large enough, and nobody else knows it yet.
        unsafe { memory.contents().cast::<Self>().write(nothing) };
        Ok(memory)
    }
}

const SOURCE: &str = "
#include <metal_stdlib>
using namespace metal;

constant float MARK = -54336;

// The mean brightness that the scaler gets to see. Up to half of it and up to twice as much
// make little difference.
constant float TARGET = 0.008;

// The scaler adds this to everything, so that nothing is black.
constant float BLACK = 1.0 / 32768;

struct Found {
    atomic_float light;
    atomic_float roots;
    atomic_float shares;
    atomic_float lit;
    atomic_uint is_left;
    uint is_off;
};

bool is_finite(float3 light) {
    // Not `isfinite`, which a compiler that likes to be fast takes out.
    return all((as_type<uint3>(light) & 0x7f800000) != 0x7f800000);
}

// Looks for marks, and measures how bright the picture is.
kernel void look(
    texture2d<float, access::read_write> color [[texture(0)]],
    texture2d<float> surface [[texture(1)]],
    texture2d<float> mirror [[texture(2)]],
    texture2d<float> normal [[texture(3)]],
    texture2d<float> roughness [[texture(4)]],
    texture2d<float> depth [[texture(5)]],
    texture2d<float> motion [[texture(6)]],
    device Found& found [[buffer(0)]],
    uint2 at [[thread_position_in_grid]]
) {
    float4 pixel = color.read(at);
    if (all(pixel == MARK) || all(surface.read(at) == MARK) || all(mirror.read(at) == MARK)
        || all(normal.read(at) == MARK) || roughness.read(at).r == MARK
        || depth.read(at).r == MARK || all(motion.read(at).rg == MARK)) {
        atomic_store_explicit(&found.is_left, 1, memory_order_relaxed);
    }
    if (!is_finite(pixel.rgb)) {
        pixel.rgb = 0;
        color.write(pixel, at);
    }
    // A single pixel is either too bright or black. Some of them together are not.
    float light = max(dot(pixel.rgb, float3(0.2126, 0.7152, 0.0722)), 0.0f);
    float most = simd_max(light);
    float part = most > 0 ? light / most : 0;
    float parts = simd_sum(part), squares = simd_sum(part * part), pixels = simd_sum(1.0f);
    if (simd_is_first() && most > 0) {
        float mean = most * parts / pixels;
        atomic_fetch_add_explicit(&found.light, mean, memory_order_relaxed);
        atomic_fetch_add_explicit(&found.roots, sqrt(mean), memory_order_relaxed);
        // How many of the pixels have the light: from all of them, 1, to a single one.
        float share = parts * parts / (squares * pixels);
        atomic_fetch_add_explicit(&found.shares, share, memory_order_relaxed);
        atomic_fetch_add_explicit(&found.lit, 1, memory_order_relaxed);
    }
}

// Decides about the scale when the pictures start afresh, or whether it still fits.
kernel void decide(
    device Found& found [[buffer(0)]],
    device float& scale [[buffer(1)]],
    constant uint& is_fresh [[buffer(2)]]
) {
    float lit = max(atomic_load_explicit(&found.lit, memory_order_relaxed), 1.0f);
    float mean = atomic_load_explicit(&found.light, memory_order_relaxed) / lit;
    float root = atomic_load_explicit(&found.roots, memory_order_relaxed) / lit;
    // The sun would pull the mean far away from everything else.
    float brightness = min(mean, 2 * root * root);
    // The scaler swallows light from single pixels that are much brighter than all others. Where
    // few pixels have all the light, it does so less when everything is darker.
    float share = atomic_load_explicit(&found.shares, memory_order_relaxed) / lit;
    float target = TARGET * clamp(4 * share * share, 0.25f, 1.0f);
    if (is_fresh) {
        // In steps, because the last digits of the sums are different each time.
        scale = brightness > 0 ? exp2(round(log2(target / brightness) * 4) / 4) : 1;
    }
    float now = brightness * scale;
    found.is_off = now < target / 3 || now > target * 3;
}

// Changes what the caller has painted into what the scaler wants.
kernel void prepare(
    texture2d<float, access::read_write> color [[texture(0)]],
    texture2d<float, access::read_write> depth [[texture(5)]],
    device const float& scale [[buffer(1)]],
    uint2 at [[thread_position_in_grid]]
) {
    color.write(max(color.read(at) * scale, 0), at);
    // It only wants to know what is in front of what, with larger numbers in front. A camera
    // whose rays are parallel can also see what is behind it.
    float far = depth.read(at).r;
    depth.write(far < 0 ? 1 - 0.5 / (1 - far) : 0.5 / (1 + far), at);
}

// Brings the light back. If something was missing, the picture before stays.
kernel void finish(
    texture2d<float> from [[texture(0)]],
    texture2d<float, access::write> to [[texture(1)]],
    device Found& found [[buffer(0)]],
    device const float& scale [[buffer(1)]],
    uint2 at [[thread_position_in_grid]]
) {
    if (atomic_load_explicit(&found.is_left, memory_order_relaxed) == 0) {
        to.write(float4(max(from.read(at).rgb - BLACK, 0) / scale, 1), at);
    }
}
";

impl Programs {
    pub fn new(device: &metal::Device) -> Result<Self, Error> {
        let program = metal::compile(device, SOURCE)?;
        Ok(Self {
            look: program("look")?,
            decide: program("decide")?,
            prepare: program("prepare")?,
            finish: program("finish")?,
        })
    }

    /// Marks every pixel of every layer.
    pub fn mark(commands: &metal::Commands, stage: &Stage) {
        fill(commands, stage, MARK);
    }

    /// Paints every layer black.
    pub fn clear(commands: &metal::Commands, stage: &Stage) {
        fill(commands, stage, 0.0);
    }

    /// Records everything that happens after the caller has painted.
    pub fn work(
        &self,
        commands: &metal::Commands,
        stage: &Stage,
        found: &Memory,
        frame: &Frame,
        is_fresh: bool,
    ) {
        let painted = stage.from.map(|side| side as usize);
        let is_fresh_too = u32::from(is_fresh);
        if let Some(pass) = commands.computeCommandEncoder() {
            // SAFETY: these are the textures and numbers that the programs name.
            unsafe {
                for (index, layer) in stage.layers.iter().enumerate() {
                    pass.setTexture_atIndex(Some(&layer.raw), index);
                }
                pass.setBuffer_offset_atIndex(Some(found), 0, 0);
                pass.setBuffer_offset_atIndex(Some(&stage.scale), 0, 1);
                pass.setBytes_length_atIndex(NonNull::from(&is_fresh_too).cast(), 4, 2);
            }
            // One after the other, as Metal does it unless it is told otherwise.
            metal::dispatch(&pass, &self.look, painted);
            metal::dispatch(&pass, &self.decide, [1, 1]);
            metal::dispatch(&pass, &self.prepare, painted);
            pass.endEncoding();
        }
        stage.scaler.work(commands, frame, is_fresh);
        if let Some(pass) = commands.computeCommandEncoder() {
            // SAFETY: as above.
            unsafe {
                pass.setTexture_atIndex(Some(&stage.scaled), 0);
                pass.setTexture_atIndex(Some(&stage.finished), 1);
                pass.setBuffer_offset_atIndex(Some(found), 0, 0);
                pass.setBuffer_offset_atIndex(Some(&stage.scale), 0, 1);
            }
            metal::dispatch(&pass, &self.finish, stage.to.map(|side| side as usize));
            pass.endEncoding();
        }
    }
}

fn fill(commands: &metal::Commands, stage: &Stage, number: f64) {
    let pass = MTLRenderPassDescriptor::new();
    for (index, layer) in stage.layers.iter().enumerate() {
        // SAFETY: a pass has room for eight.
        let target = unsafe { pass.colorAttachments().objectAtIndexedSubscript(index) };
        target.setTexture(Some(&layer.raw));
        target.setLoadAction(MTLLoadAction::Clear);
        target.setStoreAction(MTLStoreAction::Store);
        target.setClearColor(MTLClearColor {
            red: number,
            green: number,
            blue: number,
            alpha: number,
        });
    }
    if let Some(pass) = commands.renderCommandEncoderWithDescriptor(&pass) {
        pass.endEncoding();
    }
}

/// Whether everything was painted, and whether the light does not fit the scale any more. For
/// when the card is done.
pub(super) fn read(found: &Memory) -> Result<bool, Error> {
    // SAFETY: the memory is as large as that, and the card is not using it.
    let found = unsafe { found.contents().cast::<Found>().read_volatile() };
    if found.is_left == 0 {
        Ok(found.is_off != 0)
    } else {
        Err(Error::LostWork)
    }
}
