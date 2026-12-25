// Where rays stop in a scene in which some surfaces have holes: leaves cut out with a
// picture, nets, veils. A veil that is there to a third has holes as well, only too fine to
// see. Rays go through holes as if there was nothing, so that is no bounce.

// All that matters here about how a surface looks.
struct Look {
    opacity: f32,
}

// The steps that are run here set nothing but the opacity.
fn put(look: ptr<function, Look>, side: f32, setting: u32, value: vec4f) {
    (*look).opacity = value.x;
}

// How much of the surface is there, where the ray meets it.
fn opacity_at(ray: Ray, hit: Hit) -> f32 {
    let material = materials[objects[hit.object].material];
    var look = Look(material.settings.geometry_opacity);
    if material.hole_step_count > 0u {
        let first = material.first_step + material.step_count;
        run_network(first, material.hole_step_count, surface_at(ray, hit), &look);
    }
    return clamp(look.opacity, 0.0, 1.0);
}

// So many surfaces a ray can go through. The next one stops it, whatever it is. The same as
// what we allow Cycles.
const MOST_HOLES = 64u;

// The first surface that stops the ray. With one `chance` for all of them, each stops the
// share of rays that it should: it is as if one long ruler was cut into pieces.
fn stop_of(ray: Ray, chance: f32) -> Hit {
    var rest = ray;
    var share = 1.0;
    var hit = closest_hit(rest);
    for (var i = 0u; i < MOST_HOLES && hit.gave_up == 0u && hit.distance >= 0.0; i++) {
        share *= 1.0 - opacity_at(ray, hit);
        if chance >= share {
            break;
        }
        rest.t_min = beyond(hit);
        hit = closest_hit(rest);
    }
    return hit;
}

// Where to look on after a surface. The same ray always meets a triangle at exactly the same
// distance, so the next larger number is enough.
fn beyond(hit: Hit) -> f32 {
    return max(bitcast<f32>(bitcast<u32>(hit.distance) + 1u), 1e-30);
}

// What the camera sees along a line of sight: the surface that hides more than half of what
// is behind it, together with those before it.
fn seen_along(ray: Ray) -> Hit {
    return stop_of(ray, 0.5);
}

// What a path meets next.
fn next_stop(path: Path) -> Hit {
    let purpose = ROLLS_PER_SURFACE * surfaces_met(path) + ROLL_WAY_THROUGH;
    return stop_of(ray_of(path), roll(dice_of(path.pixel), purpose).y);
}

// Which share of the light gets from one end of a ray to the other. Negative: the search
// was cut short.
fn share_through(ray: Ray) -> f32 {
    var rest = ray;
    var share = 1.0;
    for (var i = 0u; i <= MOST_HOLES; i++) {
        let hit = closest_hit(rest);
        if hit.gave_up == 1u {
            return -1.0;
        }
        if hit.distance < 0.0 {
            return share;
        }
        share *= 1.0 - opacity_at(ray, hit);
        if share <= 0.0 {
            return 0.0;
        }
        rest.t_min = beyond(hit);
    }
    return 0.0;
}
