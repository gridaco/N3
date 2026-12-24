// Paints where some objects and lights are over a texture of the caller.

@group(0) @binding(1) var<storage, read> first_hits: array<FirstHit>;

// Things of one kind, from the first wanted place in the scene's table to the last.
struct List {
    first: u32,
    count: u32,
    // Where their serials begin.
    start: u32,
}

struct Wanted {
    objects: List,
    lights: List,
    // For each place the second part of the name that the wanted thing there has. Zero
    // where none is wanted.
    serials: array<u32>,
}

@group(0) @binding(2) var<storage, read> wanted: Wanted;

@fragment
fn mask(corner: Corner) -> @location(0) vec4f {
    let seen = first_hits[pixel_at(corner.place)];
    var list = wanted.objects;
    if seen.kind == SEEN_LIGHT {
        list = wanted.lights;
    }
    // Too large for everything before the first one.
    let place = seen.index - list.first;
    let is_wanted = seen.kind != SEEN_NOTHING
        && place < list.count
        && wanted.serials[list.start + min(place, list.count)] == seen.serial;
    return vec4f(f32(is_wanted));
}
