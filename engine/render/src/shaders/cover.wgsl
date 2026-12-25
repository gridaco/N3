// Covers a texture of the caller with a picture of any size.

@group(0) @binding(0) var<uniform> size: vec2u;

// `Receipt` in `paths.wgsl` begins with it.
@group(0) @binding(1) var<storage, read> begun_cells: u32;

struct Corner {
    @builtin(position) position: vec4f,
    // In pixels of the picture.
    @location(0) place: vec2f,
}

// One triangle, so large that it covers everything. While some pixels still wait for their
// first sample, it covers nothing.
@vertex
fn cover(@builtin(vertex_index) index: u32) -> Corner {
    let tiles = (size + 31u) / 32u;
    if begun_cells < 1024u * tiles.x * tiles.y {
        return Corner(vec4f(0.0, 0.0, 0.0, 1.0), vec2f(0.0));
    }
    let share = 2.0 * vec2f(f32(index & 1u), f32(index >> 1u));
    return Corner(vec4f(2.0 * share.x - 1.0, 1.0 - 2.0 * share.y, 0.0, 1.0), share * vec2f(size));
}

// The pixel of the picture at a place. Beyond the edge, the last one.
fn pixel_at(place: vec2f) -> u32 {
    let inside = clamp(vec2i(floor(place)), vec2i(0), vec2i(size) - 1);
    return u32(inside.y) * size.x + u32(inside.x);
}

// The four pixels that are closest to a place, and how much each of them counts there.
struct Closest {
    pixels: array<u32, 4>,
    weights: array<f32, 4>,
}

// To blend them, for a texture that is larger than the picture.
fn closest_to(corner: vec2f) -> Closest {
    var place = corner - 0.5;
    // Rounding must not mix in a neighbor when both have the same size.
    let nearest = round(place);
    place = select(place, nearest, abs(place - nearest) < vec2f(1e-3));
    let first = floor(place);
    let part = place - first;
    var closest: Closest;
    for (var i = 0u; i < 4u; i++) {
        let step = vec2f(f32(i & 1u), f32(i >> 1u));
        let weights = mix(1.0 - part, part, step);
        closest.pixels[i] = pixel_at(first + step);
        closest.weights[i] = weights.x * weights.y;
    }
    return closest;
}
