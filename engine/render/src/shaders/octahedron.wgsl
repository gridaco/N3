// Directions as places on a square: that is an octahedron, unfolded.

// Where a direction is, from -1 to 1. It can have any length.
fn flattened(direction: vec3f) -> vec2f {
    let p = direction.xy / (abs(direction.x) + abs(direction.y) + abs(direction.z));
    let folded_out = (1.0 - abs(p.yx)) * select(vec2f(-1.0), vec2f(1.0), p >= vec2f(0.0));
    return select(p, folded_out, direction.z < 0.0);
}

// The unit direction to a place.
fn unfolded(p: vec2f) -> vec3f {
    var direction = vec3f(p, 1.0 - abs(p.x) - abs(p.y));
    if direction.z < 0.0 {
        let side = select(vec2f(-1.0), vec2f(1.0), p >= vec2f(0.0));
        direction = vec3f((1.0 - abs(p.yx)) * side, direction.z);
    }
    return normalize(direction);
}

// A direction in 23 bits.
fn packed_facing(facing: vec3f) -> u32 {
    // Upright and level directions stay exactly what they are.
    let steps = vec2u(round((clamp(flattened(facing), vec2f(-1.0), vec2f(1.0)) + 1.0) * MIDDLE_STEP));
    return steps.x | (steps.y << 12u);
}

// There may be something else in the other bits.
fn facing_in(word: u32) -> vec3f {
    let steps = vec2u(word & 0xfffu, (word >> 12u) & 0x7ffu);
    return unfolded(vec2f(steps) / MIDDLE_STEP - 1.0);
}

const MIDDLE_STEP = vec2f(2047.0, 1023.0);
