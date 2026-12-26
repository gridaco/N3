// Paints how far ahead of the camera the middle of each pixel is, over a texture of the caller.

@group(0) @binding(2) var<storage, read> first_hits: array<FirstHit>;

@fragment
fn depth(corner: Corner) -> @location(0) vec4f {
    return vec4f(first_hits[pixel_at(corner.place)].depth);
}
