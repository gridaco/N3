// Paints where one object is over a texture of the caller.

@group(0) @binding(1) var<storage, read> first_hits: array<FirstHit>;
// The object's name, in two parts.
@group(0) @binding(2) var<uniform> object: vec2u;

@fragment
fn mask(corner: Corner) -> @location(0) vec4f {
    let seen = first_hits[pixel_at(corner.place)];
    let is_object = seen.kind == SEEN_OBJECT && all(vec2u(seen.index, seen.serial) == object);
    return vec4f(f32(is_object));
}
