// Ray search by the graphics card's own hardware.
// Needs `enable wgpu_ray_query;` at the top of the module.

@group(2) @binding(0) var placed_objects: acceleration_structure;

fn search_scene(ray: Ray, any: bool) -> Hit {
    let flags = RAY_FLAG_FORCE_OPAQUE | select(0u, RAY_FLAG_TERMINATE_ON_FIRST_HIT, any);
    var query: ray_query;
    rayQueryInitialize(&query, placed_objects, RayDesc(flags, 0xffu, ray.t_min, ray.t_max, ray.origin, ray.direction));
    // Everything is opaque, so the hardware never stops to ask and is done in one go. It does
    // not say how many steps that took. These are as many as in an ordinary room.
    may_do(10u, 10u * WORK_PER_SEARCH_STEP);
    rayQueryProceed(&query);
    let met = rayQueryGetCommittedIntersection(&query);
    if met.kind == RAY_QUERY_INTERSECTION_NONE {
        return NOTHING_MET;
    }
    return Hit(met.t, met.instance_custom_data, met.primitive_index, 0u, met.barycentrics);
}
