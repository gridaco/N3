// What a picture knows about its pixels besides their light: colors, normals, depths and
// motion. Hardly any of that is left to chance, so it tells a noise remover what is real.
//
// Each pixel has some rows:
//
//   0   the color of what sends light on evenly, or nearly so, and the depth
//   1   the normal, and how rough the surface is
//   2   the color of what sends light on like a mirror or a window
//   3   the way from the place in the picture to where it was in the picture before
//       and, for optical guides, how much of the light is a known reflection and
//       whether the ray took a reflection in place of refraction
//
// A picture that stands still has only the color and the normal of the first two. They are
// about what the pixel shows in the end: a mirror hands on to what is seen in it, as far as it
// is one. The rule for that is the one of Cycles. A moving picture has everything, about the
// first surface that the pixel shows. With optical guides only the colors go on. Keep the
// normal, depth and motion of the front so a moving mirror does not take its room along.

// The sums of all samples, for every pixel.
@group(2) @binding(2) var<storage, read_write> guides: array<vec4f>;
// The scene's objects and shapes as they were in the picture before. The points of these shapes are
// still where they were.
@group(2) @binding(3) var<storage, read> objects_before: array<PlacedObject>;
@group(2) @binding(4) var<storage, read> shapes_before: array<Shape>;

const ROWS_OF_MOVING = 4u;

// The depth of the sky. Even the sum of all samples that a picture can have is a number.
const SKY_DEPTH = 1e33;

// So many pixels to the left or right are far outside of every picture. Half floats can still
// hold the way from there to any other place.
const FAR_OUTSIDE = 30000.0;

// How much of the pixel's guides a path has still to find, as a color.
fn still_to_find(path: Path) -> vec3f {
    return unpack4x8unorm(path.guides).rgb;
}

fn start_notes(path: ptr<function, Path>, index: u32) {
    let rows = guide_settings.rows;
    (*path).guides = select(0u, 0xffffffu, rows > 0u);
    for (var row = 0u; row < rows; row++) {
        notes[index * rows + row] = vec4f(0.0);
    }
    // The sky has no serial.
    note_thing(index, 0u, NO_ARTWORK);
}

// What the path has seen first.
fn note_thing(index: u32, serial: u32, artwork: vec3f) {
    if guide_settings.has_layers == 1u || guide_settings.has_masks == 1u {
        notes[place_of_thing(index)] = vec4f(artwork, bitcast<f32>(serial));
    }
}

// The camera sees an object that gives off this light. Returns what of it belongs to the scene.
fn note_object(index: u32, object: u32, glow: vec3f) -> vec3f {
    if guide_settings.has_layers == 1u && (objects[object].role_and_glow & ARTWORK) != 0u {
        note_thing(index, objects[object].serial, glow);
        return vec3f(0.0);
    }
    note_thing(index, objects[object].serial, NO_ARTWORK);
    return glow;
}

// Something that shines, with its color. Whether more is behind it is up to the caller.
fn note_light(path: Path, index: u32, light: vec3f) {
    notes[index * guide_settings.rows] += vec4f(still_to_find(path) * saturate(light), 0.0);
}

// The camera sees a light or the sky. `place` is where, or a direction with a zero.
fn note_end(path: ptr<function, Path>, index: u32, light: vec3f, depth: f32, place: vec4f) {
    let first = index * guide_settings.rows;
    notes[first] = vec4f(light, depth);
    if guide_settings.rows == ROWS_OF_MOVING {
        let before = vec4f(place.xyz + place.w * guide_settings.zero_before, place.w);
        notes[first + 3u] = vec4f(motion(place, before), 0.0, 0.0);
    }
    (*path).guides = 0u;
}

// A polished path that reaches the sky has found both its color and its distance.
// What the ray still carries includes absorption in colored glass.
fn note_sky_behind(path: Path, index: u32, light: vec3f) {
    let first = index * ROWS_OF_MOVING;
    notes[first] += vec4f(saturate(light * min(path.carries, vec3f(1.0))), 0.0);
    notes[first + 2u] = vec4f(0.0, 0.0, 0.0, SKY_DEPTH);
}

fn note_surface(path: ptr<function, Path>, index: u32, surface: Surface, traits: Traits, depth: f32) {
    let first = index * guide_settings.rows;
    let to_find = still_to_find(*path);
    if guide_settings.rows == ROWS_OF_MOVING {
        let front = stops_of(*path) == 0u;
        if front {
            notes[first] += vec4f(traits.even, depth);
            notes[first + 1u] = vec4f(traits.normal, traits.roughness);
            notes[first + 2u] = vec4f(traits.sharp, 0.0);
            notes[first + 3u] = vec4f(motion_of(surface), 0.0, 0.0);
        } else {
            notes[first + 2u].w += depth;
        }
        // Only an almost pure, polished reflection or transmission gives a second sharp
        // image. On frost the color of what one ray reached would itself be noise.
        let polished = traits.roughness < 0.175 && average(traits.even) < 0.02 && average(traits.sharp) > 0.02;
        if view.optical_guides == 1u && polished {
            let left = pack4x8unorm(vec4f(to_find * traits.sharp, 0.0));
            (*path).guides = left | ((*path).guides & IN_A_CROWD);
            return;
        }
        if !front {
            notes[first] += vec4f(to_find * traits.even, 0.0);
            notes[first + 2u] = vec4f(to_find * traits.sharp, notes[first + 2u].w);
        }
        (*path).guides &= IN_A_CROWD;
        return;
    }
    let even = average(traits.even);
    let all = even + average(traits.sharp);
    let here = smoothstep(0.0, 0.5, select(1.0, even / all, all > 0.0));
    notes[first] += vec4f(here * to_find * traits.even, 0.0);
    notes[first + 1u] += vec4f(here * average(to_find) * traits.normal, 0.0);
    let left = pack4x8unorm(vec4f((1.0 - here) * to_find * traits.sharp, 0.0));
    (*path).guides = left | ((*path).guides & IN_A_CROWD);
}

fn motion_of(surface: Surface) -> vec2f {
    let now = vec4f(surface.position, 1.0);
    // Without a better idea, it has always been there.
    var before = vec4f(surface.position + guide_settings.zero_before, 1.0);
    if surface.object < arrayLength(&objects_before) {
        let object = objects_before[surface.object];
        // Otherwise it is new, and has the place in the table that another one had.
        if object.serial == objects[surface.object].serial {
            let first_point = first_point_before(surface, object.shape);
            before = vec4f(to_world_point(object, place_among(first_point, surface)), 1.0);
        }
    }
    return motion(now, before);
}

// Where the points of the surface's shape began, which was at that place in the table.
fn first_point_before(surface: Surface, shape: u32) -> u32 {
    let now = shapes[objects[surface.object].shape];
    if shape < arrayLength(&shapes_before) {
        let before = shapes_before[shape];
        // Otherwise nobody knows which of them has become which.
        if before.point_count == now.point_count {
            return before.first_point;
        }
    }
    return now.first_point;
}

fn motion(now: vec4f, before: vec4f) -> vec2f {
    return place_in(guide_settings.to_picture_before, before) - place_in(guide_settings.to_picture, now);
}

// Where a place is in a picture, in pixels from its upper left corner. What is not in front
// of the camera is nowhere in it.
fn place_in(picture: array<vec4f, 3>, place: vec4f) -> vec2f {
    let seen = vec3f(dot(picture[0], place), dot(picture[1], place), dot(picture[2], place));
    let place_or_nowhere = select(vec2f(-FAR_OUTSIDE), seen.xy / seen.z, seen.z > 0.0);
    return clamp(place_or_nowhere, vec2f(-FAR_OUTSIDE), vec2f(FAR_OUTSIDE));
}

// A sample is complete, and counts.
fn add_notes(index: u32, pixel: u32) {
    let rows = guide_settings.rows;
    for (var row = 0u; row < rows; row++) {
        var note = notes[index * rows + row];
        if row == 0u {
            // Light may be brighter than any color, and what glows has a color as well. And where
            // nothing is, that is black.
            note = vec4f(saturate(note.rgb), note.w);
        }
        if row == 2u && note.w > 0.0 {
            // The fraction of the distance beyond the front. Average fractions instead of
            // distances, so a single ray that reaches the sky cannot hide all the others.
            let front = max(0.0, notes[index * rows].w);
            note.w /= front + note.w;
        }
        if row == 3u && note.z < 0.0 {
            // The path ended before a second stop.
            note.z = 0.0;
        }
        if is_usable(note) {
            guides[pixel * rows + row] += note;
        }
    }
}
