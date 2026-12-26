// For scenes whose surfaces are all solid, and all in front of what is farther away, and that every
// ray meets. `holes.wgsl` is for the others.

// No ray goes on behind what it meets.
const GOES_ON = false;
const HAS_ROLES = false;
const ORDERED = false;
// Whether something lets light through. Then it matters what touches what.
override TOUCHES = false;

// Nothing gets past the first thing in the way of a lamp, wherever it is on that way.
const ANYTHING_STOPS_LIGHT = true;

fn goes_through(passage: ptr<function, Passage>, ray: Ray, hit: Hit) -> bool {
    return false;
}

fn chance_of(path: u32) -> f32 {
    return 0.0;
}

// Whatever glows here is really there.
fn arrive(passage: ptr<function, Passage>, ray: Ray, goal: Hit) {}
