// Ray search by the graphics card's own hardware.
// Needs `enable wgpu_ray_query;` at the top of the module.

@group(2) @binding(0) var placed_objects: acceleration_structure;

// See `trace_software.wgsl`. Here, a single step does everything. The hardware knows which rays
// see an object, but nothing of ranks. Of several surfaces in the same place it finds any, and
// perhaps none of the others.
struct Walk {
    ray: Ray,
    rays: u32,
    best: Hit,
    place: Place,
    is_done: bool,
    // Nothing else counts, unless this is `ANYTHING`.
    only: u32,
}

const ANYTHING = 0xffffffffu;

fn begin_walk(ray: Ray, rays: u32, last: Place) -> Walk {
    var rest = ray;
    if last.distance >= 0.0 {
        rest.t_min = beyond(last.distance);
    }
    return Walk(rest, rays, NOTHING_MET, NO_PLACE, false, ANYTHING);
}

// The hardware cannot look for one object alone. So this goes past the others, one after the other.
fn begin_walk_in(ray: Ray, object: u32) -> Walk {
    return Walk(ray, 0xffu, NOTHING_MET, NO_PLACE, false, object);
}

fn is_at_fork(walk: ptr<function, Walk>) -> bool {
    return false;
}

fn look_at_fork(walk: ptr<function, Walk>) {}

fn look_at_leaf(walk: ptr<function, Walk>, any: bool) {
    let ray = (*walk).ray;
    let flags = RAY_FLAG_FORCE_OPAQUE | select(0u, RAY_FLAG_TERMINATE_ON_FIRST_HIT, any);
    var query: ray_query;
    rayQueryInitialize(&query, placed_objects, RayDesc(flags, (*walk).rays, ray.t_min, ray.t_max, ray.origin, ray.direction));
    // Everything is opaque, so the hardware never stops to ask and is done in one go. It does
    // not say how many steps that took. These are as many as in an ordinary room.
    may_do(8u, 9u * WORK_PER_SEARCH_STEP);
    rayQueryProceed(&query);
    let met = rayQueryGetCommittedIntersection(&query);
    if met.kind != RAY_QUERY_INTERSECTION_NONE {
        if (*walk).only != ANYTHING && met.instance_custom_data != (*walk).only {
            (*walk).ray.t_min = beyond(met.t);
            return;
        }
        (*walk).best = Hit(met.t, met.instance_custom_data, met.primitive_index, 0u, met.barycentrics);
        (*walk).place.distance = met.t;
    }
    (*walk).is_done = true;
}
