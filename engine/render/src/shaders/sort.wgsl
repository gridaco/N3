// Sorts what the paths of a slice have seen first, for pictures that keep layers or masks. It runs
// right before `finish` and counts the same samples.

// The light that artwork gave off. The film of the picture itself has all other light. But both
// count how many samples have seen something, so the artwork's share is in both.
@group(2) @binding(2) var<storage, read_write> artwork: array<Exposed>;
// `SHARES` for each pixel.
@group(2) @binding(3) var<storage, read_write> shares: array<Share>;

@compute @workgroup_size(64)
fn sort(@builtin(global_invocation_id) id: vec3u) {
    if id.x >= slice.count || is_given_up() {
        return;
    }
    let path = paths[id.x];
    if path.surfaces == OUTSIDE || path.surfaces == BROKEN || !is_usable(vec4f(path.found, 1.0)) {
        return;
    }
    let note = notes[place_of_thing(id.x)];
    if !is_usable(vec4f(note.rgb, 1.0)) {
        // So that `finish` leaves it out as well.
        paths[id.x].surfaces = BROKEN;
        return;
    }
    if guide_settings.has_layers == 1u {
        let is_artwork = note.x >= 0.0;
        artwork[path.pixel].light += max(note.rgb, vec3f(0.0));
        artwork[path.pixel].counts += select(ONE_SAMPLE, ONE_SOLID_SAMPLE, is_artwork);
    }
    if guide_settings.has_masks == 1u {
        count_for(path.pixel, bitcast<u32>(note.w));
    }
}

// One more sample has seen this thing, or the sky. When there is no place left, it shares the one
// that has the fewest samples: every sample counts for the place, and each has the same chance to
// give it its name. So all places together always have every sample, and the mean over many pixels
// is right for each thing and for any group of them. And the more samples a place has, the less
// often it gets another name, so masks come to rest. After Ting, "Data Sketches for Disaggregated
// Subset Sum and Frequent Item Estimation" (2018).
fn count_for(pixel: u32, serial: u32) {
    let first = SHARES * pixel;
    var place = first;
    for (var i = first; i < first + SHARES; i++) {
        if shares[i].samples > 0u && shares[i].serial == serial {
            shares[i].samples += 1u;
            return;
        }
        if shares[i].samples < shares[place].samples {
            place = i;
        }
    }
    shares[place].samples += 1u;
    let chance = mix_bits(dice_of(pixel).pixel ^ mix_bits(slice.sample));
    if chance % shares[place].samples == 0u {
        shares[place].serial = serial;
    }
}
