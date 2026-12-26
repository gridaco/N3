// Ray search by the graphics card's own hardware.
// Needs `enable wgpu_ray_query;` at the top of the module.

// What the hardware does not know about an object. The row is the object's number.
struct PlacedShape {
    // World to shape, three rows.
    to_shape: array<vec4f, 3>,
    // Where the shape begins in the lists of all points and triangles.
    first_point: u32,
    first_triangle: u32,
    // See `roles.wgsl`.
    role: u32,
    padding: u32,
}

@group(2) @binding(0) var placed_objects: acceleration_structure;
@group(2) @binding(1) var<storage, read> placed_shapes: array<PlacedShape>;
@group(2) @binding(2) var<storage, read> all_points: array<vec4f>;
@group(2) @binding(3) var<storage, read> all_triangles: array<u32>;

// See `trace_software.wgsl`. Here, a single step does almost everything.
struct Walk {
    ray: Ray,
    rays: u32,
    best: Hit,
    is_crowded: bool,
    is_careful: bool,
    last: Met,
    start: u32,
    back: f32,
    is_done: bool,
    asks: bool,
    // Nothing else counts, unless this is NOBODY.
    only: u32,
}

fn begin_walk(ray: Ray, rays: u32, start: Start) -> Walk {
    var walk: Walk;
    walk.only = NOBODY;
    set_out(&walk, ray, start);
    // The hardware does not say whether something else is almost as close.
    walk.is_careful = KNOWS_PLACES;
    begin_again(&walk, ray, rays, NO_PLACE);
    return walk;
}

fn begin_again(walk: ptr<function, Walk>, ray: Ray, rays: u32, last: Place) {
    set_out_again(walk, ray, rays, last);
    if !KNOWS_PLACES && last.distance >= 0.0 {
        (*walk).ray.t_min = beyond(last.distance);
    }
}

// The hardware cannot look for one object alone. So this goes past the others, one after the other.
fn begin_walk_in(ray: Ray, object: u32) -> Walk {
    var walk = begin_walk(ray, 0xffu, start_in(ANYWHERE));
    walk.only = object;
    return walk;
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
    if met.kind == RAY_QUERY_INTERSECTION_NONE {
        (*walk).is_done = true;
        return;
    }
    if (*walk).only != NOBODY && met.instance_custom_data != (*walk).only {
        (*walk).ray.t_min = beyond(met.t);
        return;
    }
    if KNOWS_PLACES && (*walk).only == NOBODY {
        look_at_all(walk, met.t);
        return;
    }
    (*walk).best = Hit(met.t, met.instance_custom_data, met.primitive_index, 0u, met.barycentrics);
    (*walk).is_done = true;
}

// The hardware could ask too, but nobody has measured whether that is faster. So rays begin anew
// behind every hole.
const ASKS = false;

fn asked_about(walk: ptr<function, Walk>) -> Hit {
    return (*walk).best;
}

fn hear(walk: ptr<function, Walk>, has_hole: bool) {}

// Of several surfaces in the same place, the hardware would find any. So this looks at everything
// up to the one that it has found, and at whatever can be in the same place as that.
fn look_at_all(walk: ptr<function, Walk>, distance: f32) {
    let ray = (*walk).ray;
    let end = distance + widest_gap(ray, distance);
    var query: ray_query;
    rayQueryInitialize(&query, placed_objects, RayDesc(RAY_FLAG_FORCE_NO_OPAQUE, (*walk).rays, ray.t_min, min(end, ray.t_max), ray.origin, ray.direction));
    while may_do(1u, WORK_PER_SEARCH_STEP) && rayQueryProceed(&query) {
        // Nothing is ever confirmed, so the hardware shows all of them.
        let met = rayQueryGetCandidateIntersection(&query);
        let object = met.instance_custom_data;
        let shape = placed_shapes[object];
        let origin = transform_by_rows(shape.to_shape, vec4f(ray.origin, 1.0));
        let direction = transform_by_rows(shape.to_shape, vec4f(ray.direction, 0.0));
        let corners = corners_of(shape, met.primitive_index);
        let found = place_on(ray, met.t, shape.role, object, origin, direction, corners);
        let is_behind = TOUCHES && met.t < (*walk).back && object == (*walk).start;
        if (!is_behind || enters_next_part(walk, found)) && comes_next(walk, found) {
            (*walk).best = Hit(met.t, object, met.primitive_index, 0u, met.barycentrics);
        }
    }
    // The ray goes on behind that if nothing of it counts, or if something there can be in the same
    // place as what does.
    let best = (*walk).best.distance;
    let is_known = best >= 0.0 && best + widest_gap(ray, best) <= end;
    (*walk).is_done = is_known || end >= ray.t_max;
    (*walk).ray.t_min = beyond(end);
}

fn role_of(object: u32) -> u32 {
    return placed_shapes[object].role;
}

fn corners_of(shape: PlacedShape, triangle: u32) -> array<vec3f, 3> {
    let first = 3u * (shape.first_triangle + triangle);
    return array(
        all_points[shape.first_point + all_triangles[first]].xyz,
        all_points[shape.first_point + all_triangles[first + 1u]].xyz,
        all_points[shape.first_point + all_triangles[first + 2u]].xyz,
    );
}

fn transform_by_rows(rows: array<vec4f, 3>, v: vec4f) -> vec3f {
    return vec3f(dot(rows[0], v), dot(rows[1], v), dot(rows[2], v));
}
