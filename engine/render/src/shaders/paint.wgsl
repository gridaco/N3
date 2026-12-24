// Paints the picture so far over a texture of the caller.

// The sum of all samples, and how many there are.
@group(0) @binding(2) var<storage, read> film: array<vec4f>;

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
        sum += weights.x * weights.y * color_at(first + step);
    }
    if sum.w == 0.0 {
        return vec4f(0.0);
    }
    return vec4f(sum.rgb / sum.w, 1.0);
}

// Zero where all samples went wrong.
fn color_at(place: vec2f) -> vec4f {
    let sum = film[pixel_at(place)];
    if sum.w == 0.0 {
        return vec4f(0.0);
    }
    return vec4f(sum.rgb / sum.w, 1.0);
}
