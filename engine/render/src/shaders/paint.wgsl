// Paints the picture so far over a texture of the caller, or one of its layers.

// 0: the whole picture. 1: only the scene. 2: only artwork.
override LAYER: u32 = 0u;

@group(0) @binding(2) var<storage, read> film: array<Exposed>;
// What `sort.wgsl` has put here is missing in the other one. Only one empty pixel if the picture
// keeps no layers.
@group(0) @binding(3) var<storage, read> artwork: array<Exposed>;

// The light of all samples of a pixel, and how many of them have seen something.
fn sum_in(pixel: u32) -> vec4f {
    var scene = vec4f(film[pixel].light, solid_samples_in(film[pixel]));
    var drawn = vec4f(0.0);
    if pixel < arrayLength(&artwork) {
        drawn = vec4f(artwork[pixel].light, solid_samples_in(artwork[pixel]));
        // Both have counted them.
        scene.a -= drawn.a;
    }
    switch LAYER {
        case 1u: {
            return scene;
        }
        case 2u: {
            return drawn;
        }
        default: {
            return scene + drawn;
        }
    }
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
    var weight_of_all = 0.0;
    for (var i = 0u; i < 4u; i++) {
        let step = vec2f(f32(i & 1u), f32(i >> 1u));
        let weights = mix(1.0 - part, part, step);
        let pixel = pixel_at(first + step);
        let samples = samples_in(film[pixel]);
        // Zero where all samples went wrong.
        if samples > 0.0 {
            sum += weights.x * weights.y * (sum_in(pixel) / samples);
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
