// Lights with a form. They never cast shadows.
//
// Their light is found in two ways: by choosing a point on a light and asking whether it
// is in sight, and by following a ray that happens to cross a light. Both have to agree
// for every form.

struct Light {
    // Of a sun: the unit direction to it.
    center: vec3f,
    // One of the forms below.
    form: u32,
    // Flat lights: unit directions of the sides, and how long they are. The light shines to
    // the side of cross(up, right). A tube runs along `right`, and `width` is its length.
    right: vec3f,
    width: f32,
    up: vec3f,
    height: f32,
    radiance: vec3f,
    // Of a ball or a tube. Of a sun: the size of the cone it covers.
    radius: f32,
    // Where a beam points to, or zero for light that is the same in all directions.
    axis: vec3f,
    focus: f32,
    focus_tint: vec3f,
    // Angles between the axis and the light that leaves: the beam begins to fade here,
    fades_from: f32,
    // and ends here.
    ends_at: f32,
    seen_by_camera: u32,
    // The light's name, in two parts.
    index: u32,
    serial: u32,
}

const RECTANGLE = 0u;
const DISK = 1u;
const BALL = 2u;
const TUBE = 3u;
const SUN = 4u;

struct Towards {
    direction: vec3f,
    distance: f32,
    // How likely this direction was, per solid angle. Zero: there is nothing to see.
    density: f32,
}

const NOT_IN_SIGHT = Towards(vec3f(0.0), 0.0, 0.0);

// A direction to the light, by chance. It comes with the density of its directions, which
// is close to the same for all of them wherever the form allows it.
fn point_on_light(light: Light, position: vec3f, u: vec2f) -> Towards {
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
        default: {
            return point_on_rectangle(light, position, u);
        }
    }
}

// How far along a ray it crosses the light, coming from where the light shines. Negative
// when it does not. A sun is FARTHEST away, beyond all limits of the ray.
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
        default: {
            distance = cross_flat(light, ray);
        }
    }
    return select(-1.0, distance, distance > ray.t_min && distance < ray.t_max);
}

// How likely `point_on_light` is to choose the direction in which a ray crosses the light.
fn light_density(light: Light, position: vec3f, direction: vec3f, distance: f32) -> f32 {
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
        default: {
            return rectangle_density(light, position, direction, distance);
        }
    }
}

// How bright a light looks to a ray that arrives on it in this direction. The rules are
// those of USD's `ShapingAPI`.
fn radiance_against(light: Light, direction: vec3f) -> vec3f {
    if all(light.axis == vec3f(0.0)) {
        return light.radiance;
    }
    // Light travels against the ray.
    let along = -dot(direction, light.axis);
    let off_axis = atan2(length(cross(direction, light.axis)), along);
    if off_axis > light.ends_at {
        return vec3f(0.0);
    }
    var radiance = light.radiance;
    if off_axis > light.fades_from {
        radiance *= 1.0 - smoothstep(light.fades_from, light.ends_at, off_axis);
    }
    if light.focus > 0.0 {
        let share = pow(abs(along) / length(direction), light.focus);
        radiance *= mix(light.focus_tint, vec3f(1.0), share);
    }
    return radiance;
}
