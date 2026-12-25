// Paints how much of each pixel some objects and lights cover, over a texture of the caller.

// Whether enough samples have counted. If not, only the middle of each pixel says what is there.
override IS_SMOOTH: bool;

@group(0) @binding(2) var<storage, read> first_hits: array<FirstHit>;
@group(0) @binding(3) var<storage, read> shares: array<Share>;
// The serials of the wanted things, the smallest first. Zero stands for nothing.
@group(0) @binding(4) var<storage, read> wanted: array<u32>;

@fragment
fn mask(corner: Corner) -> @location(0) vec4f {
    if !IS_SMOOTH {
        return vec4f(in_the_middle(pixel_at(corner.place)));
    }
    let closest = closest_to(corner.place);
    var sum = 0.0;
    for (var i = 0u; i < 4u; i++) {
        sum += closest.weights[i] * covered_in(closest.pixels[i]);
    }
    return vec4f(sum);
}

fn in_the_middle(pixel: u32) -> f32 {
    return f32(is_wanted(first_hits[pixel].serial));
}

// How much of a pixel the wanted things cover.
fn covered_in(pixel: u32) -> f32 {
    var samples = 0u;
    var wanted_samples = 0u;
    for (var i = 0u; i < SHARES; i++) {
        let share = shares[SHARES * pixel + i];
        samples += share.samples;
        wanted_samples += select(0u, share.samples, is_wanted(share.serial));
    }
    if samples == 0u {
        // All of them went wrong.
        return in_the_middle(pixel);
    }
    return f32(wanted_samples) / f32(samples);
}

fn is_wanted(serial: u32) -> bool {
    // Where it is in the list, if it is: from `first`, so many at most.
    var first = 0u;
    var count = arrayLength(&wanted);
    for (var i = 0u; i < 32u && count > 1u; i++) {
        let half = count / 2u;
        if wanted[first + half] <= serial {
            first += half;
        }
        count -= half;
    }
    return serial != 0u && wanted[first] == serial;
}
