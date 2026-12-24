// Where rays stop in a scene whose surfaces are all solid. `holes.wgsl` is for the others.

// What the camera sees along a line of sight.
fn seen_along(ray: Ray) -> Hit {
    return closest_hit(ray);
}

// What a path meets next.
fn next_stop(path: Path) -> Hit {
    return closest_hit(ray_of(path));
}

// Which share of the light gets from one end of a ray to the other. Negative: the search
// was cut short.
fn share_through(ray: Ray) -> f32 {
    let hit = any_hit(ray);
    if hit.gave_up == 1u {
        return -1.0;
    }
    return select(0.0, 1.0, hit.distance < 0.0);
}
