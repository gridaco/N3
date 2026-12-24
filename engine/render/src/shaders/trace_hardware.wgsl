// Ray search by the graphics card's own hardware.
// Needs `enable wgpu_ray_query;` at the top of the module.

@group(0) @binding(0) var placed_objects: acceleration_structure;

fn closest_hit(ray: Ray) -> Hit {
    return ask_hardware(ray, RAY_FLAG_FORCE_OPAQUE);
}

// The first thing found in the ray's way, not necessarily the closest.
fn any_hit(ray: Ray) -> Hit {
    return ask_hardware(ray, RAY_FLAG_FORCE_OPAQUE | RAY_FLAG_TERMINATE_ON_FIRST_HIT);
}

fn ask_hardware(ray: Ray, flags: u32) -> Hit {
    var query: ray_query;
    rayQueryInitialize(&query, placed_objects, RayDesc(flags, 0xffu, ray.t_min, ray.t_max, ray.origin, ray.direction));
    // Everything is opaque, so the hardware never stops to ask and is done in one go.
    rayQueryProceed(&query);
    let met = rayQueryGetCommittedIntersection(&query);
    if met.kind == RAY_QUERY_INTERSECTION_NONE {
        return NOTHING_MET;
    }
    return Hit(met.t, met.instance_custom_data, met.primitive_index, 0u, met.barycentrics);
}
