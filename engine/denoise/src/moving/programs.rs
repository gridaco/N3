use std::ptr::NonNull;

use objc2::rc::Retained;
use objc2_metal::{
    MTLBuffer, MTLClearColor, MTLCommandBuffer, MTLCommandEncoder, MTLComputeCommandEncoder,
    MTLLoadAction, MTLRenderPassDescriptor, MTLStoreAction,
};

use super::calm::Calm;
use super::levels;
use super::stage::Stage;
use super::{Frame, History, Settings};
use crate::Error;
use crate::metal::{self, Memory};

/// What happens to the pictures before and after Apple's scaler. See [`levels`] and [`Calm`].
pub(super) struct Programs {
    look: Retained<metal::Program>,
    decide: Retained<metal::Program>,
    calm: Calm,
    prepare: Retained<metal::Program>,
    focus: Retained<metal::Program>,
    group_lens: Retained<metal::Program>,
    overlap: Retained<metal::Program>,
    soften: Retained<metal::Program>,
    finish: Retained<metal::Program>,
}

/// Every pixel is marked with this before the caller paints. No layer has such numbers, and all
/// formats can hold it.
const MARK: f64 = -54336.0;

/// What the card finds out about a picture.
#[derive(Debug, Default, Clone, Copy)]
#[repr(C)]
pub(super) struct Found {
    roots: f32,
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
constant float MARK = -54336;

// The middle brightness that the scaler gets to see. Half of it and twice as much make little
// difference.
constant float TARGET = 0.15;

// The scaler adds this to everything, so that nothing is black.
constant float BLACK = 1.0 / 32768;

struct Found {
    atomic_float roots;
    atomic_float lit;
    atomic_uint is_left;
    uint is_off;
};

// Both are far from what half floats can hold. Such a picture is the last one with its scale.
constant float FARTHEST = 1000;

// Whether this is not more than so many times brighter or darker than it should be.
bool is_near(float brightness, float times) {
    return brightness >= TARGET / times && brightness <= TARGET * times;
}

// The last digits of the sums are different each time.
float in_steps(float number) {
    return exp2(round(log2(number) * 4) / 4);
}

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
    float parts = simd_sum(part), pixels = simd_sum(1.0f);
    if (simd_is_first() && most > 0) {
        float mean = most * parts / pixels;
        atomic_fetch_add_explicit(&found.roots, sqrt(mean), memory_order_relaxed);
        atomic_fetch_add_explicit(&found.lit, 1, memory_order_relaxed);
    }
}

// Decides about the scale when the pictures start afresh, and otherwise whether it still fits.
kernel void decide(
    texture2d<float, access::write> exposure [[texture(9)]],
    device Found& found [[buffer(0)]],
    device Levels& levels [[buffer(1)]],
    constant uint& is_fresh [[buffer(2)]]
) {
    float lit = max(atomic_load_explicit(&found.lit, memory_order_relaxed), 1.0f);
    float root = atomic_load_explicit(&found.roots, memory_order_relaxed) / lit;
    // The sun or a lamp would pull the mean far away from everything else.
    float brightness = root * root;
    if (is_fresh) {
        levels.scale = brightness > 0 ? in_steps(TARGET / brightness) : 1;
        levels.exposure = 1;
    }
    float now = brightness * levels.scale;
    if (!is_near(now * levels.exposure, 2)) {
        levels.exposure = now > 0 ? in_steps(clamp(TARGET / now, 1 / FARTHEST, FARTHEST)) : 1;
    }
    exposure.write(float4(levels.exposure), uint2(0));
    found.is_off = !is_near(now, 4);
}

// The scaler only wants to know what is in front of what, with larger numbers in front. A camera
// whose rays are parallel can also see what is behind it.
kernel void prepare(
    texture2d<float> roughness [[texture(4)]],
    texture2d<float, access::read_write> depth [[texture(5)]],
    texture2d<float> motion [[texture(6)]],
    texture2d<float, access::write> reactive [[texture(10)]],
    constant Optics& optics [[buffer(4)]],
    uint2 at [[thread_position_in_grid]]
) {
    float far = depth.read(at).r;
    depth.write(far < 0 ? 1 - 0.5 / (1 - far) : 0.5 / (1 + far), at);

    // Motion describes the first surface. Reflected detail can move quite
    // differently. Ask for less history on moving, polished surfaces.
    float use_current = 0;
    if (optics.axes.x > 0) {
        float speed = length(motion.read(at).rg);
        float rough = roughness.read(at).r;
        use_current = smoothstep(0.f, 2.f, speed) * (1.f - smoothstep(0.f, 1.f, rough));
    }
    reactive.write(use_current, at);
}

// Brings the light back. If something was missing, the picture before stays.
kernel void finish(
    texture2d<float> from [[texture(0)]],
    texture2d<float, access::write> to [[texture(1)]],
    texture2d<float> spatial [[texture(2)]],
    texture2d<half> soft [[texture(7)]],
    device Found& found [[buffer(0)]],
    device const Levels& levels [[buffer(1)]],
    constant float2& jitter [[buffer(3)]],
    constant Optics& optics [[buffer(4)]],
    uint2 at [[thread_position_in_grid]]
) {
    if (atomic_load_explicit(&found.is_left, memory_order_relaxed) == 0) {
        float3 light = unsqueezed(max(from.read(at).rgb - BLACK, 0));
        // Only the scaler has already undone the subpixel shift. Keep some
        // current light so a newly visible highlight need not wait for it.
        float2 uv = (float2(at) + 0.5f) / float2(to.get_width(), to.get_height());
        uv -= jitter / float2(spatial.get_width(), spatial.get_height());
        constexpr sampler linear(filter::linear, address::clamp_to_edge);
        // Interpolate in linear light. Expanding a blend of compressed
        // samples can make a small lamp lose most of its energy.
        int2 end = int2(spatial.get_width(), spatial.get_height()) - 1;
        float2 at_input = uv * float2(end + 1) - 0.5f;
        int2 first = int2(floor(at_input));
        float2 phase = fract(at_input);
        float3 current = 0;
        for (int i = 0; i < 4; i++) {
            int2 offset = int2(i & 1, i >> 1);
            uint2 p = uint2(clamp(first + offset, int2(0), end));
            float2 weight = 1.f - abs(float2(offset) - phase);
            current += weight.x * weight.y * unsqueezed(spatial.read(p).rgb);
        }
        // Even without glass a small lamp can disappear when enlarged.
        // Keep the scaler on ordinary surfaces, but trust very bright
        // light measured in the current picture in either case.
        float peak = smoothstep(2.f, 5.f, most_of(current));
        float detail = optics.axes.x > 0.f ? 0.75f : 0.f;
        light = mix(light, current, mix(detail, 1.f, peak));
        if (optics.scale > 0) {
            float4 disc = float4(soft.sample(linear, uv));
            light = mix(light, disc.rgb, disc.a);
        }
        to.write(float4(light / levels.scale, 1), at);
    }
}
";

impl Programs {
    pub fn new(device: &metal::Device) -> Result<Self, Error> {
        let source = [levels::SOURCE, SOURCE, include_str!("lens.metal")].concat();
        let program = metal::compile(device, &source)?;
        Ok(Self {
            look: program("look")?,
            decide: program("decide")?,
            calm: Calm::new(device)?,
            prepare: program("prepare")?,
            focus: program("focus")?,
            group_lens: program("group_lens")?,
            overlap: program("overlap")?,
            soften: program("soften")?,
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

    /// After the scaler, its inputs and both work textures are free again.
    /// The first work texture holds light and signed radius, the second the
    /// grouped tiles. Across an edge, use surface color for the second layer
    /// and motion for the split and coverage. Roughness holds tile reach and
    /// normals hold the result.
    fn apply_lens(&self, pass: &metal::Pass, stage: &Stage, size: [usize; 2]) {
        let groups = size.map(|side| side.div_ceil(4));
        // SAFETY: these are the formats of the kernels in lens.metal. Each pass
        // only reads completed results and writes a different texture.
        unsafe {
            pass.setTexture_atIndex(Some(&stage.layers[5].raw), 5);
            pass.setTexture_atIndex(Some(&stage.light[0]), 8);
        }
        metal::dispatch(pass, &self.focus, size);
        unsafe {
            pass.setTexture_atIndex(Some(&stage.light[0]), 7);
            pass.setTexture_atIndex(Some(&stage.light[1]), 8);
            pass.setTexture_atIndex(Some(&stage.layers[1].raw), 9);
            pass.setTexture_atIndex(Some(&stage.layers[6].raw), 10);
        }
        metal::dispatch(pass, &self.group_lens, groups);
        unsafe {
            pass.setTexture_atIndex(Some(&stage.light[1]), 6);
            pass.setTexture_atIndex(Some(&stage.layers[4].raw), 4);
        }
        metal::dispatch(pass, &self.overlap, groups);
        unsafe {
            pass.setTexture_atIndex(Some(&stage.layers[3].raw), 8);
        }
        metal::dispatch(pass, &self.soften, size);
    }

    /// Records everything that happens after the caller has painted.
    pub fn work(
        &self,
        commands: &metal::Commands,
        stage: &Stage,
        found: &Memory,
        frame: &Frame,
        history: History,
        settings: Settings,
    ) {
        let painted = stage.from.map(|side| side as usize);
        let is_fresh_too = u32::from(history.fresh);
        if let Some(pass) = commands.computeCommandEncoder() {
            // SAFETY: these are the textures and numbers that the programs name.
            unsafe {
                for (index, layer) in stage.layers.iter().enumerate() {
                    pass.setTexture_atIndex(Some(&layer.raw), index);
                }
                pass.setTexture_atIndex(Some(&stage.exposure), 9);
                pass.setTexture_atIndex(Some(&stage.reactive), 10);
                pass.setBytes_length_atIndex(
                    NonNull::from(&settings).cast(),
                    size_of::<Settings>(),
                    4,
                );
                pass.setBuffer_offset_atIndex(Some(found), 0, 0);
                pass.setBuffer_offset_atIndex(Some(&stage.levels), 0, 1);
                pass.setBytes_length_atIndex(NonNull::from(&is_fresh_too).cast(), 4, 2);
            }
            // One after the other, as Metal does it unless it is told otherwise.
            metal::dispatch(&pass, &self.look, painted);
            metal::dispatch(&pass, &self.decide, [1, 1]);
            self.calm.work(&pass, stage, settings, history);
            metal::dispatch(&pass, &self.prepare, painted);
            pass.endEncoding();
        }
        stage.scaler.work(commands, frame, history.fresh);
        if let Some(pass) = commands.computeCommandEncoder() {
            // SAFETY: as above.
            unsafe {
                pass.setTexture_atIndex(Some(&stage.scaled), 0);
                pass.setTexture_atIndex(Some(&stage.finished), 1);
                pass.setTexture_atIndex(Some(&stage.layers[0].raw), 2);
                pass.setBytes_length_atIndex(
                    NonNull::from(&frame.place_in_pixel).cast(),
                    size_of::<[f32; 2]>(),
                    3,
                );
                pass.setBytes_length_atIndex(
                    NonNull::from(&settings).cast(),
                    size_of::<Settings>(),
                    4,
                );
                pass.setBuffer_offset_atIndex(Some(found), 0, 0);
                pass.setBuffer_offset_atIndex(Some(&stage.levels), 0, 1);
            }
            if settings.scale > 0.0 {
                self.apply_lens(&pass, stage, painted);
            }
            // SAFETY: a half-float texture of the input size, read only with a lens.
            unsafe { pass.setTexture_atIndex(Some(&stage.layers[3].raw), 7) };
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
        Err(Error::NotPainted)
    }
}
