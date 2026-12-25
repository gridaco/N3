// Where a ray met the scene, and what the surface is like there.

struct Surface {
    position: vec3f,
    // Upright on the triangle, on the side the ray came from.
    facing: vec3f,
    // The smooth normal the maker of the shape gave it, on the same side.
    normal: vec3f,
    // 1 where the ray came from outside, and -1 where it came from inside.
    side: f32,
    // How far off `position` may be, in meters.
    rounding: f32,
    // Where that is on the shape: the points of the triangle, and how much each counts.
    object: u32,
    triangle: u32,
    corners: vec3u,
    weights: vec3f,
}

// How much a single rounding changes a number, at most.
const ROUNDING = 1.1920929e-7;

fn surface_at(ray: Ray, hit: Hit) -> Surface {
    let object = objects[hit.object];
    let shape = shapes[object.shape];
    let first = 3u * (shape.first_triangle + hit.triangle);
    let corners = vec3u(triangles[first], triangles[first + 1u], triangles[first + 2u]);
    let a = points[shape.first_point + corners.x].xyz;
    let b = points[shape.first_point + corners.y].xyz;
    let c = points[shape.first_point + corners.z].xyz;
    // Never quite on an edge. In a corner of a room, rounding could otherwise put the
    // point behind the next wall, and light would leak in from outside.
    var weights = max(vec3f(1.0 - hit.weights.x - hit.weights.y, hit.weights), vec3f(1e-5));
    weights /= weights.x + weights.y + weights.z;

    var surface: Surface;
    surface.object = hit.object;
    surface.triangle = hit.triangle;
    surface.corners = corners;
    surface.weights = weights;
    // Closer to the triangle than walking along the ray would be.
    surface.position = to_world_point(object, weights.x * a + weights.y * b + weights.z * c);
    // Every coordinate is a sum. What counts is how large its parts are: far from the
    // shape's own zero they can be huge, even when the sum is small.
    let farthest = vec4f(max(abs(a), max(abs(b), abs(c))), 1.0);
    let parts = vec3f(
        dot(abs(object.to_world[0]), farthest),
        dot(abs(object.to_world[1]), farthest),
        dot(abs(object.to_world[2]), farthest),
    );
    surface.rounding = ROUNDING * max(parts.x, max(parts.y, parts.z));
    let outside = normalize(to_world_normal(object, cross(b - a, c - a)));
    surface.side = select(-1.0, 1.0, dot(outside, ray.direction) < 0.0);
    surface.facing = surface.side * outside;
    surface.normal = surface.facing;
    if shape.normals.spread != SPREAD_NONE {
        let normal = surface.side * to_world_normal(object, given_normal(shape, surface));
        // Neighbors that point against each other can cancel out.
        if dot(normal, normal) > 0.0 {
            surface.normal = normalize(normal);
        }
    }
    return surface;
}

// The normal in the shape's own space, not of length one.
fn given_normal(shape: Shape, surface: Surface) -> vec3f {
    let at = shape.normals.first_word + places(shape.normals.spread, surface);
    return surface.weights.x * direction_from(words[at.x])
        + surface.weights.y * direction_from(words[at.y])
        + surface.weights.z * direction_from(words[at.z]);
}

// Which three of a shape's values belong to the corners of the triangle.
fn places(spread: u32, surface: Surface) -> vec3u {
    switch spread {
        case SPREAD_TRIANGLES: {
            return vec3u(surface.triangle);
        }
        case SPREAD_POINTS: {
            return surface.corners;
        }
        case SPREAD_CORNERS: {
            return 3u * surface.triangle + vec3u(0u, 1u, 2u);
        }
        default: {
            return vec3u(0u);
        }
    }
}

// Undoes `pack_direction` in `scene/tables.rs`.
fn direction_from(word: u32) -> vec3f {
    if word == 0x80008000u {
        return vec3f(0.0);
    }
    return unfolded(max(vec2f(bitcast<vec2i>(vec2u(word << 16u, word)) >> vec2u(16u)) / 32767.0, vec2f(-1.0)));
}

// The direction to a point on an octahedron that was unfolded into a square.
fn unfolded(p: vec2f) -> vec3f {
    var direction = vec3f(p, 1.0 - abs(p.x) - abs(p.y));
    if direction.z < 0.0 {
        let side = select(vec2f(-1.0), vec2f(1.0), p >= vec2f(0.0));
        direction = vec3f((1.0 - abs(p.yx)) * side, direction.z);
    }
    return normalize(direction);
}

// A start for the next ray that is clear of the triangle it leaves, on the side of
// `direction`.
fn leave(surface: Surface, direction: vec3f) -> vec3f {
    let away = select(-surface.facing, surface.facing, dot(direction, surface.facing) > 0.0);
    // The search rounds about as often as `surface_at`, and also turns the ray into the
    // shape's own space. A micrometer is enough where all numbers are small.
    return surface.position + max(16.0 * surface.rounding, 1e-6) * away;
}
