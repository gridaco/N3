// The passes that ask what rays meet.

// Whether a ray has a start, a direction and an end. A search with anything else would
// say nothing, and nobody knows what ray hardware does with it. Looks at the bits,
// because the card's compiler takes for granted that all numbers are finite.
fn is_sound(ray: Ray) -> bool {
    let start = bitcast<vec4u>(vec4f(ray.origin, ray.t_min)) & vec4u(0x7f800000u);
    let way = bitcast<vec4u>(vec4f(ray.direction, ray.t_max)) & vec4u(0x7f800000u);
    let finite = all(start != vec4u(0x7f800000u)) && all(way != vec4u(0x7f800000u));
    return finite && any(ray.direction != vec3f(0.0));
}

// Notes what the middle of each pixel shows.
@compute @workgroup_size(64)
fn look(@builtin(global_invocation_id) id: vec3u) {
    let pixel = pixel_of(slice.first_cell + id.x);
    if id.x >= slice.count || any(pixel >= view.size) {
        return;
    }
    let sight = sight_through(vec2f(pixel) + 0.5);
    let hit = closest_hit(Ray(sight.origin, view.near, sight.direction, view.far));
    var seen = FirstHit(FARTHEST, 0u);
    if hit.distance >= 0.0 {
        seen = FirstHit(hit.distance, hit.object + 1u);
    }
    first_hits[pixel.y * view.size.x + pixel.x] = seen;
}

@compute @workgroup_size(64)
fn search(@builtin(global_invocation_id) id: vec3u) {
    if id.x >= waiting.paths {
        return;
    }
    let path = path_at(id.x);
    if paths[path].surfaces == BROKEN {
        return;
    }
    let ray = ray_of(paths[path]);
    var hit = NOTHING_MET;
    let sound = is_sound(ray);
    if sound {
        hit = closest_hit(ray);
    }
    hits[id.x] = hit;
    if !sound || hit.gave_up == 1u {
        paths[path].surfaces = BROKEN;
    }
}

// Hands out the light of lamps, where nothing is in its way.
@compute @workgroup_size(64)
fn shadow(@builtin(global_invocation_id) id: vec3u) {
    if id.x >= waiting.shadow_rays {
        return;
    }
    let to_light = shadow_rays[id.x];
    let ray = Ray(to_light.origin, 0.0, to_light.direction, to_light.distance);
    var hit = NOTHING_MET;
    let sound = is_sound(ray);
    if sound {
        hit = any_hit(ray);
    }
    if !sound || hit.gave_up == 1u {
        paths[to_light.path].surfaces = BROKEN;
    } else if hit.distance < 0.0 {
        paths[to_light.path].found += to_light.light;
    }
}
