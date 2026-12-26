use std::ptr::NonNull;

use objc2::rc::Retained;
use objc2_metal::MTLComputeCommandEncoder;

use super::levels;
use super::stage::Stage;
use crate::Error;
use crate::metal;

/// Spreads the light a little before the scaler gets to see it.
///
/// The scaler thinks of colors as a screen shows them. There, a lot of light in a few pixels is
/// worth less than the same light in all of them, so it swallows some of what is noisy. It also
/// keeps old light for too long where noise hides that the light has changed.
///
/// Only light is spread, and only over the same surface. The colors, edges and mirrors of the
/// scene stay as sharp as they are.
pub(super) struct Calm {
    lift: Retained<metal::Program>,
    judge: Retained<metal::Program>,
    spread: Retained<metal::Program>,
    lay: Retained<metal::Program>,
}

/// How far apart the pixels are that come together, one time after the other.
const STEPS: [i32; 3] = [1, 2, 4];

const SOURCE: &str = "
// Light that is not to be spread, in the place of how strong its noise is.
constant float STAYS = -1;

// How bright a pixel may be all by itself, as the sum of its three colors: about 70 times as
// bright as the middle of the picture. More nearly always comes from a path that has found a lamp
// by chance, and spread it would be a spot that comes and goes. It is lost.
constant float BRIGHTEST = 30;

float sum_of(float3 color) {
    return color.r + color.g + color.b;
}

// What a surface makes of light, whatever way it sends it on. Never black, to divide by it.
float3 color_of(float3 even, float3 mirror) {
    return max(even + mirror, 0.02f);
}

// Takes away the color of what the light fell on. Also puts the roughness behind the normals,
// where nobody looks: then `spread` only has to read both once.
kernel void lift(
    texture2d<float> color [[texture(0)]],
    texture2d<float> surface [[texture(1)]],
    texture2d<float> mirror [[texture(2)]],
    texture2d<float, access::read_write> normal [[texture(3)]],
    texture2d<float> roughness [[texture(4)]],
    texture2d<float, access::write> light [[texture(8)]],
    device const Levels& levels [[buffer(1)]],
    uint2 at [[thread_position_in_grid]]
) {
    normal.write(float4(normal.read(at).xyz, roughness.read(at).r), at);
    float3 all = color_of(surface.read(at).rgb, mirror.read(at).rgb);
    light.write(float4(clamp(color.read(at).rgb * levels.scale / all, 0, MOST), 0), at);
}

// Finds out how strong the noise is, from the second least difference between a pixel and the
// eight around it. Without noise, two of them have the same light, even at an edge of a shadow
// or on a thin line.
kernel void judge(
    texture2d<float> normal [[texture(3)]],
    texture2d<float> from [[texture(7)]],
    texture2d<float, access::write> to [[texture(8)]],
    device const Levels& levels [[buffer(1)]],
    uint2 at [[thread_position_in_grid]]
) {
    // The sky and lamps have no normal.
    if (length_squared(normal.read(at).xyz) < 0.25) {
        to.write(float4(from.read(at).rgb, STAYS), at);
        return;
    }
    float3 light = from.read(at).rgb;
    int2 end = int2(from.get_width(), from.get_height());
    float2 least = MOST;
    for (int y = -1; y <= 1; y++) {
        for (int x = -1; x <= 1; x++) {
            int2 there = int2(at) + int2(x, y);
            if ((x == 0 && y == 0) || any(there < 0) || any(there >= end)) {
                continue;
            }
            float off = abs(sum_of(light) - sum_of(from.read(uint2(there)).rgb));
            least = off < least.x ? float2(off, least.x) : float2(least.x, min(least.y, off));
        }
    }
    // What two others have as well is not there by chance.
    float all = sum_of(light);
    float lost = all - min(all, max(BRIGHTEST / levels.exposure, all - least.y));
    light *= all > 0 ? 1 - lost / all : 0;
    // For the usual kind of noise, that is its standard deviation.
    to.write(float4(light, min(2.5f * (least.y - lost), MOST)), at);
}

// The mean of 25 pixels, as far as they show the same surface in the same light.
kernel void spread(
    texture2d<float> normal [[texture(3)]],
    texture2d<float> depth [[texture(5)]],
    texture2d<float> from [[texture(7)]],
    texture2d<float, access::write> to [[texture(8)]],
    constant int& step [[buffer(2)]],
    uint2 at [[thread_position_in_grid]]
) {
    float4 here = from.read(at);
    if (here.a == STAYS) {
        to.write(here, at);
        return;
    }
    int2 end = int2(from.get_width(), from.get_height());
    float4 facing = normal.read(at);
    facing.xyz = normalize(facing.xyz);
    float far = depth.read(at).r;
    // How much farther away the surface is one pixel further. At an edge, only one side is right.
    float2 slope = 0;
    for (int axis = 0; axis < 2; axis++) {
        int2 next = axis == 0 ? int2(1, 0) : int2(0, 1);
        float2 sides = 1e30;
        if (int2(at)[axis] + 1 < end[axis]) {
            sides.x = depth.read(uint2(int2(at) + next)).r - far;
        }
        if (at[axis] > 0) {
            sides.y = far - depth.read(uint2(int2(at) - next)).r;
        }
        slope[axis] = abs(sides.x) < abs(sides.y) ? sides.x : sides.y;
    }
    float3 sum = 0;
    float weights = 0;
    float noise = 0;
    for (int y = -2; y <= 2; y++) {
        for (int x = -2; x <= 2; x++) {
            int2 way = int2(x, y) * step;
            int2 there = int2(at) + way;
            if (any(there < 0) || any(there >= end)) {
                continue;
            }
            float4 other = from.read(uint2(there));
            if (other.a == STAYS) {
                continue;
            }
            float behind = abs(depth.read(uint2(there)).r - far - dot(slope, float2(way)));
            float bend = 0.01 * abs(far) + 0.5 * dot(abs(slope), abs(float2(way)));
            // Twice as much as the noise explains is still likely.
            float off = sum_of(here.rgb) - sum_of(other.rgb);
            float likely = 4 * (here.a * here.a + other.a * other.a);
            float4 other_facing = normal.read(uint2(there));
            float turned = 1 - saturate(dot(facing.xyz, other_facing.xyz));
            float rougher = abs(facing.w - other_facing.w);
            float weight = exp(-0.45 * (x * x + y * y) - 32 * turned - 8 * rougher
                - behind / max(bend, 1e-9f) - off * off / max(likely, 1e-9f));
            sum += other.rgb * weight;
            noise += other.a * other.a * weight * weight;
            weights += weight;
        }
    }
    to.write(weights > 0 ? float4(sum, sqrt(noise)) / weights : here, at);
}

// Gives the light its color back, and squeezes it for the scaler.
kernel void lay(
    texture2d<float, access::write> color [[texture(0)]],
    texture2d<float> surface [[texture(1)]],
    texture2d<float> mirror [[texture(2)]],
    texture2d<float> light [[texture(7)]],
    uint2 at [[thread_position_in_grid]]
) {
    float3 all = color_of(surface.read(at).rgb, mirror.read(at).rgb);
    color.write(float4(squeezed(light.read(at).rgb * all), 1), at);
}
";

impl Calm {
    pub fn new(device: &metal::Device) -> Result<Self, Error> {
        let source = [levels::SOURCE, SOURCE].concat();
        let program = metal::compile(device, &source)?;
        Ok(Self {
            lift: program("lift")?,
            judge: program("judge")?,
            spread: program("spread")?,
            lay: program("lay")?,
        })
    }

    /// Multiplies the light with the scale, and spreads it. The layers and the levels have to be
    /// at their places.
    pub fn work(&self, pass: &metal::Pass, stage: &Stage) {
        let painted = stage.from.map(|side| side as usize);
        let [mut last, mut next] = [&stage.light[0], &stage.light[1]];
        let mut run = |program| {
            // SAFETY: these are the textures that the programs name.
            unsafe {
                pass.setTexture_atIndex(Some(last), 7);
                pass.setTexture_atIndex(Some(next), 8);
            }
            metal::dispatch(pass, program, painted);
            (last, next) = (next, last);
        };
        run(&self.lift);
        run(&self.judge);
        for step in STEPS {
            // SAFETY: the program wants a number at this place, and it is copied.
            unsafe { pass.setBytes_length_atIndex(NonNull::from(&step).cast(), 4, 2) };
            run(&self.spread);
        }
        run(&self.lay);
    }
}
