// The triangles of things that glow. To a surface that has chosen one, they are like lamps that
// shine to both sides.

// A triangle, as it looks from a point.
struct SeenTriangle {
    // From the point to its first corner, and from there to the two others.
    first: vec3f,
    to_second: vec3f,
    to_third: vec3f,
    // Upright on it, and twice as long as it is large.
    upright: vec3f,
    solid_angle: f32,
    // In the shape's own space, how far its corners are from the zero there, along each axis.
    farthest: vec3f,
}

fn triangle_from(row: u32, triangle: u32, position: vec3f) -> SeenTriangle {
    let object = objects[row];
    let shape = shapes[object.shape];
    let first = 3u * (shape.first_triangle + triangle);
    let a = points[shape.first_point + triangles[first]].xyz;
    let b = points[shape.first_point + triangles[first + 1u]].xyz;
    let c = points[shape.first_point + triangles[first + 2u]].xyz;
    var seen: SeenTriangle;
    seen.first = to_world_point(object, a) - position;
    // Differences of points in the world would have too few digits, far from its zero.
    seen.to_second = to_world_direction(object, b - a);
    seen.to_third = to_world_direction(object, c - a);
    seen.upright = cross(seen.to_second, seen.to_third);
    seen.farthest = max(abs(a), max(abs(b), abs(c)));

    // After Van Oosterom and Strackee, "The Solid Angle of a Plane Triangle" (1983).
    let second = seen.first + seen.to_second;
    let third = seen.first + seen.to_third;
    let closer = 1.0 / max(vec3f(length(seen.first), length(second), length(third)), vec3f(1e-30));
    let one = closer.x * seen.first;
    let two = closer.y * second;
    let three = closer.z * third;
    let volume = abs(dot(one, cross(closer.y * seen.to_second, closer.z * seen.to_third)));
    let sum = 1.0 + dot(one, two) + dot(two, three) + dot(three, one);
    // Never both zero, for which there is no angle.
    seen.solid_angle = 2.0 * atan2(max(volume, 1e-30), sum);
    return seen;
}

struct OnTriangle {
    // How much its second and third corner count there, as in `Hit`.
    weights: vec2f,
    direction: vec3f,
    distance: f32,
    // How likely this direction was, per solid angle. Zero: there is nothing to see.
    density: f32,
}

fn point_on_triangle(seen: SeenTriangle, u: vec2f) -> OnTriangle {
    let root = sqrt(u.x);
    var weights = vec2f(root * (1.0 - u.y), root * u.y);
    if looks_large(seen) {
        weights = evenly_seen_on_triangle(seen, u);
    }
    let way = seen.first + weights.x * seen.to_second + weights.y * seen.to_third;
    let distance = length(way);
    if distance <= 0.0 {
        return OnTriangle(weights, vec3f(0.0), 0.0, 0.0);
    }
    let direction = way / distance;
    return OnTriangle(weights, direction, distance, triangle_density(seen, direction, distance));
}

// How likely `point_on_triangle` is to choose the direction in which a ray meets the triangle.
fn triangle_density(seen: SeenTriangle, direction: vec3f, distance: f32) -> f32 {
    if looks_large(seen) {
        return 1.0 / seen.solid_angle;
    }
    // Twice as large as it would look from one meter away. For less, there are no numbers.
    let size = abs(dot(direction, seen.upright));
    if size <= 1e-30 {
        return 0.0;
    }
    return 2.0 * distance * distance / size;
}

// Then points are spread evenly over what can be seen of it, and otherwise evenly over the
// triangle itself. That makes little difference for a small one, but rounding would show. Neither
// do the formulas work right in front of it, where it covers half of everything.
fn looks_large(seen: SeenTriangle) -> bool {
    return seen.solid_angle > 3e-4 && seen.solid_angle < 6.2;
}

// After Arvo, "Stratified Sampling of Spherical Triangles" (1995), but without any angles.
fn evenly_seen_on_triangle(seen: SeenTriangle, u: vec2f) -> vec2f {
    let second = seen.first + seen.to_second;
    let third = seen.first + seen.to_third;
    let a = normalize(seen.first);
    let b = normalize(second);
    // Walking from `a` to the third corner, the triangle behind us grows. We stop at `d`, when it
    // has its share of the solid angle.
    let ahead = normalize(third - dot(a, third) * a);
    let half_angle = 0.5 * u.x * seen.solid_angle;
    let volume = abs(dot(a, cross(b, ahead)));
    let sine = sin(half_angle);
    // The tangent of half the way.
    let turn = sine * (1.0 + dot(a, b)) / (volume * cos(half_angle) - dot(b, ahead) * sine);
    let d = ((1.0 - turn * turn) * a + 2.0 * turn * ahead) / (1.0 + turn * turn);
    // Then from `b` some way towards `d`. All slices of the triangle that start at `b` are thin,
    // and their area grows with 1 minus the cosine of how long they are.
    let apart = d - b;
    let all = 0.5 * dot(apart, apart);
    let below_one = u.y * all;
    let aside = apart + all * b;
    let direction = (1.0 - below_one) * b + sqrt(below_one * (2.0 - below_one)) * aside / max(length(aside), 1e-30);
    // Where that meets the triangle.
    let weights = max(vec3f(
        dot(direction, cross(second, third)),
        dot(direction, cross(third, seen.first)),
        dot(direction, cross(seen.first, second)),
    ) * sign(dot(seen.first, seen.upright)), vec3f(0.0));
    let sum = weights.x + weights.y + weights.z;
    return select(vec2f(1.0 / 3.0), weights.yz / sum, sum > 0.0);
}
