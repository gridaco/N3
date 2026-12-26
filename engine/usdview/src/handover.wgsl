// Hands a picture to the host, the way that Hydra wants it: colors over the host's background, and
// depths as a graphics card keeps them.

struct Terms {
    background: vec4f,
    // See `depth` in view.rs.
    depth: vec4f,
    size: vec2u,
    // What the camera's settings multiply the light by.
    exposure: f32,
    // Written behind the last depth, so that the host can tell that this has run.
    receipt: u32,
}

// Nothing is as far away as this.
const NOWHERE = 1e30;

@group(0) @binding(0) var<uniform> terms: Terms;
@group(0) @binding(1) var colors: texture_2d<f32>;
// Its fourth number says how much of a pixel is covered.
@group(0) @binding(2) var coverage: texture_2d<f32>;
@group(0) @binding(3) var depths: texture_2d<f32>;
@group(0) @binding(4) var<storage, read_write> host_colors: array<vec2u>;
@group(0) @binding(5) var<storage, read_write> host_depths: array<u32>;

@compute @workgroup_size(8, 8)
fn hand_over(@builtin(global_invocation_id) id: vec3u) {
    let place = id.xy;
    if place.x >= terms.size.x || place.y >= terms.size.y {
        return;
    }
    let covered = clamp(textureLoad(coverage, place, 0).a, 0.0, 1.0);
    let light = textureLoad(colors, place, 0).rgb * terms.exposure;
    let color = vec4f(light, covered) + (1.0 - covered) * terms.background;

    let ahead = textureLoad(depths, place, 0).r;
    var depth = 1.0;
    if ahead < NOWHERE {
        depth = (terms.depth.x * ahead + terms.depth.y) / (terms.depth.z * ahead + terms.depth.w);
    }

    // Hydra begins with the lowest row.
    let row = terms.size.y - 1u - place.y;
    let index = row * terms.size.x + place.x;
    host_colors[index] = vec2u(pack2x16float(color.rg), pack2x16float(color.ba));
    host_depths[index] = bitcast<u32>(clamp(depth, 0.0, 1.0));
    if index == 0u {
        host_depths[terms.size.x * terms.size.y] = terms.receipt;
    }
}
