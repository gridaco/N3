// Paints one guide of a picture over a texture of the caller. `guides.wgsl` says what they are.

// How many rows each pixel has, and which of them is asked for.
override ROWS: u32;
override ROW: u32;
// Only the last number of the row.
override IS_LAST: bool;

// The sum of all samples, and how many there are.
@group(0) @binding(2) var<storage, read> film: array<vec4f>;
@group(0) @binding(3) var<storage, read> guides: array<vec4f>;

@fragment
fn guide(corner: Corner) -> @location(0) vec4f {
    let pixel = pixel_at(corner.place);
    let samples = film[pixel].w;
    // All samples went wrong.
    if samples == 0.0 {
        return vec4f(0.0);
    }
    let row = guides[pixel * ROWS + ROW] / samples;
    if IS_LAST {
        return vec4f(row.w);
    }
    return vec4f(row.xyz, 1.0);
}
