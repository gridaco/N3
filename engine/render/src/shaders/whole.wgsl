// For programs in which nothing has a hole, or that do not care. `holes.wgsl` is for the others.

const HAS_HOLES = false;

fn may_have_hole(object: u32) -> bool {
    return false;
}

fn has_hole(ray: Ray, hit: Hit) -> bool {
    return false;
}
