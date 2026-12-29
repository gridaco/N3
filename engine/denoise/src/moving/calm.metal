// Noisy light is in linear RGB. Negative noise means a directly visible
// light or sky, which does not need its neighbors to explain it.
constant float STAYS = -1.f;
constant float POLISHED = 0.175f;

float sum_of(float3 color) {
    return color.r + color.g + color.b;
}

// The two surface colors together, never black, so one can divide by them.
float3 color_of(float3 even, float3 mirror) {
    return max(even + mirror, 0.02f);
}

// Where a window reflected the ray, estimate only the missing guide. Keep
// the reflected light. Prefer a pair on opposite sides showing the same
// color. It can continue a thin stripe between them.
float3 behind(
    texture2d<float> surface, texture2d<float> mirror, texture2d<float> normal,
    texture2d<float> roughness, uint2 at, int2 end, float3 facing, float3 here
) {
    float3 total = 0;
    float weights = 0;
    float3 across = 0;
    float pairs = 0;
    for (int i = 0; i < 4; i++) {
        int2 offset = int2(i % 3, i / 3) - 1;
        float3 colors[2];
        float pair = 1;
        for (int j = 0; j < 2; j++) {
            uint2 p = uint2(clamp(int2(at) + (2 * j - 1) * offset, int2(0), end));
            float4 face = surface.read(p);
            float3 color = color_of(face.rgb, mirror.read(p).rgb);
            colors[j] = color;
            float agreement = saturate(36.f * (dot(facing, normal.read(p).xyz) - 0.97222f));
            float weight = face.a < 0 || roughness.read(p).r > POLISHED ? 0.f : agreement;
            pair *= weight;
            total += weight * color;
            weights += weight;
        }
        float weight = pair * exp(-50.f * length_squared(colors[0] - colors[1]));
        across += weight * (colors[0] + colors[1]) * 0.5f;
        pairs += weight;
    }
    if (pairs > 0.2f) {
        return across / pairs;
    }
    return weights > 0.05f ? total / weights : here;
}

// Even when the front is in focus, detail far behind it moves across the
// aperture. The difference in inverse depths is (1 - front/total) / front.
// Soften the guide across part of this disc, leaving the silhouette alone.
kernel void polish(
    texture2d<float> surface [[texture(1)]],
    texture2d<float> mirror [[texture(2)]],
    texture2d<float> normal [[texture(3)]],
    texture2d<float> roughness [[texture(4)]],
    texture2d<float> depth [[texture(5)]],
    texture2d<float, access::write> guide [[texture(8)]],
    constant Optics& optics [[buffer(4)]],
    uint2 at [[thread_position_in_grid]]
) {
    float3 facing = normal.read(at).xyz;
    if (roughness.read(at).r > POLISHED || length_squared(facing) < 0.25f) {
        guide.write(float4(0), at);
        return;
    }
    int2 end = int2(guide.get_width(), guide.get_height()) - 1;
    float4 face = surface.read(at);
    float4 reflection = mirror.read(at);
    float3 result = color_of(face.rgb, reflection.rgb);
    if (face.a < 0) {
        result = behind(surface, mirror, normal, roughness, at, end, facing, result);
    }
    float z = depth.read(at).r;
    float radius = min(16.f, 0.6f * optics.scale * (1.f - reflection.a) / max(z, 1.e-7f));
    if (radius > 1.f) {
        float3 sum = 0;
        float weights = 0;
        float2 dir = float2(1, 0);
        for (int i = 0; i < 56; i++) {
            float2 offset = dir * radius * sqrt((i + 0.5f) / 56.f);
            dir = turn(dir);
            uint2 p = uint2(clamp(int2(at) + int2(round(offset)), int2(0), end));
            float4 other = mirror.read(p);
            if (other.a >= 1.f) {
                continue;
            }
            float distance = other.a - reflection.a;
            float bend = 1.f - saturate(dot(normal.read(p).xyz, facing));
            float weight = exp(-48.f * bend - 24.f * distance * distance);
            sum += color_of(surface.read(p).rgb, other.rgb) * weight;
            weights += weight;
        }
        if (weights > 0.f) {
            result = mix(result, sum / weights, smoothstep(1.f, 4.f, radius));
        }
    }
    guide.write(float4(result, 1.f + reflection.a), at);
}

// Divide out the color on diffuse surfaces. For the fit through glass we
// want the light itself, before any compression. Set aside the strength of
// known highlights in their own pixels, in proportion to the light there.
// Keep roughness with the normals so spread reads them together.
kernel void lift(
    texture2d<float, access::read_write> color [[texture(0)]],
    texture2d<float, access::read_write> surface [[texture(1)]],
    texture2d<float, access::read_write> mirror [[texture(2)]],
    texture2d<float, access::read_write> normal [[texture(3)]],
    texture2d<float> roughness [[texture(4)]],
    texture2d<float> guide [[texture(7)]],
    constant Optics& optics [[buffer(4)]],
    texture2d<float, access::write> light [[texture(8)]],
    device const Levels& levels [[buffer(1)]],
    uint2 at [[thread_position_in_grid]]
) {
    normal.write(float4(normal.read(at).xyz, roughness.read(at).r), at);
    float4 face = surface.read(at);
    float3 raw = color.read(at).rgb;
    float3 all = color_of(face.rgb, mirror.read(at).rgb);
    float3 known = 0;
    float fraction = 0.f;
    if (optics.axes.x > 0.f) {
        float4 polished = guide.read(at);
        if (polished.a > 0.f) {
            surface.write(float4(0, 0, 0, face.a < 0 ? 0.f : 1.f), at);
            mirror.write(float4(polished.rgb, polished.a - 1.f), at);
            float peak = max(abs(face.a) - 1.f, 0.f);
            fraction = saturate(peak / max(most_of(raw), 1.e-10f));
            known = raw * fraction;
        }
        all = 1.f;
    }
    color.write(float4(known * levels.scale, fraction), at);
    light.write(float4(clamp((raw - known) * levels.scale / all, 0, MOST), 0), at);
}

// The second least difference from the eight neighbors estimates noise.
// Even on a thin line or a shadow edge two neighbors should agree.
kernel void judge(
    texture2d<float> depth [[texture(5)]],
    texture2d<float, access::read_write> excess [[texture(0)]],
    texture2d<float> surface [[texture(1)]],
    texture2d<float> normal [[texture(3)]],
    texture2d<float> from [[texture(7)]],
    texture2d<float, access::write> to [[texture(8)]],
    device const Levels& levels [[buffer(1)]],
    constant Optics& optics [[buffer(4)]],
    uint2 at [[thread_position_in_grid]]
) {
    float3 light = from.read(at).rgb;
    if (length_squared(normal.read(at).xyz) < 0.25f) {
        // Directly visible lamps and the sky have no normal.
        to.write(float4(light, STAYS), at);
        return;
    }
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
    // Keep a single lucky path from coloring a large part of the picture.
    // What two others have as well is not there by chance. Keep the excess
    // for lay, which can see whether it belongs to a larger highlight.
    float all = sum_of(light);
    float brightest = optics.scale > 0.f ? 24.f : 30.f;
    if (optics.scale > 0.f && normal.read(at).a > 0.4f) {
        // On a rough surface a rare path can carry a large part of the
        // illumination. It will spread over the aperture. Allow up to
        // another 0.05 in the sum of exposed channels per covered pixel.
        float radius = lens_radius(optics, 1.f / max(depth.read(at).r, 1.e-7f));
        float area = M_PI_F * radius * radius * optics.axes.x * optics.axes.y;
        brightest += 0.05f * area * smoothstep(0.4f, 0.7f, normal.read(at).a);
    }
    float lost = all - min(all, max(brightest / levels.exposure, all - least.y));
    if (optics.axes.x > 0.f && excess.read(at).a == 0 && lost > 0.f) {
        excess.write(float4(light * (lost / all), 0), at);
    }
    light *= all > 0 ? 1 - lost / all : 0;
    float noise = min(2.5f * (least.y - lost), MOST);
    if (optics.axes.x > 0.f && surface.read(at).a < 0.5f) {
        // The glass reflected this ray. Its guide describes the other way.
        noise = max(noise, 0.2f + sum_of(light));
    }
    to.write(float4(light, min(noise, MOST)), at);
}

// Before fitting, spread only the tip of a bright highlight on a polished
// surface seen through a lens. Different points on the aperture sample
// different directions there. Never move it across a silhouette.
float4 highlight(
    texture2d<float> from, texture2d<float> normal, texture2d<float> depth,
    uint2 at, float4 here
) {
    int2 end = int2(from.get_width(), from.get_height()) - 1;
    float3 facing = normal.read(at).xyz;
    float z = depth.read(at).r;
    float3 total = 0;
    float weights = 0;
    float squared = 0;
    const float peak = 5.f;
    for (int j = -4; j <= 4; j++) {
        for (int i = -4; i <= 4; i++) {
            uint2 p = uint2(clamp(int2(at) + int2(i, j), int2(0), end));
            float4 other = from.read(p);
            if (other.a == STAYS) {
                continue;
            }
            float bend = 1.f - saturate(dot(facing, normal.read(p).xyz));
            float gap = abs(depth.read(p).r - z) / max(1.e-5f, z);
            float weight = exp(-200.f * bend - 40.f * gap - (i * i + j * j) / 16.f);
            float3 tip = other.rgb * saturate(1.f - peak / max(most_of(other.rgb), peak));
            total += weight * tip;
            weights += weight;
            squared += weight * weight * dot(tip, tip);
        }
    }
    float left = peak / max(most_of(here.rgb), peak);
    return weights > 0.f ? here * left + float4(total, 0.4f * sqrt(squared)) / weights : here;
}

// Combine observations before spreading them. Keep a short history in the
// coordinates of the small input. Reject disocclusions and changed colors
// before interpolation, so one old bright sample cannot leak across an edge.
kernel void accumulate(
    texture2d<float> surface [[texture(1)]],
    texture2d<float> mirror [[texture(2)]],
    texture2d<float> normal [[texture(3)]],
    texture2d<float> depth [[texture(5)]],
    texture2d<float> motion [[texture(6)]],
    texture2d<float> from [[texture(7)]],
    texture2d<float, access::write> to [[texture(8)]],
    texture2d<float> past [[texture(11)]],
    texture2d<float> previous [[texture(12)]],
    texture2d<float, access::write> save [[texture(13)]],
    texture2d<float, access::write> appearance [[texture(14)]],
    constant float4& change [[buffer(5)]],
    constant Optics& optics [[buffer(4)]],
    uint2 at [[thread_position_in_grid]]
) {
    float4 here = from.read(at);
    float z = log2(max(depth.read(at).r, 1.e-25f));
    float3 albedo = color_of(surface.read(at).rgb, mirror.read(at).rgb);
    if (optics.scale > 0.f && here.a >= 0.f && normal.read(at).a < POLISHED) {
        here = highlight(from, normal, depth, at, here);
    }
    float4 value = here;
    if (change.z == 0 && here.a >= 0.f) {
        float2 moved = motion.read(at).xy;
        float2 uv = float2(at) + moved + change.xy;
        int2 low = int2(floor(uv));
        float2 phase = fract(uv);
        float4 sum = 0;
        float weights = 0;
        int2 end = int2(from.get_width(), from.get_height());
        for (int j = 0; j < 4; j++) {
            int2 off = int2(j & 1, j >> 1);
            int2 loc = low + off;
            if (any(loc < 0) || any(loc >= end)) {
                continue;
            }
            uint2 p = uint2(loc);
            float4 earlier = previous.read(p);
            float4 old = past.read(p);
            if (old.a < 0.f) {
                continue;
            }
            float2 bilinear = 1.f - abs(float2(off) - phase);
            float3 contrast = (earlier.xyz - albedo) / (earlier.xyz + albedo);
            float gap = earlier.a - z;
            float weight = bilinear.x * bilinear.y * exp(-160.00f * gap * gap - 12.00f * dot(contrast, contrast));
            float3 ratio = clamp((albedo + 0.005f) / (earlier.xyz + 0.005f), 0.5f, 2.f);
            sum += weight * float4(old.rgb * ratio, old.a);
            weights += weight;
        }
        if (weights > 0.1f) {
            float4 other = sum / weights;
            float confidence = smoothstep(0.1f, 0.67f, weights);
            float amount = 0.5f;
            if (optics.scale > 0.f) {
                float rough = normal.read(at).a;
                float close = rough < POLISHED ? mirror.read(at).a : rough;
                // A rough, out-of-focus surface tolerates more averaging.
                // An image beyond a polished front can change abruptly.
                amount = mix(0.3f, 0.8f, smoothstep(0.5f, 0.75f, close));
            }
            float factor = amount * confidence;
            value.rgb = mix(here.rgb, other.rgb, factor);
            value.a = length(float2(here.a * (1.f - factor), other.a * factor));
        }
    }
    to.write(value, at);
    // Use less of the old light again on the next frame. The scaler has
    // its own history, and we do not know the motion beyond a reflection.
    save.write(mix(here, value, 0.75f), at);
    appearance.write(float4(albedo, z), at);
}

// Through glass, a bright reflection is added to the color behind it. Dividing
// the whole pixel by that color gives a halo on either side of a dark stripe.
// Fit light = offset + slope * color locally, independently in each channel.
struct Fit {
    float3 color;
    float3 color_squared;
    float3 light_squared;
    float3 product;
    float weight_squared;
};

float4 fitted(Fit fit, float3 target, float3 mean, float weights, float noise, int step, bool lens) {
    float3 color = fit.color / weights;
    float3 variance = max(0.f, fit.color_squared / weights - color * color);
    float3 covariance = fit.product / weights - color * mean;
    // With little variation, fall back to ordinary division by the surface
    // color. Keep this small prior relative to the local color squared.
    float3 prior = mean / color;
    float3 k = (lens ? 0.012f : 0.02f) * color * color;
    float3 slope = clamp((covariance + k * prior) / (variance + k), (lens ? -prior : float3(0)), 1.5f * prior);
    float3 light = mean + (target - color) * slope;

    // Only the variation the fit did not explain is noise. Beyond the first
    // step neighboring estimates share samples and are no longer independent.
    float3 residual = fit.light_squared / weights - mean * mean
                    - 2 * slope * covariance + slope * slope * variance;
    float local = sum_of(sqrt(max(0.f, residual))) * sqrt(fit.weight_squared) / weights;
    float carried = sqrt(noise) / weights;
    float scale = lens ? 1.28f : 1.4f;
    float estimate = step == 1 ? local : max(scale * carried, 0.25f * local);
    return float4(clamp(light, 0, MOST), min(estimate, MOST));
}

// The mean of nearby pixels, as far as they show the same surface in the
// same light. In optical mode take nine samples at each of more scales.
// Keep the ordinary five by five filter on diffuse pictures.
kernel void spread(
    texture2d<float> surface [[texture(1)]],
    texture2d<float> mirror [[texture(2)]],
    constant Optics& optics [[buffer(4)]],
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
    bool through = optics.axes.x > 0.f;
    float3 target = through ? color_of(surface.read(at).rgb, mirror.read(at).rgb) : float3(0);
    bool lens = optics.scale > 0.f;
    Fit fit = {};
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
    int radius = through ? 1 : 2;
    float falloff = through ? 0.25f : 0.45f;
    for (int y = -radius; y <= radius; y++) {
        for (int x = -radius; x <= radius; x++) {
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
            float3 base = 0;
            float angle = 32;
            if (through) {
                // A small change of normal can move a reflection a long way.
                angle = lens ? 210.f : 140.f;
                if (facing.w <= POLISHED) {
                    angle *= 2.f;
                    if (lens) {
                        angle *= mix(1.f, 0.1f, smoothstep(0.65f, 0.95f, mirror.read(at).a));
                    }
                }
                bend *= 0.5f;
                base = color_of(surface.read(uint2(there)).rgb, mirror.read(uint2(there)).rgb);
                float3 range = here.rgb + other.rgb;
                float level = sum_of(range);
                off -= 0.1f * sum_of(range * (target - base) / (target + base));
                likely = (here.a * here.a + other.a * other.a + (lens ? 0.0007f : 0.0001f) * level * level)
                    * (step == 1 ? (lens ? 6.f : 4.f) : (lens ? 14.f : 7.f));
            }
            float weight = exp(-falloff * (x * x + y * y) - angle * turned - 8 * rougher
                - behind / max(bend, 1e-9f) - off * off / max(likely, 1e-9f));
            if (through) {
                // Near samples establish the fit on both sides of a stripe.
                // At wider spacing the colors may belong to different objects
                // behind the same pane. Halve the weight at about ten percent
                // contrast in all three channels.
                if (step >= 8) {
                    float3 contrast = (target - base) / (target + base);
                    weight /= 1.f + 32.f * dot(contrast, contrast);
                }
                fit.color += base * weight;
                fit.color_squared += base * base * weight;
                fit.light_squared += other.rgb * other.rgb * weight;
                fit.product += base * other.rgb * weight;
                fit.weight_squared += weight * weight;
            }
            sum += other.rgb * weight;
            noise += other.a * other.a * weight * weight;
            weights += weight;
        }
    }
    if (through && weights > 0.f) {
        to.write(fitted(fit, target, sum / weights, weights, noise, step, lens), at);
    } else {
        to.write(weights > 0 ? float4(sum, sqrt(noise)) / weights : here, at);
    }
}

// Restore the known reflection. A second, unconfirmed peak only comes back
// if its neighbors support a bright spot. Diffuse pictures get their color
// back here. Squeeze highlights only after all fitting in linear light.
kernel void lay(
    texture2d<float, access::read_write> color [[texture(0)]],
    texture2d<float> surface [[texture(1)]],
    texture2d<float> mirror [[texture(2)]],
    texture2d<float> normal [[texture(3)]],
    texture2d<float> light [[texture(7)]],
    device const Levels& levels [[buffer(1)]],
    constant Optics& optics [[buffer(4)]],
    uint2 at [[thread_position_in_grid]]
) {
    float3 result = light.read(at).rgb;
    if (optics.axes.x > 0.f) {
        float4 peak = color.read(at);
        if (peak.a > 0.f) {
            result += peak.rgb;
            if (peak.a > 0.5f && surface.read(at).a > 0.f) {
                // We know the strength, not the hue. Where the reflection
                // dominates, prefer the measured color, which already
                // includes the light behind the window. A reflected path
                // missed that light and still needs the estimate above.
                result = mix(result, peak.rgb / peak.a, smoothstep(0.5f, 1.f, peak.a) * smoothstep(0.5f, 1.f, most_of(peak.rgb) * levels.exposure));
            }
        } else if (normal.read(at).a <= 0.4f) {
            float confidence = most_of(result) * levels.exposure;
            result += peak.rgb * smoothstep(0.25f, 0.65f, confidence);
        }
        result = min(MOST, result);
    } else {
        result *= color_of(surface.read(at).rgb, mirror.read(at).rgb);
    }
    color.write(float4(squeezed(result), 1), at);
}
