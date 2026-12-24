// Paints the picture so far over a texture of the caller.

// The sum of all samples, and how many there are.
@group(0) @binding(0) var<storage, read> film: array<vec4f>;
@group(0) @binding(1) var<uniform> size: vec2u;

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

// Blends the four closest pixels, for a texture that is larger than the picture.
@fragment
fn paint(corner: Corner) -> @location(0) vec4f {
    var place = corner.place - 0.5;
    // Rounding must not mix in a neighbor when both have the same size.
    let nearest = round(place);
    place = select(place, nearest, abs(place - nearest) < vec2f(1e-3));
    let first = floor(place);
    let part = place - first;
    var sum = vec4f(0.0);
    for (var i = 0u; i < 4u; i++) {
        let step = vec2f(f32(i & 1u), f32(i >> 1u));
        let weights = mix(1.0 - part, part, step);
        sum += weights.x * weights.y * color_at(vec2i(first + step));
    }
    if sum.w == 0.0 {
        return vec4f(0.0);
    }
    return vec4f(sum.rgb / sum.w, 1.0);
}

// Zero where nothing is drawn yet.
fn color_at(place: vec2i) -> vec4f {
    let inside = clamp(place, vec2i(0), vec2i(size) - 1);
    let sum = film[u32(inside.y) * size.x + u32(inside.x)];
    if sum.w == 0.0 {
        return vec4f(0.0);
    }
    return vec4f(sum.rgb / sum.w, 1.0);
}
