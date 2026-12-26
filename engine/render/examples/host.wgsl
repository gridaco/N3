// What the tiny host draws itself: a poster, and its window.

struct Corner {
    @builtin(position) position: vec4f,
    // From (0, 0) in the lower left corner to (1, 1) in the upper right one.
    @location(0) place: vec2f,
}

// One triangle, so large that it covers everything.
@vertex
fn cover(@builtin(vertex_index) index: u32) -> Corner {
    let place = 2.0 * vec2f(f32(index & 1u), f32(index >> 1u));
    return Corner(vec4f(2.0 * place - 1.0, 0.0, 1.0), place);
}

// The poster has a round window, and what is behind it shines through. As in most 2D programs, the
// colors are those for a screen, and premultiplied with alpha.
@fragment
fn poster(corner: Corner) -> @location(0) vec4f {
    let place = corner.place * vec2f(0.75, 1.0);
    let window = distance(place, vec2f(0.375, 0.4)) - 0.23;
    let sun = distance(place, vec2f(0.54, 0.8)) - 0.09;
    let line = abs(place.y - 0.045 * round(place.y / 0.045)) - 0.012;
    let lines = max(line, box(place - vec2f(0.225, 0.7875), vec2f(0.125, 0.08)));

    let paper = max(box(place - vec2f(0.375, 0.5), vec2f(0.33, 0.455)) - 0.03, -window);
    var drawn = lay(vec4f(0.0), inside(paper), PAPER);
    drawn = lay(drawn, inside(sun), SUN);
    drawn = lay(drawn, inside(lines), INK);
    drawn = lay(drawn, 0.25 * inside(window), vec3f(0.1, 0.5, 0.95));
    return lay(drawn, inside(abs(window) - 0.01), INK);
}

const PAPER = vec3f(0.96, 0.92, 0.84);
const SUN = vec3f(1.0, 0.36, 0.2);
const INK = vec3f(0.1, 0.12, 0.22);

// How far away from a box around zero a place is.
fn box(place: vec2f, half: vec2f) -> f32 {
    let beyond = abs(place) - half;
    return length(max(beyond, vec2f(0.0))) + min(max(beyond.x, beyond.y), 0.0);
}

// How much of a pixel is inside of an edge that is so far away. Inside, that is less than zero.
fn inside(away: f32) -> f32 {
    return clamp(0.5 - away / fwidth(away), 0.0, 1.0);
}

// Paints over this share of a pixel.
fn lay(below: vec4f, share: f32, color: vec3f) -> vec4f {
    return below * (1.0 - share) + vec4f(color, 1.0) * share;
}

// The two layers of the picture. Both are light, and premultiplied.
@group(0) @binding(0) var lit: texture_2d<f32>;
@group(0) @binding(1) var drawn: texture_2d<f32>;

// The window: the picture over a background with dots.
@fragment
fn window(corner: Corner) -> @location(0) vec4f {
    let pixel = vec2i(corner.position.xy);
    let scene = textureLoad(lit, pixel, 0);
    let artwork = textureLoad(drawn, pixel, 0);
    let dots = length(fract(corner.position.xy / 32.0) - 0.5) - 0.06;
    let background = mix(vec3f(0.62, 0.66, 0.74), vec3f(0.3, 0.34, 0.45), inside(dots));
    // The light of the scene is made to fit on the screen, and the poster stays as it is. Where only
    // the poster is, the scene has what the poster reflects.
    let share = select(artwork.a, scene.a, scene.a > 0.0);
    let color = share * film_look(scene.rgb / max(share, 1e-6)) + artwork.rgb;
    return vec4f(for_screen(color + (1.0 - scene.a - artwork.a) * background), 1.0);
}

// What is much too bright gets close to white, and everything else hardly changes.
fn film_look(light: vec3f) -> vec3f {
    return 1.0 - exp(-1.2 * light);
}

// From light to sRGB.
fn for_screen(light: vec3f) -> vec3f {
    let bright = 1.055 * pow(max(light, vec3f(0.0)), vec3f(1.0 / 2.4)) - 0.055;
    return select(bright, 12.92 * light, light <= vec3f(0.0031308));
}
