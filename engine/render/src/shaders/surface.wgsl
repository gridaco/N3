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

fn surface_at(ray: Ray, hit: Hit) -> Surface {
    let object = objects[hit.object];
    let shape = shapes[object.shape];
    if (hit.triangle & CURVE) != 0u {
        return on_curve(ray, hit, object, shape);
    }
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
    surface.rounding = rounding_of(object, max(abs(a), max(abs(b), abs(c))));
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

// The hit belongs to a ball along the segment. Reconstruct its position
// there, so rounding the distance from the camera cannot bury the next ray.
fn on_curve(ray: Ray, hit: Hit, object: PlacedObject, shape: Shape) -> Surface {
    let index = (hit.triangle & ~CURVE) - shape.first_point;
    let a = points[shape.first_point + index];
    let b = points[shape.first_point + index + 1u];
    let ball = mix(a, b, hit.weights.x);
    var radial = facing_in(u32(hit.weights.y));
    // Quantizing a normal must not move the reconstructed point into a
    // tapered strand. The slope fixes its component along the axis exactly.
    let span = b.xyz - a.xyz;
    let change = a.w - b.w;
    if hit.weights.x > 0.0 && hit.weights.x < 1.0 && dot(span, span) > change * change {
        let axis = normalize(span);
        let slope = change / length(span);
        let across = radial - dot(radial, axis) * axis;
        if dot(across, across) > 0.0 {
            radial = slope * axis + sqrt(max(0.0, 1.0 - slope * slope)) * normalize(across);
        }
    }
    let p = ball.xyz + ball.w * radial;
    let outside = normalize(to_world_normal(object, radial));
    var surface: Surface;
    surface.position = to_world_point(object, p);
    surface.rounding = rounding_of(object, max(abs(a.xyz), abs(b.xyz)) + ball.w);
    surface.side = select(-1.0, 1.0, dot(outside, ray.direction) < 0.0);
    surface.facing = surface.side * outside;
    surface.normal = surface.facing;
    surface.object = hit.object;
    surface.triangle = hit.triangle;
    surface.corners = vec3u(index, index + 1u, index);
    surface.weights = vec3f(1.0 - hit.weights.x, hit.weights.x, 0.0);
    return surface;
}

// The place on the shape when its points begin there, in the shape's own space.
fn place_among(first_point: u32, surface: Surface) -> vec3f {
    return surface.weights.x * points[first_point + surface.corners.x].xyz
        + surface.weights.y * points[first_point + surface.corners.y].xyz
        + surface.weights.z * points[first_point + surface.corners.z].xyz;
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

// A start for the next ray that is clear of the triangle it leaves, on the side of
// `direction`.
fn leave(surface: Surface, direction: vec3f) -> vec3f {
    let away = select(-surface.facing, surface.facing, dot(direction, surface.facing) > 0.0);
    // The search rounds about as often as `surface_at`, and also turns the ray into the
    // shape's own space. A micrometer is enough where all numbers are small.
    // A fiber BSDF already includes every crossing of this strand. Launch
    // transmitted paths and shadow rays on the opposite side of its section.
    if (surface.triangle & CURVE) != 0u && dot(direction, surface.facing) < 0.0 {
        let object = objects[surface.object];
        if materials[object.material].kind == HAIR {
            return leave_fiber(surface, object, direction);
        }
    }
    return surface.position + clearance(surface) * away;
}

// Leave from the section that faces the outgoing ray. Mirroring the point
// through the ball center would put it inside a taper. At a steep enough
// angle even the far side faces away, so the ray comes out through an end.
fn leave_fiber(surface: Surface, object: PlacedObject, direction: vec3f) -> vec3f {
    let x = object.to_world[0].xyz;
    let y = object.to_world[1].xyz;
    let z = object.to_world[2].xyz;
    let inverse = mat3x3f(cross(y, z), cross(z, x), cross(x, y));
    let d = normalize(inverse * direction) * sign(dot(x, inverse[0]));
    let i = surface.triangle & ~CURVE;
    let a = points[i];
    let b = points[i + 1u];
    let span = b.xyz - a.xyz;
    let change = a.w - b.w;
    var ball = select(a, b, dot(d, span) > change);
    var radial = d;
    if dot(span, span) > change * change {
        let axis = normalize(span);
        let slope = change / length(span);
        let across = d - dot(d, axis) * axis;
        if dot(across, across) > 1e-12 {
            let side = slope * axis + sqrt(max(0.0, 1.0 - slope * slope)) * normalize(across);
            if dot(side, d) > 0.0 {
                radial = side;
                ball = mix(a, b, surface.weights.y);
            }
        }
    }
    let exit = to_world_point(object, ball.xyz + ball.w * radial);
    return exit + clearance(surface) * normalize(to_world_normal(object, radial));
}

fn clearance(surface: Surface) -> f32 {
    return max(16.0 * surface.rounding, 1e-6);
}
