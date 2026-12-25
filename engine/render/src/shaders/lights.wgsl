// Lights with a form. They never cast shadows.
//
// Their light is found in two ways: by choosing a point on a light and asking whether it
// is in sight, and by following a ray that happens to cross a light. Both have to agree
// for every form.

struct Towards {
    direction: vec3f,
    distance: f32,
    // How likely this direction was, per solid angle. Zero: there is nothing to see.
    density: f32,
}

const NOT_IN_SIGHT = Towards(vec3f(0.0), 0.0, 0.0);

// A direction to the light, by chance. It comes with the density of its directions, which
// is close to the same for all of them wherever the form allows it.
fn point_on_light(light: Light, receiver: Receiver, u: vec2f) -> Towards {
    let position = receiver.position;
    switch light.form {
        case DISK: {
            return point_on_disk(light, position, u);
        }
        case BALL: {
            return point_on_ball(light, position, u);
        }
        case TUBE: {
            return point_on_tube(light, position, u);
        }
        case SUN: {
            return point_on_sun(light, u);
        }
        case DOME: {
            return point_on_dome(light, receiver, u);
        }
        default: {
            return point_on_rectangle(light, position, u);
        }
    }
}

// How far along a ray it crosses the light, coming from where the light shines. Negative
// when it does not. Suns and domes are FARTHEST away, beyond all limits of the ray.
fn cross_light(light: Light, ray: Ray) -> f32 {
    var distance = -1.0;
    switch light.form {
        case BALL: {
            distance = cross_ball(light, ray);
        }
        case TUBE: {
            distance = cross_tube(light, ray);
        }
        case SUN: {
            return cross_sun(light, ray);
        }
        case DOME: {
            return FARTHEST;
        }
        default: {
            distance = cross_flat(light, ray);
        }
    }
    return select(-1.0, distance, distance > ray.t_min && distance < ray.t_max);
}

// How likely `point_on_light` is to choose the direction in which a ray crosses the light.
fn light_density(light: Light, receiver: Receiver, direction: vec3f, distance: f32) -> f32 {
    let position = receiver.position;
    switch light.form {
        case DISK: {
            return disk_density(light, direction, distance);
        }
        case BALL: {
            return ball_density(light, position);
        }
        case TUBE: {
            return tube_density(light, position, direction, distance);
        }
        case SUN: {
            return cone_density(light.radius);
        }
        case DOME: {
            return dome_density(light, receiver, direction);
        }
        default: {
            return rectangle_density(light, position, direction, distance);
        }
    }
}

// How much to trust a sample of a light that was found in one way, when the other could have found
// it, too. They come with their densities.
fn trust_in(light: Light, own: f32, other: f32) -> f32 {
    if light.form != DOME || own <= 0.0 {
        return trust(own, other);
    }
    // The tables of a sky leave to the surface what that finds well by itself, so the two of them
    // are more equal. Of all powers between one and two, this one is never far from the best, with
    // skies of many kinds, matte and rough surfaces, and with or without a wall in the way.
    let ratio = other / own;
    return 1.0 / (1.0 + ratio * sqrt(ratio));
}

// How bright a light looks to a ray that arrives on it in this direction. The rules are
// those of USD's `ShapingAPI`.
fn radiance_against(light: Light, direction: vec3f) -> vec3f {
    var radiance = light.radiance;
    if light.form == DOME {
        radiance *= color_of_dome(light, direction);
    }
    if all(light.axis == vec3f(0.0)) {
        return radiance;
    }
    // Light travels against the ray.
    let along = -dot(direction, light.axis);
    let off_axis = atan2(length(cross(direction, light.axis)), along);
    if off_axis > light.ends_at {
        return vec3f(0.0);
    }
    if off_axis > light.fades_from {
        radiance *= 1.0 - smoothstep(light.fades_from, light.ends_at, off_axis);
    }
    if light.focus > 0.0 {
        let share = pow(abs(along) / length(direction), light.focus);
        radiance *= mix(light.focus_tint, vec3f(1.0), share);
    }
    return radiance;
}
