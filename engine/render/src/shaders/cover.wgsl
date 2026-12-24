// Covers a texture of the caller with a picture of any size.

@group(0) @binding(0) var<uniform> size: vec2u;

struct Corner {
    @builtin(position) position: vec4f,
    // In pixels of the picture.
    @location(0) place: vec2f,
}

// One triangle, so large that it covers everything.
@vertex
fn cover(@builtin(vertex_index) index: u32) -> Corner {
    let share = 2.0 * vec2f(f32(index & 1u), f32(index >> 1u));
    return Corner(vec4f(2.0 * share.x - 1.0, 1.0 - 2.0 * share.y, 0.0, 1.0), share * vec2f(size));
}

// The pixel of the picture at a place. Beyond the edge, the last one.
fn pixel_at(place: vec2f) -> u32 {
    let inside = clamp(vec2i(floor(place)), vec2i(0), vec2i(size) - 1);
    return u32(inside.y) * size.x + u32(inside.x);
}
