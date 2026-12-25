// Paints the picture so far over a texture of the caller.

@group(0) @binding(2) var<storage, read> film: array<Exposed>;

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
    var weight_of_all = 0.0;
    for (var i = 0u; i < 4u; i++) {
        let step = vec2f(f32(i & 1u), f32(i >> 1u));
        let weights = mix(1.0 - part, part, step);
        let pixel = film[pixel_at(first + step)];
        let samples = samples_in(pixel);
        // Zero where all samples went wrong.
        if samples > 0.0 {
            sum += weights.x * weights.y * (vec4f(pixel.light, solid_samples_in(pixel)) / samples);
            weight_of_all += weights.x * weights.y;
        }
    }
    if weight_of_all == 0.0 {
        return vec4f(0.0);
    }
    let mixed = sum / weight_of_all;
    // The largest share below one is that of all but one of 65,535 samples. Whatever else is a
    // little less than one is so by rounding, and must not let anything shine through.
    return vec4f(mixed.rgb, select(mixed.a, 1.0, mixed.a > 0.99999));
}
