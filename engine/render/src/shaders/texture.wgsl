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
    let columns = back_inside(first.x, size.x, beyond.x);
    let rows = back_inside(first.y, size.y, beyond.y);
    let above = mix(
        pixel_of_texture(index, vec2i(columns[0], rows[0]), otherwise),
        pixel_of_texture(index, vec2i(columns[1], rows[0]), otherwise),
        share.x,
    );
    let below = mix(
        pixel_of_texture(index, vec2i(columns[0], rows[1]), otherwise),
        pixel_of_texture(index, vec2i(columns[1], rows[1]), otherwise),
        share.x,
    );
    return mix(above, below, share.y);
}

fn pixel_of_texture(index: u32, at: vec2i, otherwise: vec4f) -> vec4f {
    if any(at < vec2i(0)) {
        return otherwise;
    }
    return textureLoad(textures[index], at, 0);
}

// Which pixels of a row stand for this one and the next, where they lie beyond its ends.
// Negative: none does.
fn back_inside(first: i32, count: i32, beyond: u32) -> vec2i {
    let at = vec2i(first, first + 1);
    // Nearly always. The card takes long to divide whole numbers.
    if first >= 0 && at[1] < count {
        return at;
    }
    switch beyond {
        case BEYOND_REPEAT: {
            return (at % count + count) % count;
        }
        case BEYOND_MIRROR: {
            let twice = (at % (2 * count) + 2 * count) % (2 * count);
            return min(twice, 2 * count - 1 - twice);
        }
        case BEYOND_CLAMP: {
            return clamp(at, vec2i(0), vec2i(count - 1));
        }
        default: {
            return select(at, vec2i(-1), at >= vec2i(count));
        }
    }
}
