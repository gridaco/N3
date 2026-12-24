// Draws the triangles of the interface. Colors stay as a screen takes them, in sRGB and
// already multiplied by their alpha, because the library blends them like that.

@group(0) @binding(0) var<uniform> size_in_points: vec2f;
@group(1) @binding(0) var image: texture_2d<f32>;
@group(1) @binding(1) var image_sampler: sampler;

struct Corner {
    @builtin(position) position: vec4f,
    @location(0) uv: vec2f,
    @location(1) color: vec4f,
}

@vertex
fn place(
    @location(0) position: vec2f,
    @location(1) uv: vec2f,
    @location(2) color: vec4f,
) -> Corner {
    let share = position / size_in_points;
    return Corner(vec4f(2.0 * share.x - 1.0, 1.0 - 2.0 * share.y, 0.0, 1.0), uv, color);
}

@fragment
fn paint(corner: Corner) -> @location(0) vec4f {
    return corner.color * textureSample(image, image_sampler, corner.uv);
}
