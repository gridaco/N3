// The two questions about a ray. `search_scene` answers them, and there are two of it: one
// is in `trace_software.wgsl`, the other in `trace_hardware.wgsl`.

const NO_ANSWER = Hit(-1.0, 0u, 0u, 1u, vec2f(0.0));

fn closest_hit(ray: Ray) -> Hit {
    return search_if_sound(ray, false);
}

// The first thing found in the ray's way, not necessarily the closest.
fn any_hit(ray: Ray) -> Hit {
    return search_if_sound(ray, true);
}

fn search_if_sound(ray: Ray, any: bool) -> Hit {
    if is_sound(ray) {
        return search_scene(ray, any);
    }
    return NO_ANSWER;
}

// Whether a ray has a start, a direction and an end. A search with anything else would
// say nothing, and nobody knows what ray hardware does with it. Looks at the bits,
// because the card's compiler takes for granted that all numbers are finite.
fn is_sound(ray: Ray) -> bool {
    let start = bitcast<vec4u>(vec4f(ray.origin, ray.t_min)) & vec4u(0x7f800000u);
    let way = bitcast<vec4u>(vec4f(ray.direction, ray.t_max)) & vec4u(0x7f800000u);
    let finite = all(start != vec4u(0x7f800000u)) && all(way != vec4u(0x7f800000u));
    return finite && any(ray.direction != vec3f(0.0));
}
