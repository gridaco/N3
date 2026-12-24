// Works out how likely each direction of a sky with a picture should be chosen: the brighter,
// the more often.
//
// The answer is a texture. Its first level is a grid of cells that covers the picture, and
// every pixel has the weights of four of them. A pixel of the next level has the sums of four
// pixels, and so on, up to a single one. `dome.wgsl` goes the way back down.

struct Strip {
    // Where to begin. Large pictures are worked on in several short strips.
    first_row: u32,
}

// The picture, or the level before.
@group(0) @binding(0) var source: texture_2d<f32>;
@group(0) @binding(1) var level: texture_storage_2d<rgba32float, write>;
@group(0) @binding(2) var<uniform> strip: Strip;

const PI = 3.141592653589793;

@compute @workgroup_size(8, 8)
fn weigh(@builtin(global_invocation_id) id: vec3u) {
    let pixel = vec2u(id.x, strip.first_row + id.y);
    let size = textureDimensions(level);
    if any(pixel >= size) {
        return;
    }
    var weights: vec4f;
    for (var i = 0u; i < 4u; i++) {
        weights[i] = weight_of(2u * pixel + vec2u(i & 1u, i >> 1u), 2u * size);
    }
    textureStore(level, pixel, weights);
}

// The bits of 2 to the power of 100. The sum of all cells still is a number then.
const TOO_BRIGHT = 0x71800000u;

// How much light comes from a cell, up to a factor that is the same for all.
fn weight_of(cell: vec2u, grid: vec2u) -> f32 {
    let size = vec2i(textureDimensions(source));
    let scale = vec2f(size) / vec2f(grid);
    let low = vec2f(cell) * scale;
    let high = vec2f(cell + 1u) * scale;
    // Neighbors are blended, so a pixel reaches half a pixel beyond its edges.
    let first = vec2i(floor(low - 0.5));
    let last = vec2i(ceil(high + 0.5)) - 1;
    var sum = 0.0;
    for (var y = first.y; y <= last.y; y++) {
        var row = 0.0;
        for (var x = first.x; x <= last.x; x++) {
            // Beyond the left edge it goes on at the right one, but there is nothing beyond
            // the poles.
            let place = vec2i((x + size.x) % size.x, clamp(y, 0, size.y - 1));
            let color = textureLoad(source, place, 0).rgb;
            row += share_between(low.x, high.x, x) * (color.r + color.g + color.b);
        }
        sum += share_between(low.y, high.y, y) * row;
    }
    // Rows are shorter close to the poles.
    let weight = sum * sin(PI * (f32(cell.y) + 0.5) / f32(grid.y));
    // The bits of negative numbers are larger than these, and so are those of anything that
    // is not a number.
    return select(0.0, weight, bitcast<u32>(weight) < TOO_BRIGHT);
}

// How much of a pixel lies between two places, when it is blended with its neighbors.
fn share_between(low: f32, high: f32, pixel: i32) -> f32 {
    let middle = f32(pixel) + 0.5;
    return share_before(high - middle) - share_before(low - middle);
}

fn share_before(place: f32) -> f32 {
    let at = clamp(place, -1.0, 1.0);
    let rest = 1.0 - abs(at);
    return select(1.0 - 0.5 * rest * rest, 0.5 * rest * rest, at < 0.0);
}

@compute @workgroup_size(8, 8)
fn add_up(@builtin(global_invocation_id) id: vec3u) {
    if any(id.xy >= textureDimensions(level)) {
        return;
    }
    var sums: vec4f;
    for (var i = 0u; i < 4u; i++) {
        let below = 2u * id.xy + vec2u(i & 1u, i >> 1u);
        // A level with a single row has only two pixels for the last one.
        if all(below < textureDimensions(source)) {
            sums[i] = dot(textureLoad(source, below, 0), vec4f(1.0));
        }
    }
    textureStore(level, id.xy, sums);
}
