// Works out how likely each direction of a sky with a picture should be chosen: the brighter,
// the more often.
//
// The answer is a texture. Its first level is a grid of cells that covers the picture, and
// every pixel has the weights of four of them. A pixel of the next level has the sums of four
// pixels, and so on, up to a single one. `dome.wgsl` goes the way back down.
//
// A second texture has the tables of `facings.wgsl`. They are made from the first one.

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

// How much light the parts of the sky in each pixel of a table give to its surfaces.
var<workgroup> gives: array<f32, 2u * TABLE * TABLE>;

// Each group makes one of the tables for surfaces.
@compute @workgroup_size(16, 8)
fn weigh_for_surfaces(
    @builtin(workgroup_id) table: vec3u,
    @builtin(local_invocation_id) id: vec3u,
    @builtin(local_invocation_index) index: u32,
) {
    let facing = facing_of(table.xy);
    let is_open = table.y >= FACINGS;
    gives[index] = dot(light_of_four(2u * id.xy, facing, is_open, 0.0), vec4f(1.0));
    workgroupBarrier();
    // Everything that a surface could see together, times its cosine, is PI, or twice as much.
    let rows = f32(2u * textureDimensions(source).y);
    let mean = all_that_is_given() * select(PI, 0.5 * PI, is_open) / (rows * rows);
    let weights = light_of_four(2u * id.xy, facing, is_open, LEFT_TO_SURFACES * mean);
    workgroupBarrier();
    gives[index] = dot(weights, vec4f(1.0));
    workgroupBarrier();
    let sum = all_that_is_given();
    textureStore(level, corner_of(table.xy, 0u) + id.xy, select(vec4f(0.0), weights / sum, sum > 0.0));
}

// A surface also looks in a direction of its own choice, and the light from there counts, too.
// That finds everything well that is not much brighter than the rest. So these tables leave it
// to the surface what is darker than this share of the mean, and as much of all that is
// brighter. After Karlík and others, "MIS Compensation" (2019). They leave twice as much, which
// is the best without anything in the way. With something there, less is better.
const LEFT_TO_SURFACES = 0.25;

fn all_that_is_given() -> f32 {
    var sum = 0.0;
    for (var i = 0u; i < 2u * TABLE * TABLE; i++) {
        sum += gives[i];
    }
    return sum;
}

// How much light surfaces get from four parts of the sky that are next to each other, without
// what is not brighter than `enough`.
fn light_of_four(first: vec2u, facing: vec3f, is_open: bool, enough: f32) -> vec4f {
    let rows = 2u * textureDimensions(source).y;
    // Along each side of a part. They are the weights of the level before.
    let cells = rows / (2u * TABLE);
    var light: vec4f;
    for (var i = 0u; i < 4u; i++) {
        let part = first + vec2u(i & 1u, i >> 1u);
        for (var j = 0u; j < cells * cells; j++) {
            let cell = cells * part + vec2u(j % cells, j / cells);
            let weight = textureLoad(source, cell / 2u, 0)[(cell.x & 1u) + 2u * (cell.y & 1u)];
            // From the left edge of the picture, and from its upper one.
            let angle = PI * (vec2f(cell) + 0.5) / f32(rows);
            let wide = sin(angle.y);
            let cosine = dot(vec3f(wide * sin(angle.x), cos(angle.y), -wide * cos(angle.x)), facing);
            light[i] += max(weight - enough * wide, 0.0) * select(max(cosine, 0.0), abs(cosine), is_open);
        }
    }
    return light;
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
