// The trees over the triangles of shapes that glow. `light_tree.wgsl` goes down in them as well, and
// asks here how much light the triangles on a branch seem to give.

// How much the triangles of an object grow in the world.
struct Growth {
    // Turns what stands upright on a triangle, and makes it longer by this much.
    sides: mat3x3f,
    // On average, for triangles that face everywhere.
    mean: f32,
}

// Only their shares count, so the most that one grows is about 1.
fn growth_of(object: u32) -> Growth {
    let placed = objects[object];
    var sides = mat3x3f(
        to_world_normal(placed, vec3f(1.0, 0.0, 0.0)),
        to_world_normal(placed, vec3f(0.0, 1.0, 0.0)),
        to_world_normal(placed, vec3f(0.0, 0.0, 1.0)),
    );
    let largest = max(abs(sides[0]), max(abs(sides[1]), abs(sides[2])));
    sides = sides * (1.0 / max(largest.x, max(largest.y, largest.z)));
    let squares = dot(sides[0], sides[0]) + dot(sides[1], sides[1]) + dot(sides[2], sides[2]);
    return Growth(sides, sqrt(squares / 3.0));
}

// Like `light_from_branch`, in the tree over the triangles of an object.
fn light_from_triangles(branch: LightNode, node: u32, object: u32, growth: Growth, receiver: Receiver) -> f32 {
    if branch.after == node + 1u {
        return light_from_triangle(branch, object, growth, receiver);
    }
    // The box in the tree is in the shape's own space.
    let placed = objects[object];
    var box = box_around(branch);
    let half = box.half;
    box.middle = to_world_point(placed, box.middle);
    box.half = vec3f(
        dot(abs(placed.to_world[0].xyz), half),
        dot(abs(placed.to_world[1].xyz), half),
        dot(abs(placed.to_world[2].xyz), half),
    );
    let outside = growth.sides * box.axis;
    let along = length(outside);
    box.light *= mix(growth.mean, along, max(box.turn, 0.0));
    if along > 0.0 {
        box.axis = outside / along;
    }
    box.least_leaving = LEAVING_BACK;
    return light_from_box(box, receiver);
}

// A box would say little about a triangle to somebody close by, and least of all to a surface of
// the same shape.
fn light_from_triangle(leaf: LightNode, object: u32, growth: Growth, receiver: Receiver) -> f32 {
    let seen = triangle_from(object, leaf.what, receiver.position);
    var heights = vec3f(dot(seen.first, receiver.facing));
    heights += vec3f(0.0, dot(seen.to_second, receiver.facing), dot(seen.to_third, receiver.facing));
    if receiver.is_open {
        heights = abs(heights);
    }
    let highest = max(heights.x, max(heights.y, heights.z));
    let size = length(seen.upright);
    if highest <= 0.0 || size <= 0.0 {
        return 0.0;
    }
    let height = (heights.x + heights.y + heights.z) / 3.0;
    let away = length(seen.first + (seen.to_second + seen.to_third) / 3.0);
    let arriving = min(0.5 * (highest + max(height, 0.0)) / max(away, 1e-15), 1.0);
    let outside = growth.sides * direction_from(leaf.axis);
    let leaving = select(1.0, LEAVING_BACK, dot(seen.first, outside) > 0.0);
    // Its light, for as much of it as can be seen.
    return leaf.light * length(outside) * arriving * leaving * seen.solid_angle / (0.5 * size);
}

// Triangles shine to both sides. But most shapes are closed, and then nobody sees the back of one:
// there are others in front of it. For the rest, this much is enough.
const LEAVING_BACK = 0.25;
