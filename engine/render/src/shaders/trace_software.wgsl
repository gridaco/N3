// Ray search in ordinary shader code: one box tree over the placed objects, and one
// inside each shape. `trace/software.rs` builds them.

struct TreeNode {
    low: vec3f,
    // Leaf: how many items it holds. Zero: an inner node.
    count: u32,
    high: vec3f,
    // Leaf: its first item. Inner node: the first of its two children, which are
    // neighbors.
    first: u32,
}

// What a leaf of the object tree holds.
struct PlacedShape {
    // World to shape, three rows.
    to_shape: array<vec4f, 3>,
    object: u32,
    // The first node of the shape's tree.
    root: u32,
    padding: vec2u,
}

// What the leaves of the shapes' trees hold.
struct LeafTriangle {
    a: vec3f,
    // Counted from the shape's first.
    index: u32,
    b: vec3f,
    padding_b: u32,
    c: vec3f,
    padding_c: u32,
}

@group(0) @binding(0) var<storage, read> object_tree: array<TreeNode>;
@group(0) @binding(1) var<storage, read> placed_shapes: array<PlacedShape>;
@group(0) @binding(2) var<storage, read> shape_trees: array<TreeNode>;
@group(0) @binding(3) var<storage, read> leaf_triangles: array<LeafTriangle>;

// As many levels as both trees together may have. The host builds no deeper ones.
const STACK = 96u;
// No search in a sound tree comes near this. It only makes sure that every search ends,
// because one that does not would freeze the computer.
const MOST_STEPS = 65536u;
// The most triangles in one leaf.
const LEAF = 8u;
const MISSED = 3.4028234e38;

fn closest_hit(ray: Ray) -> Hit {
    return search_trees(ray, false);
}

// The first thing found in the ray's way, not necessarily the closest.
fn any_hit(ray: Ray) -> Hit {
    return search_trees(ray, true);
}

fn search_trees(ray: Ray, any: bool) -> Hit {
    var best = NOTHING_MET;
    var t_max = ray.t_max;
    var node = object_tree[0];
    if node.count == 0u && node.first == 0u {
        return best;
    }
    // Nodes to come back to.
    var stack: array<u32, STACK>;
    var height = 0u;

    // Inside a shape, the ray is measured in the shape's own space. Distances stay the
    // same, because the direction keeps its new length.
    var inside = false;
    var entered_at = 0u;
    var object = 0u;
    var origin = ray.origin;
    var inverse = safe_inverse(ray.direction);
    var shear: Shear;

    for (var step = 0u; step < MOST_STEPS; step++) {
        if node.count == 0u {
            let one = tree_node(inside, node.first);
            let two = tree_node(inside, node.first + 1u);
            let to_one = distance_to_box(one, origin, inverse, ray.t_min, t_max);
            let to_two = distance_to_box(two, origin, inverse, ray.t_min, t_max);
            if min(to_one, to_two) < MISSED {
                // The nearer child first: a hit in it may make the other one needless.
                let two_first = to_two < to_one;
                if max(to_one, to_two) < MISSED {
                    stack[height] = node.first + select(1u, 0u, two_first);
                    height += 1u;
                }
                if two_first {
                    node = two;
                } else {
                    node = one;
                }
                continue;
            }
        } else if !inside {
            let placed = placed_shapes[node.first];
            inside = true;
            entered_at = height;
            object = placed.object;
            origin = transform_by_rows(placed.to_shape, vec4f(ray.origin, 1.0));
            let direction = transform_by_rows(placed.to_shape, vec4f(ray.direction, 0.0));
            inverse = safe_inverse(direction);
            shear = shear_to(direction);
            node = shape_trees[placed.root];
            continue;
        } else {
            for (var i = 0u; i < min(node.count, LEAF); i++) {
                let triangle = leaf_triangles[node.first + i];
                let met = meet_triangle(triangle.a - origin, triangle.b - origin, triangle.c - origin, shear);
                if met.x >= ray.t_min && met.x < t_max {
                    t_max = met.x;
                    best = Hit(met.x, object, triangle.index, 0u, met.yz);
                    if any {
                        return best;
                    }
                }
            }
        }
        // Nothing more down here.
        if inside && height == entered_at {
            inside = false;
            origin = ray.origin;
            inverse = safe_inverse(ray.direction);
        }
        if height == 0u {
            return best;
        }
        height -= 1u;
        node = tree_node(inside, stack[height]);
    }
    best.gave_up = 1u;
    return best;
}

fn tree_node(inside: bool, index: u32) -> TreeNode {
    if inside {
        return shape_trees[index];
    }
    return object_tree[index];
}

fn transform_by_rows(rows: array<vec4f, 3>, v: vec4f) -> vec3f {
    return vec3f(dot(rows[0], v), dot(rows[1], v), dot(rows[2], v));
}

// A direction component of zero would divide zero by zero on a box's own plane.
fn safe_inverse(direction: vec3f) -> vec3f {
    let tiny = select(vec3f(1e-20), vec3f(-1e-20), direction < vec3f(0.0));
    return 1.0 / select(direction, tiny, abs(direction) < vec3f(1e-20));
}

// How far away the ray enters the box, or MISSED.
fn distance_to_box(node: TreeNode, origin: vec3f, inverse: vec3f, t_min: f32, t_max: f32) -> f32 {
    let a = (node.low - origin) * inverse;
    let b = (node.high - origin) * inverse;
    let near = min(a, b);
    // A little farther than computed, so rounding never hides a box.
    let far = max(a, b) * 1.0000005;
    let enter = max(max(near.x, near.y), max(near.z, t_min));
    let leave = min(min(far.x, far.y), min(far.z, t_max));
    return select(MISSED, enter, enter <= leave);
}

// Turns space so that a ray runs along z. After Woop, Benthin and Wald, "Watertight
// Ray/Triangle Intersection" (2013).
struct Shear {
    axes: vec3u,
    amount: vec3f,
}

fn shear_to(direction: vec3f) -> Shear {
    let size = abs(direction);
    var z = 0u;
    if size.y > size.x {
        z = 1u;
    }
    if size.z > size[z] {
        z = 2u;
    }
    let x = (z + 1u) % 3u;
    let y = (z + 2u) % 3u;
    return Shear(vec3u(x, y, z), vec3f(direction[x], direction[y], 1.0) / direction[z]);
}

// Distance and the weights of the second and third corner, or a negative distance.
// The corners are relative to the ray's origin.
fn meet_triangle(a: vec3f, b: vec3f, c: vec3f, shear: Shear) -> vec3f {
    let axes = shear.axes;
    let slant = shear.amount.xy;
    let flat_a = vec2f(a[axes.x], a[axes.y]) - slant * a[axes.z];
    let flat_b = vec2f(b[axes.x], b[axes.y]) - slant * b[axes.z];
    let flat_c = vec2f(c[axes.x], c[axes.y]) - slant * c[axes.z];
    let weights = vec3f(side_of(flat_c, flat_b), side_of(flat_a, flat_c), side_of(flat_b, flat_a));
    let sum = weights.x + weights.y + weights.z;
    let outside = any(weights < vec3f(0.0)) && any(weights > vec3f(0.0));
    if outside || sum == 0.0 {
        return vec3f(-1.0, 0.0, 0.0);
    }
    let depth = shear.amount.z * dot(weights, vec3f(a[axes.z], b[axes.z], c[axes.z]));
    return vec3f(depth, weights.y, weights.z) / sum;
}

// On which side of the edge from `a` to `b` the ray passes, and how far. Two triangles
// that share an edge ask with its ends swapped. Always computing in the same order
// makes their answers exact opposites, so no ray slips between them.
fn side_of(a: vec2f, b: vec2f) -> f32 {
    if a.x > b.x || (a.x == b.x && a.y > b.y) {
        return -(b.x * a.y - b.y * a.x);
    }
    return a.x * b.y - a.y * b.x;
}
