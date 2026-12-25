// For scenes whose surfaces are all solid. `holes.wgsl` is for the others.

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
