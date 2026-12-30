// Shows a picture on a screen: brighter or darker, in sRGB, and with a line around what is
// selected.

struct Look {
    // Where the picture goes on the target, in pixels.
    corner: vec2f,
    size: vec2f,
    // Of the line around the selection, in sRGB.
    line_color: vec3f,
    // In pixels.
    line_width: f32,
    exposure: f32,
    hovering: u32,
    inspecting: u32,
    changed_backdrop: u32,
}

// Linear light.
@group(0) @binding(0) var picture: texture_2d<f32>;
// One where the selection is, zero elsewhere.
@group(0) @binding(1) var selection: texture_2d<f32>;
@group(0) @binding(2) var<uniform> look: Look;
@group(0) @binding(3) var hover: texture_2d<f32>;
@group(0) @binding(4) var overlay: texture_2d<f32>;
@group(0) @binding(5) var backdrop: texture_2d<f32>;

// One triangle, so large that it covers everything.
@vertex
fn cover(@builtin(vertex_index) index: u32) -> @builtin(position) vec4f {
    let corner = 4.0 * vec2f(f32(index & 1u), f32(index >> 1u)) - 1.0;
    return vec4f(corner, 0.0, 1.0);
}

@fragment
fn show(@builtin(position) position: vec4f) -> @location(0) vec4f {
    // While a window changes its size, the picture still has the old one. Until the next
    // is there, it covers the new area and loses what is too much.
    let size = vec2f(textureDimensions(picture));
    let scale = max(look.size.x / size.x, look.size.y / size.y);
    let place = (position.xy - look.corner - look.size / 2.0) / scale + size / 2.0;
    let color = for_screen(look.exposure * textureLoad(picture, pixel_at(place), 0).rgb);
    // Half a step up or down, so that slow gradients show no steps.
    var shown = color + (noise(position.xy) - 0.5) / 255.0;
    if look.changed_backdrop != 0u {
        let controls = textureLoad(backdrop, pixel_at(place), 0);
        shown = controls.rgb + (1.0 - controls.a) * shown;
    }
    var result = shown;
    if look.hovering != 0u {
        result = mix(shown, vec3f(0.78, 0.89, 1.0), 0.72 * line_at(hover, place));
    }
    result = mix(result, look.line_color, line_at(selection, place));
    if look.inspecting != 0u {
        let controls = textureLoad(overlay, pixel_at(place), 0);
        result = controls.rgb + (1.0 - controls.a) * result;
    }
    return vec4f(result, 1.0);
}

fn pixel_at(place: vec2f) -> vec2i {
    return clamp(vec2i(floor(place)), vec2i(0), vec2i(textureDimensions(picture)) - 1);
}

fn for_screen(linear: vec3f) -> vec3f {
    let v = clamp(linear, vec3f(0.0), vec3f(1.0));
    return select(1.055 * pow(v, vec3f(1.0 / 2.4)) - 0.055, 12.92 * v, v <= vec3f(0.0031308));
}

// Outside the selection, but not farther away than the line is wide.
fn line_at(mask: texture_2d<f32>, place: vec2f) -> f32 {
    let around = 16u;
    var close = 0.0;
    for (var i = 0u; i < around; i++) {
        let angle = f32(i) * 6.2831853 / f32(around);
        let neighbor = place + look.line_width * vec2f(cos(angle), sin(angle));
        close = max(close, textureLoad(mask, pixel_at(neighbor), 0).r);
    }
    return close * (1.0 - textureLoad(mask, pixel_at(place), 0).r);
}

// Interleaved gradient noise, by Jorge Jimenez: neighbors get values far apart.
fn noise(pixel: vec2f) -> f32 {
    return fract(52.9829189 * fract(dot(pixel, vec2f(0.06711056, 0.00583715))));
}
