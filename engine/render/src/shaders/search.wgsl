// The passes that ask what rays meet. `solid.wgsl` or `holes.wgsl` says what stops them.

// Looks through the middle of each pixel. `note` writes down what is there.
@compute @workgroup_size(64)
fn look(@builtin(global_invocation_id) id: vec3u) {
    let pixel = pixel_of(slice.first_cell + id.x);
    if id.x >= slice.count || any(pixel >= view.size) || is_given_up() {
        return;
    }
    hits[id.x] = seen_along(middle_ray(pixel));
    tell_work();
}

@compute @workgroup_size(64)
fn search(@builtin(global_invocation_id) id: vec3u) {
    if id.x >= waiting.paths || is_given_up() {
        return;
    }
    let path = path_at(id.x);
    if paths[path].surfaces == BROKEN {
        return;
    }
    let hit = next_stop(paths[path]);
    tell_work();
    hits[id.x] = hit;
    if hit.gave_up == 1u || is_exhausted() {
        paths[path].surfaces = BROKEN;
        return;
    }
    var kind = surroundings.kind_of_nothing;
    if hit.distance >= 0.0 {
        kind = materials[objects[hit.object].material].kind;
    }
    let at = atomicAdd(&waiting.kinds[kind], 1u);
    waiting.list[list_of(kind) + at] = id.x;
}

// Hands out the light of lamps, where nothing is in its way.
@compute @workgroup_size(64)
fn shadow(@builtin(global_invocation_id) id: vec3u) {
    if id.x >= waiting.shadow_rays || is_given_up() {
        return;
    }
    let to_light = shadow_rays[id.x];
    let share = share_through(Ray(to_light.origin, 0.0, to_light.direction, to_light.distance));
    tell_work();
    if share < 0.0 || is_exhausted() {
        paths[to_light.path].surfaces = BROKEN;
    } else if share > 0.0 {
        paths[to_light.path].found += share * to_light.light;
    }
}
