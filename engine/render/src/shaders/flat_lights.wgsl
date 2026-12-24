// Rectangles and disks. Both shine to one side.

fn shining_side(light: Light) -> vec3f {
    return cross(light.up, light.right);
}

fn cross_flat(light: Light, ray: Ray) -> f32 {
    let normal = shining_side(light);
    let approach = dot(ray.direction, normal);
    if approach >= 0.0 {
        return -1.0;
    }
    let distance = dot(light.center - ray.origin, normal) / approach;
    let local = ray.origin + distance * ray.direction - light.center;
    // From -1 to 1 between opposite edges.
    let at = 2.0 * vec2f(dot(local, light.right), dot(local, light.up)) / vec2f(light.width, light.height);
    let farthest = select(max(abs(at.x), abs(at.y)), dot(at, at), light.form == DISK);
    return select(-1.0, distance, farthest <= 1.0);
}

// A rectangle as seen from a point: the piece of the sphere of directions it covers. After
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

// Spread evenly over what can be seen of the rectangle.
fn point_on_rectangle(light: Light, position: vec3f, u: vec2f) -> Towards {
    let seen = seen_from(light, position);
    if seen.height <= 0.0 {
        return NOT_IN_SIGHT;
    }
    var at = mix(seen.low, seen.high, u);
    if seen.solid_angle > SMALL_SOLID_ANGLE {
        at = evenly_seen(seen, u);
    }
    let offset = at.x * light.right + at.y * light.up - seen.height * shining_side(light);
    let distance = length(offset);
    let direction = offset / distance;
    return Towards(direction, distance, density_of(seen, light, direction, distance));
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

fn density_of(seen: SeenRectangle, light: Light, direction: vec3f, distance: f32) -> f32 {
    if seen.solid_angle > SMALL_SOLID_ANGLE {
        return 1.0 / seen.solid_angle;
    }
    return density_over(light.width * light.height, light, direction, distance);
}

fn rectangle_density(light: Light, position: vec3f, direction: vec3f, distance: f32) -> f32 {
    return density_of(seen_from(light, position), light, direction, distance);
}

// Points spread evenly over an area, seen as directions.
fn density_over(area: f32, light: Light, direction: vec3f, distance: f32) -> f32 {
    let cosine = max(-dot(direction, shining_side(light)), 1e-7);
    return distance * distance / (cosine * area);
}

// Spread evenly over the disk itself. Spreading the directions instead takes long formulas,
// and only makes a difference close to a large disk.
fn point_on_disk(light: Light, position: vec3f, u: vec2f) -> Towards {
    let at = 0.5 * vec2f(light.width, light.height) * on_disk(u);
    let offset = light.center - position + at.x * light.right + at.y * light.up;
    if dot(offset, shining_side(light)) >= 0.0 {
        return NOT_IN_SIGHT;
    }
    let distance = length(offset);
    let direction = offset / distance;
    return Towards(direction, distance, disk_density(light, direction, distance));
}

fn disk_density(light: Light, direction: vec3f, distance: f32) -> f32 {
    return density_over(PI / 4.0 * light.width * light.height, light, direction, distance);
}
