// Lights with a form. They never cast shadows.

struct Light {
    center: vec3f,
    width: f32,
    // Unit directions of the sides. The light shines to the side of cross(up, right).
    right: vec3f,
    height: f32,
    up: vec3f,
    seen_by_camera: u32,
    radiance: vec3f,
    // The light's name, in two parts.
    index: u32,
    serial: u32,
}

fn shining_side(light: Light) -> vec3f {
    return cross(light.up, light.right);
}

// How far along the ray it crosses the light, coming from the side that shines.
// Negative when it does not.
fn cross_light(light: Light, origin: vec3f, direction: vec3f) -> f32 {
    let normal = shining_side(light);
    let approach = dot(direction, normal);
    if approach >= 0.0 {
        return -1.0;
    }
    let distance = dot(light.center - origin, normal) / approach;
    let local = origin + distance * direction - light.center;
    let at = vec2f(dot(local, light.right), dot(local, light.up));
    let inside = all(abs(at) <= 0.5 * vec2f(light.width, light.height));
    return select(-1.0, distance, inside && distance > 0.0);
}

// A light as seen from a point: the piece of the sphere of directions it covers. After
// Ureña, Fajardo and King, "An Area-Preserving Parametrization for Spherical Rectangles"
// (2013). Angles come from arcsines, as in Blender's Cycles, because the paper's arccosines
// lose all their digits when the light is far away.
struct SeenRectangle {
    // Edges along `right` and `up`, relative to the point.
    low: vec2f,
    high: vec2f,
    // How far in front of the light the point is. Zero or less: behind it.
    height: f32,
    // Sines of the angles of the planes through the lower and the upper edge.
    lower: f32,
    upper: f32,
    turn: f32,
    solid_angle: f32,
}

// Below this solid angle, rounding would show in the formulas. The light then looks so
// small and flat that points spread evenly over it do just as well.
const SMALL_SOLID_ANGLE = 1e-4;

fn seen_from(light: Light, position: vec3f) -> SeenRectangle {
    var seen: SeenRectangle;
    let to_center = light.center - position;
    seen.height = -dot(to_center, shining_side(light));
    let middle = vec2f(dot(to_center, light.right), dot(to_center, light.up));
    seen.low = middle - 0.5 * vec2f(light.width, light.height);
    seen.high = middle + 0.5 * vec2f(light.width, light.height);
    if seen.height <= 0.0 {
        return seen;
    }
    let low = seen.low / sqrt(seen.low * seen.low + seen.height * seen.height);
    let high = seen.high / sqrt(seen.high * seen.high + seen.height * seen.height);
    let right_below = asin(clamp(low.y * high.x, -1.0, 1.0));
    let right_above = asin(clamp(-high.x * high.y, -1.0, 1.0));
    let left_above = asin(clamp(high.y * low.x, -1.0, 1.0));
    let left_below = asin(clamp(-low.x * low.y, -1.0, 1.0));
    seen.lower = low.y;
    seen.upper = high.y;
    seen.turn = left_above + left_below;
    seen.solid_angle = -(right_below + right_above + left_above + left_below);
    return seen;
}

struct Towards {
    direction: vec3f,
    distance: f32,
    // How likely this direction was, per solid angle. Zero: there is nothing to see.
    density: f32,
}

// A direction to the light, spread evenly over what can be seen of it.
fn point_on_light(light: Light, position: vec3f, u: vec2f) -> Towards {
    let seen = seen_from(light, position);
    if seen.height <= 0.0 {
        return Towards(vec3f(0.0), 0.0, 0.0);
    }
    var at = mix(seen.low, seen.high, u);
    if seen.solid_angle > SMALL_SOLID_ANGLE {
        at = evenly_seen(seen, u);
    }
    let offset = at.x * light.right + at.y * light.up - seen.height * shining_side(light);
    let distance = length(offset);
    let direction = offset / distance;
    return Towards(direction, distance, density_of(seen, light, -dot(direction, shining_side(light)), distance));
}

fn evenly_seen(seen: SeenRectangle, u: vec2f) -> vec2f {
    let angle = u.x * seen.solid_angle + seen.turn;
    let slope = (seen.upper - cos(angle) * seen.lower) / sin(angle);
    let size = min(1.0 / sqrt(slope * slope + seen.lower * seen.lower), 1.0);
    let cosine = select(-size, size, slope > 0.0);
    let x = clamp(cosine * seen.height / sqrt(max(1.0 - cosine * cosine, 1e-14)), seen.low.x, seen.high.x);
    let squared = x * x + seen.height * seen.height;
    let low = seen.low.y / sqrt(squared + seen.low.y * seen.low.y);
    let high = seen.high.y / sqrt(squared + seen.high.y * seen.high.y);
    let sine = mix(low, high, u.y);
    let rest = 1.0 - sine * sine;
    let y = select(seen.high.y, sine * sqrt(squared / rest), rest > 1e-6);
    return vec2f(x, clamp(y, seen.low.y, seen.high.y));
}

fn density_of(seen: SeenRectangle, light: Light, cosine: f32, distance: f32) -> f32 {
    if seen.solid_angle > SMALL_SOLID_ANGLE {
        return 1.0 / seen.solid_angle;
    }
    return distance * distance / (max(cosine, 1e-7) * light.width * light.height);
}

// How likely `point_on_light` is to choose the direction in which a ray crosses the light.
fn light_density(light: Light, origin: vec3f, direction: vec3f, distance: f32) -> f32 {
    let seen = seen_from(light, origin);
    return density_of(seen, light, -dot(direction, shining_side(light)), distance);
}
