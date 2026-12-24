// Where a ray met the scene, and what the surface is like there.

struct Surface {
    position: vec3f,
    // Upright on the triangle, on the side the ray came from.
    facing: vec3f,
    // The smooth normal the maker of the shape gave it, on the same side.
    normal: vec3f,
    base_color: vec3f,
}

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
    // Closer to the triangle than walking along the ray would be.
    surface.position = to_world_point(object, weights.x * a + weights.y * b + weights.z * c);
    let outside = normalize(to_world_normal(object, cross(b - a, c - a)));
    let side = select(-1.0, 1.0, dot(outside, ray.direction) < 0.0);
    surface.facing = side * outside;
    surface.normal = surface.facing;
    if shape.normals.spread != SPREAD_NONE {
        let at = places(shape.normals, hit.triangle, corners);
        let given = weights.x * direction_from(words[shape.normals.first_word + at.x])
            + weights.y * direction_from(words[shape.normals.first_word + at.y])
            + weights.z * direction_from(words[shape.normals.first_word + at.z]);
        let normal = side * to_world_normal(object, given);
        // Neighbors that point against each other can cancel out.
        if dot(normal, normal) > 0.0 {
            surface.normal = normalize(normal);
        }
    }
    let material = materials[object.material];
    surface.base_color = material.base_color;
    if material.uses_shape_color == 1u && shape.colors.spread != SPREAD_NONE {
        let at = places(shape.colors, hit.triangle, corners);
        surface.base_color = weights.x * color_at(shape.colors, at.x)
            + weights.y * color_at(shape.colors, at.y)
            + weights.z * color_at(shape.colors, at.z);
    }
    return surface;
}

// Which three values belong to the corners of a triangle.
fn places(values: Values, triangle: u32, corners: vec3u) -> vec3u {
    switch values.spread {
        case SPREAD_TRIANGLES: {
            return vec3u(triangle);
        }
        case SPREAD_POINTS: {
            return corners;
        }
        case SPREAD_CORNERS: {
            return 3u * triangle + vec3u(0u, 1u, 2u);
        }
        default: {
            return vec3u(0u);
        }
    }
}

fn color_at(values: Values, place: u32) -> vec3f {
    let first = values.first_word + 3u * place;
    return bitcast<vec3f>(vec3u(words[first], words[first + 1u], words[first + 2u]));
}

// Undoes `pack_direction` in `scene/tables.rs`.
fn direction_from(word: u32) -> vec3f {
    if word == 0x80008000u {
        return vec3f(0.0);
    }
    let p = max(vec2f(bitcast<vec2i>(vec2u(word << 16u, word)) >> vec2u(16u)) / 32767.0, vec2f(-1.0));
    var direction = vec3f(p, 1.0 - abs(p.x) - abs(p.y));
    if direction.z < 0.0 {
        let side = select(vec2f(-1.0), vec2f(1.0), p >= vec2f(0.0));
        direction = vec3f((1.0 - abs(p.yx)) * side, direction.z);
    }
    return normalize(direction);
}

// A start for the next ray that is clear of the triangle it leaves, on the side of
// `direction`. After Wächter and Binder, "A Fast and Robust Method for Avoiding
// Self-Intersection" (Ray Tracing Gems, 2019): far from the origin it moves by a few
// steps of the number format, near the origin by a fixed small length.
fn leave(surface: Surface, direction: vec3f) -> vec3f {
    let away = select(-surface.facing, surface.facing, dot(direction, surface.facing) > 0.0);
    let steps = vec3i(256.0 * away);
    let p = surface.position;
    let stepped = bitcast<vec3f>(bitcast<vec3i>(p) + select(steps, -steps, p < vec3f(0.0)));
    return select(stepped, p + away / 65536.0, abs(p) < vec3f(1.0 / 32.0));
}
