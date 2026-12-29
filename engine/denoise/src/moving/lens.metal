// The small picture is sharp. Restore the aperture in linear light after
// the scaler, without another history or a trip back to the host.
constant int TILE = 4;
// 12 tiles for the radius and two for the extent of the source and the target.
constant int REACH = 14;

kernel void focus(
    texture2d<float> color [[texture(2)]],
    texture2d<float> depth [[texture(5)]],
    texture2d<half, access::write> focused [[texture(8)]],
    constant Optics& optics [[buffer(4)]],
    uint2 at [[thread_position_in_grid]]
) {
    // prepare has reversed depth to 0.5 / (1 + z). Positive discs are nearer
    // than the focus plane. For the sky the reciprocal distance is zero.
    float twice = 2 * depth.read(at).r;
    float inverse_depth = twice / max(1.e-20f, 1 - twice);
    float radius = lens_radius(optics, inverse_depth);

    // The lens averages the current light. The final blend keeps the
    // enlarged picture where the circle covers less than a pixel.
    float3 light = unsqueezed(color.read(at).rgb);
    focused.write(half4(half3(min(light, MOST)), half(radius)), at);
}

// A large disc can cover thousands of pixels. Group their light four by four.
// A point of light and its background can share a tile but have very
// different radii. Keep two layers across such an edge. Each carries its
// share of the tile's light and the radius of the light in that layer.
struct LayerLight {
    float3 light;
    float weight;
    float radius;
    float count;
};

half4 layer_light(LayerLight layer) {
    return half4(half3(layer.light / float(TILE * TILE)), half(layer.radius / max(1.e-4f, layer.weight)));
}

kernel void group_lens(
    texture2d<half> focused [[texture(7)]],
    texture2d<half, access::write> small [[texture(8)]],
    texture2d<half, access::write> behind [[texture(9)]],
    texture2d<half, access::write> split [[texture(10)]],
    uint2 at [[thread_position_in_grid]]
) {
    uint2 end = uint2(focused.get_width(), focused.get_height()) - 1;
    half4 tile[TILE * TILE];
    float low = MAX_RADIUS, high = -MAX_RADIUS;
    for (int i = 0; i < TILE * TILE; i++) {
        uint2 corner = uint2(i % TILE, i / TILE);
        tile[i] = focused.read(min(at * TILE + corner, end));
        low = min(low, float(tile[i].a));
        high = max(high, float(tile[i].a));
    }
    half divide = half(high - low > 2.f ? (low + high) * 0.5f : low);
    LayerLight layers[2] = {};
    for (int i = 0; i < TILE * TILE; i++) {
        float4 other = float4(tile[i]);
        float weight = 1.e-4f + dot(other.rgb, float3(0.2126f, 0.7152f, 0.0722f));
        int index = tile[i].a < divide ? 1 : 0;
        layers[index].light += other.rgb;
        layers[index].radius += other.a * weight;
        layers[index].weight += weight;
        layers[index].count += 1;
    }
    small.write(layer_light(layers[0]), at);
    behind.write(layer_light(layers[1]), at);
    split.write(half4(divide, half(layers[0].count / float(TILE * TILE)), 0, 0), at);
}

// A foreground disc can reach a sharp background whose own radius is zero.
// Find the search range once per tile instead of once per pixel.
kernel void overlap(
    texture2d<half> small [[texture(6)]],
    texture2d<half, access::write> extent [[texture(4)]],
    uint2 at [[thread_position_in_grid]]
) {
    int2 end = (int2(small.get_width(), small.get_height()) - 1) / TILE;
    int cells = 0;
    for (int y = -REACH; y <= REACH; y++) {
        for (int x = -REACH; x <= REACH; x++) {
            int2 cell = clamp(int2(at) + int2(x, y), int2(0), end);
            int away = max(abs(x), abs(y));
            float radius = float(small.read(uint2(cell)).a);
            if (radius > max(float(away - 1) * TILE, 0.5f)) {
                cells = max(cells, max(away, 1));
            }
        }
    }
    extent.write(half(cells), at);
}

// For small discs the original pixels matter. Sample the circle evenly,
// rejecting light that cannot reach here or lies behind an edge in focus.
float3 small_disc(texture2d<half> focused, float2 pixel, float4 here, float2 axes) {
    constexpr sampler linear(coord::pixel, filter::linear, address::clamp_to_edge);
    float2 dir = float2(1, 0);
    float spread = here.a * here.a - 0.25f;
    uint count = min(160u, uint(12 + spread * 3.f));
    float scale = spread / count;
    float4 disc = 0;
    for (uint i = 0; i < 160; i++) {
        if (i >= count) {
            break;
        }
        float distance = sqrt((i + 0.5f) * scale);
        float4 other = float4(focused.sample(linear, pixel + axes * dir * distance));
        float weight = saturate(abs(other.a) - distance + 1.f);
        if (here.a < 0 && other.a > 0.5f * here.a) {
            weight = 0;
        }
        disc += float4(other.rgb, 1) * weight;
        dir = turn(dir);
    }
    return disc.a > 0 ? disc.rgb / disc.a : here.rgb;
}

// At the rim of a large disc, the light may be concentrated on one
// side of a tile. Resolve those samples individually.
float4 rim_light(texture2d<half> focused, uint2 cell, float2 offset,
                 float2 axes, float area, float divide, bool behind) {
    float4 part = 0;
    uint2 last = uint2(focused.get_width(), focused.get_height()) - 1;
    for (int i = 0; i < TILE * TILE; i++) {
        uint2 corner = uint2(i % TILE, i / TILE);
        float4 source = float4(focused.read(min(cell * TILE + corner, last)));
        float2 way = offset + float2(corner) + 0.5f - 0.5f * TILE;
        float disc = abs(source.a);
        float rim = saturate(disc - length(way / axes) + 0.5f);
        if ((source.a < divide) == behind) {
            part += float4(source.rgb, 1) * (rim / max(1.f, area * disc * disc));
        }
    }
    return part;
}

kernel void soften(
    texture2d<half> extent [[texture(4)]],
    texture2d<half> small [[texture(6)]],
    texture2d<half> focused [[texture(7)]],
    texture2d<half, access::write> soft [[texture(8)]],
    texture2d<half> behind [[texture(9)]],
    texture2d<half> split [[texture(10)]],
    constant Optics& optics [[buffer(4)]],
    uint2 at [[thread_position_in_grid]]
) {
    float4 here = float4(focused.read(at));
    float radius = abs(here.a);
    int2 center = int2(at) / TILE;
    int nearby = int(extent.read(uint2(center)).r);
    float2 pixel = float2(at) + 0.5f;
    float3 light = here.rgb;
    // Keep the scaler's full resolution where the disc is below a pixel.
    float alpha = smoothstep(0.55f, 1.5f, radius);
    if (radius > 0.55f && radius <= 7.f) {
        light = small_disc(focused, pixel, here, optics.axes);
    }
    if (radius <= 7.f && nearby == 0) {
        soft.write(half4(half3(light), half(alpha)), at);
        return;
    }

    // Each source spreads its energy over its own disc. Integrate a tile
    // across the rim, keeping nearer and farther layers apart.
    int2 end = (int2(focused.get_width(), focused.get_height()) - 1) / TILE;
    int steps = min(REACH, max(nearby, int(ceil(radius / TILE)) + 1));
    float4 same = 0, back = 0, front = 0, under = 0;
    float area = M_PI_F * optics.axes.x * optics.axes.y;
    float separation = max(2.f, 0.2f * radius);
    for (int y = -steps; y <= REACH; y++) {
        if (y > steps) {
            break;
        }
        for (int x = -steps; x <= REACH; x++) {
            if (x > steps) {
                break;
            }
            int2 cell = center + int2(x, y);
            uint2 source = uint2(clamp(cell, int2(0), end));
            float2 offset = (float2(cell) + 0.5f) * TILE - pixel;
            float distance = length(offset / optics.axes);
            float2 layers = float2(split.read(source).rg);
            int count = layers.y == 1.f ? 1 : 2;
            for (int layer = 0; layer < count; layer++) {
                float4 other = float4(layer == 0 ? small.read(source) : behind.read(source));
                float share = layer == 0 ? layers.y : 1.f - layers.y;
                float4 packet = float4(other.rgb, share);
                float r = abs(other.a);
                float covers = saturate((r - distance) / (0.7f * TILE) + 0.5f);
                float weight = r < 2.f ? 0.f : covers * float(TILE * TILE) / max(area * r * r, 1.f);
                float4 seen = packet * weight;
                if (abs(r - distance) < 3.f && r > 3.f) {
                    seen = rim_light(focused, source, offset, optics.axes, area, layers.x, layer != 0);
                }
                if (other.a > here.a + separation) {
                    front += seen;
                } else if (other.a < here.a - separation) {
                    back += seen;
                    under += packet * saturate((radius - distance) / TILE + 0.5f);
                } else {
                    same += seen;
                }
            }
        }
    }
    if (radius > 7.f) {
        if (same.a > 0.f) {
            light = same.rgb / same.a;
        }
        if (back.a > 0.05f) {
            light = mix(back.rgb / back.a, light, saturate(same.a));
        } else if (here.a > 0.f && under.a > 0.05f) {
            // The part behind a foreground edge is hidden from a pinhole.
            // Borrow the background immediately beside it.
            light = mix(under.rgb / under.a, light, saturate(same.a));
        }
    }
    if (front.a > 0.f) {
        float cover = saturate(front.a);
        // The enlarged image still has light from beside the unblurred
        // silhouette. A second blend with that image would count it twice.
        light = mix(light, front.rgb / front.a, cover);
        alpha = 1.f;
    }
    soft.write(half4(half3(min(light, MOST)), half(alpha)), at);
}
