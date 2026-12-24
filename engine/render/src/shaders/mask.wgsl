// Paints where some objects are over a texture of the caller.

@group(0) @binding(1) var<storage, read> first_hits: array<FirstHit>;

// For each place in the table of objects, from the first wanted one on: the second part
// of the name that the wanted object there has. Zero where none is wanted.
struct Wanted {
    first: u32,
    serials: array<u32>,
}

@group(0) @binding(2) var<storage, read> wanted: Wanted;

@fragment
fn mask(corner: Corner) -> @location(0) vec4f {
    let seen = first_hits[pixel_at(corner.place)];
    // Too large for everything before the first one.
    let place = seen.index - wanted.first;
    let is_wanted = seen.kind == SEEN_OBJECT
        && place < arrayLength(&wanted.serials)
        && wanted.serials[min(place, arrayLength(&wanted.serials) - 1u)] == seen.serial;
    return vec4f(f32(is_wanted));
}
