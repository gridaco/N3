// Reads textures. The corner at (0, 0) is the lower left one, and (1, 1) is opposite of it.
//
// The four closest pixels are blended here and not by the card, which would only know 256
// steps in between. Close to a surface these can be seen. It also makes no difference then
// what kinds of textures the card can blend.

// What to find beyond the edges of a texture, in the order of `Beyond` in
// `scene/network.rs`.
const BEYOND_REPEAT = 0u;
const BEYOND_MIRROR = 1u;
const BEYOND_CLAMP = 2u;

@group(1) @binding(9) var textures: binding_array<texture_2d<f32>>;

fn read_texture(index: u32, place: vec2f, beyond: vec2u, otherwise: vec4f) -> vec4f {
    let size = vec2i(textureDimensions(textures[index]));
    // Rows are stored from the top.
    let at = vec2f(place.x, 1.0 - place.y) * vec2f(size) - 0.5;
    let low = floor(at);
    let share = at - low;
    // Far from here there are no fractions left anyway.
    let first = vec2i(clamp(low, vec2f(-1e9), vec2f(1e9)));
    let above = mix(pixel_of_texture(index, first, size, beyond, otherwise), pixel_of_texture(index, first + vec2i(1, 0), size, beyond, otherwise), share.x);
    let below = mix(pixel_of_texture(index, first + vec2i(0, 1), size, beyond, otherwise), pixel_of_texture(index, first + 1, size, beyond, otherwise), share.x);
    return mix(above, below, share.y);
}

fn pixel_of_texture(index: u32, at: vec2i, size: vec2i, beyond: vec2u, otherwise: vec4f) -> vec4f {
    let found = vec2i(back_inside(at.x, size.x, beyond.x), back_inside(at.y, size.y, beyond.y));
    if any(found < vec2i(0)) {
        return otherwise;
    }
    return textureLoad(textures[index], found, 0);
}

// Which pixel of a row stands for one that may lie beyond its ends. Negative: none does.
fn back_inside(at: i32, count: i32, beyond: u32) -> i32 {
    switch beyond {
        case BEYOND_REPEAT: {
            return (at % count + count) % count;
        }
        case BEYOND_MIRROR: {
            let twice = (at % (2 * count) + 2 * count) % (2 * count);
            return min(twice, 2 * count - 1 - twice);
        }
        case BEYOND_CLAMP: {
            return clamp(at, 0, count - 1);
        }
        default: {
            return select(at, -1, at >= count);
        }
    }
}
