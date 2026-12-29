// Paints one guide of a picture over a texture of the caller. `guides.wgsl` says what they are.

// How many rows each pixel has, and which of them is asked for.
override ROWS: u32;
override ROW: u32;
// Only the last number of the row.
override IS_LAST: bool;

@group(0) @binding(2) var<storage, read> film: array<Exposed>;
@group(0) @binding(3) var<storage, read> guides: array<vec4f>;

@fragment
fn guide(corner: Corner) -> @location(0) vec4f {
    let pixel = pixel_at(corner.place);
    let samples = samples_in(film[pixel]);
    // All samples went wrong.
    if samples == 0.0 {
        return vec4f(0.0);
    }
    let row = guides[pixel * ROWS + ROW] / samples;
    if IS_LAST {
        return vec4f(row.w);
    }
    if ROWS == 4u && ROW == 0u {
        // An extra pair of numbers fits in the motion row. The sign says
        // whether reflection took the place of a transmission for this guide.
        let hint = guides[pixel * ROWS + 3u].zw / samples;
        let strength = 1.0 + clamp(hint.x, 0.0, 60000.0);
        return vec4f(row.rgb, select(strength, -strength, hint.y >= 0.5));
    }
    if ROW == 3u {
        return vec4f(row.xy, 0.0, 1.0);
    }
    // A mirror color also tells a lens how much farther away its detail is.
    return vec4f(row.xyz, select(1.0, 1.0 - row.w, ROW == 2u));
}
