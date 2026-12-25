// Puts the light that artwork gave off into a film of its own, for pictures that keep layers. It
// runs right before `finish` and counts the same samples.
//
// The film of the picture itself has all other light. But both count how many samples have seen
// something, so the artwork's share is in both.

@group(2) @binding(2) var<storage, read_write> artwork: array<Exposed>;

@compute @workgroup_size(64)
fn sort(@builtin(global_invocation_id) id: vec3u) {
    if id.x >= slice.count || is_given_up() {
        return;
    }
    let path = paths[id.x];
    if path.surfaces == OUTSIDE || path.surfaces == BROKEN || !is_usable(vec4f(path.found, 1.0)) {
        return;
    }
    let note = notes[place_of_artwork(id.x)];
    if !is_usable(note) {
        // So that `finish` leaves it out as well.
        paths[id.x].surfaces = BROKEN;
        return;
    }
    let is_artwork = note.x >= 0.0;
    artwork[path.pixel].light += max(note.rgb, vec3f(0.0));
    artwork[path.pixel].counts += select(ONE_SAMPLE, ONE_SOLID_SAMPLE, is_artwork);
}
