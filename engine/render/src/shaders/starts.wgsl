// On what a path has stopped last. There its next ray starts, and so does the one to a light. Most
// surfaces are alone in their place, and nobody has to know more. But if a path is IN_A_CROWD, a walk
// needs to know which of the surfaces the ray has behind it. Two words for each path say that, behind
// all lists of `waiting`. How the surface lies is what the path remembers for its lights. See
// `packed_receiver`.

const FROM_INSIDE = 0x80000000u;

fn set_start(path: u32, object: u32, is_from_inside: bool, rounding: f32) {
    let first = first_word_of_start(path);
    waiting.list[first] = object | select(0u, FROM_INSIDE, is_from_inside);
    waiting.list[first + 1u] = two_lengths(0.0, rounding);
    paths[path].guides |= IN_A_CROWD;
}

fn start_of(path: u32) -> Start {
    let first = first_word_of_start(path);
    let word = waiting.list[first];
    let facing = facing_in(paths[path].stops >> 8u);
    let outside = select(facing, -facing, (word & FROM_INSIDE) != 0u);
    let lengths = unpack2x16float(waiting.list[first + 1u]) / LENGTHS_PER_METER;
    return Start(word & ~FROM_INSIDE, outside, lengths.x, lengths.y);
}
