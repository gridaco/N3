// Ray search in ordinary shader code. One box tree is over the placed objects, and one inside
// each shape. `trace/software.rs` builds them.

// Up to four boxes, and what is in them. `trace/forks.rs` says how they are packed.
struct Fork {
    corner: vec3f,
    low_x: u32,
    step: vec3f,
    low_y: u32,
    low_z: u32,
    high_x: u32,
    high_y: u32,
    high_z: u32,
    branches: vec4u,
}

// What a leaf of the tree over the objects holds.
struct PlacedShape {
    // World to shape, three rows.
    to_shape: array<vec4f, 3>,
    object: u32,
    // The first fork of the shape's tree.
    root: u32,
    // See `roles.wgsl`.
    role: u32,
    // Where in this list the object is that has the number of this row. So the list is as long as
    // the largest number, and the last rows may have nothing else to say.
    place: u32,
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

@group(2) @binding(0) var<storage, read> forks: array<Fork>;
@group(2) @binding(1) var<storage, read> placed_shapes: array<PlacedShape>;
@group(2) @binding(2) var<storage, read> leaf_triangles: array<LeafTriangle>;

// So many branches can wait for a ray. The host builds no trees that need more.
const STACK = 160u;
// The most triangles in one leaf.
const LEAF = 2u;
// Count three names one segment by the absolute index of its first point.
const SEGMENT = 3u;

// Leads nowhere. The upper four bits of any other branch say how many things are in the leaf at
// its end, and zero is for another fork. The lower ones say where that is, or the first thing.
const NO_BRANCH = 0xffffffffu;
const COUNT_SHIFT = 28u;
const PLACE = 0x0fffffffu;

// The branches that a ray has to come back to. A thread has only one walk at a time.
var<private> stack: array<u32, STACK>;

// A search that is under way.
struct Walk {
    // It ends where nothing can be in front of the nearest hit so far.
    ray: Ray,
    // Which rays it is one of.
    rays: u32,
    best: Hit,
    // Whether something else may be in the same place, and whether it finds out more about that. Only
    // in a program that knows what else is there.
    is_crowded: bool,
    is_careful: bool,
    // The surface that the ray has gone through before. Only if it `GOES_ON`.
    last: Met,
    // The object that the ray starts on, and how far before that the walk begins. See `Start`.
    start: u32,
    back: f32,
    is_done: bool,
    // What it has met may have a hole there. It waits until somebody says so, see `hear`.
    asks: bool,
    // The answer was that the next triangle has no hole there.
    is_told: bool,
    // The hit that may lie in a hole.
    question: Hit,
    // What comes next, and how many branches wait on the stack.
    branch: u32,
    height: u32,
    // Whether that is in the tree of a shape, then of which object, and how many of the waiting
    // branches are outside of it.
    is_inside: bool,
    object: u32,
    role: u32,
    outside: u32,
    // The ray as the tree sees it that it is in.
    origin: vec3f,
    inverse: vec3f,
    shear: Shear,
}

fn begin_walk(ray: Ray, rays: u32, start: Start) -> Walk {
    var walk: Walk;
    set_out(&walk, ray, start);
    begin_again(&walk, ray, rays, NO_PLACE);
    return walk;
}

fn begin_again(walk: ptr<function, Walk>, ray: Ray, rays: u32, last: Place) {
    set_out_again(walk, ray, rays, last);
    (*walk).branch = 0u;
    (*walk).origin = (*walk).ray.origin;
    (*walk).inverse = safe_inverse(ray.direction);
}

// This one only meets the triangles of one object.
fn begin_walk_in(ray: Ray, object: u32) -> Walk {
    var walk = begin_walk(ray, 0u, start_in(ANYWHERE));
    enter_shape(&walk, shape_of(object));
    return walk;
}

fn is_at_fork(walk: ptr<function, Walk>) -> bool {
    return ((*walk).branch >> COUNT_SHIFT) == 0u;
}

fn look_at_fork(walk: ptr<function, Walk>) {
    let fork = forks[(*walk).branch];
    let inverse = (*walk).inverse;
    // How far the ray gets until it crosses a line of the grid: a start, and a step for each.
    let start = (fork.corner - (*walk).origin) * inverse;
    let step = fork.step * inverse;
    let is_back = inverse < vec3f(0.0);
    let near_x = start.x + step.x * sides(select(fork.low_x, fork.high_x, is_back.x));
    let near_y = start.y + step.y * sides(select(fork.low_y, fork.high_y, is_back.y));
    let near_z = start.z + step.z * sides(select(fork.low_z, fork.high_z, is_back.z));
    let far_x = start.x + step.x * sides(select(fork.high_x, fork.low_x, is_back.x));
    let far_y = start.y + step.y * sides(select(fork.high_y, fork.low_y, is_back.y));
    let far_z = start.z + step.z * sides(select(fork.high_z, fork.low_z, is_back.z));
    let near = max(max(near_x, near_y), max(near_z, vec4f((*walk).ray.t_min)));
    // A little farther than computed, so rounding never hides a box.
    let far = min(min(min(far_x, far_y), far_z) * 1.0000005, vec4f((*walk).ray.t_max));
    let is_met = (near <= far) & (fork.branches != vec4u(NO_BRANCH));

    // Sorts the branches by distance: a hit in a near one may make the others needless. The
    // distances are never negative, so their bits sort like whole numbers, and the last two are
    // free for which branch it is.
    let marked = (bitcast<vec4u>(near) & vec4u(0x7ffffffcu)) | vec4u(0u, 1u, 2u, 3u);
    let keys = select(vec4u(NO_BRANCH), marked, is_met);
    let less = min(keys.xz, keys.yw);
    let more = max(keys.xz, keys.yw);
    let first = min(less.x, less.y);
    let one = max(less.x, less.y);
    let two = min(more.x, more.y);
    let last = max(more.x, more.y);
    if first == NO_BRANCH {
        go_back(walk);
        return;
    }
    come_back_later(walk, fork.branches, last);
    come_back_later(walk, fork.branches, max(one, two));
    come_back_later(walk, fork.branches, min(one, two));
    (*walk).branch = fork.branches[first & 3u];
}

fn come_back_later(walk: ptr<function, Walk>, branches: vec4u, key: u32) {
    if key != NO_BRANCH {
        stack[(*walk).height] = branches[key & 3u];
        (*walk).height += 1u;
    }
}

// The sides of four boxes, in steps of the grid.
fn sides(packed: u32) -> vec4f {
    return vec4f(unpack4xU8(packed));
}

// Nothing more is on this branch.
fn go_back(walk: ptr<function, Walk>) {
    if (*walk).is_inside && (*walk).height == (*walk).outside {
        (*walk).is_inside = false;
        (*walk).origin = (*walk).ray.origin;
        (*walk).inverse = safe_inverse((*walk).ray.direction);
    }
    if (*walk).height == 0u {
        (*walk).is_done = true;
        return;
    }
    (*walk).height -= 1u;
    (*walk).branch = stack[(*walk).height];
}

// With `any`, the first thing in the way is enough, not necessarily the closest.
fn look_at_leaf(walk: ptr<function, Walk>, any: bool) {
    let place = (*walk).branch & PLACE;
    if !(*walk).is_inside {
        enter_shape(walk, placed_shapes[place]);
        return;
    }
    let curve = (*walk).branch >> COUNT_SHIFT == SEGMENT;
    let count = select(min((*walk).branch >> COUNT_SHIFT, LEAF), 1u, curve);
    let origin = (*walk).origin;
    let direction = 1.0 / (*walk).inverse;
    for (var i = 0u; i < count; i++) {
        let ray = (*walk).ray;
        var triangle: LeafTriangle;
        var met: vec3f;
        var upright: vec3f;
        var farthest = 0.0;
        if curve {
            if !may_do(1u, 8u * WORK_PER_SEARCH_STEP) {
                return;
            }
            let a = points[place];
            let b = points[place + 1u];
            met = meet_segment(a, b, origin, direction, ray.t_min);
            triangle.index = CURVE | place;
            if KNOWS_PLACES || EXITS_FIRST {
                upright = facing_in(u32(met.z));
                farthest = max(distance(a.xyz, origin) + a.w, distance(b.xyz, origin) + b.w);
            }
        } else {
            triangle = leaf_triangles[place + i];
            met = meet_triangle(triangle.a - origin, triangle.b - origin, triangle.c - origin, (*walk).shear);
        }
        var along = met.x;
        if EXITS_FIRST && !select(is_exit(triangle, direction), dot(upright, direction) > 0.0, curve) {
            along += lead_of_exits;
        }
        let is_near = along < ray.t_max || (GOES_ON && along == ray.t_max);
        if met.x < ray.t_min || !is_near {
            continue;
        }
        var found: Place;
        if KNOWS_PLACES && (*walk).is_careful {
            if curve {
                found = place_by(ray, met.x, (*walk).role, (*walk).object, origin, direction, farthest, upright);
            } else {
                let corners = array(triangle.a, triangle.b, triangle.c);
                found = place_on(ray, met.x, (*walk).role, (*walk).object, origin, direction, corners);
            }
            if is_behind_start(walk, found) {
                // Nobody asks about that. A veil would take its share of light that leaves it.
                continue;
            }
        }
        if ASKS && !(i == 0u && (*walk).is_told) && may_have_hole((*walk).object) {
            (*walk).branch += i - (i << COUNT_SHIFT);
            (*walk).question = Hit(met.x, (*walk).object, triangle.index, 0u, met.yz);
            (*walk).asks = true;
            (*walk).is_done = true;
            return;
        }
        if GOES_ON || KNOWS_PLACES {
            var is_next = false;
            if KNOWS_PLACES && (*walk).is_careful {
                is_next = comes_next(walk, found);
            } else {
                is_next = is_closest(walk, Met(met.x, (*walk).object));
            }
            if !is_next {
                continue;
            }
            // What is in the same place may be in front though it looks a little farther away.
            (*walk).ray.t_max = min(met.x + widest_gap(ray, met.x), ray.t_max);
        } else {
            (*walk).ray.t_max = along;
        }
        (*walk).best = Hit(met.x, (*walk).object, triangle.index, 0u, met.yz);
        if any {
            (*walk).is_done = true;
            return;
        }
    }
    (*walk).is_told = false;
    go_back(walk);
}

// A walk that began anew behind every hole would take most of its steps again and again: in a jungle
// there are many leaves between one thing and the next. So it asks on the way.
const ASKS = HAS_HOLES;

// The surface that the walk asks about.
fn asked_about(walk: ptr<function, Walk>) -> Hit {
    return seen_from_start(walk, (*walk).question);
}

// The answer. The walk goes on, past the surface if it has met nothing but a hole in that.
fn hear(walk: ptr<function, Walk>, has_hole: bool) {
    (*walk).asks = false;
    (*walk).is_done = false;
    (*walk).is_told = !has_hole;
    if has_hole {
        let curve = (*walk).branch >> COUNT_SHIFT == SEGMENT;
        (*walk).branch += 1u - (1u << COUNT_SHIFT);
        if curve || is_at_fork(walk) {
            // Nothing is left of the leaf.
            go_back(walk);
        }
    }
}

// Whether a ray in this direction leaves the object there.
fn is_exit(triangle: LeafTriangle, direction: vec3f) -> bool {
    return dot(cross(triangle.b - triangle.a, triangle.c - triangle.a), direction) > 0.0;
}

fn shape_of(object: u32) -> PlacedShape {
    return placed_shapes[placed_shapes[object].place];
}

fn role_of(object: u32) -> u32 {
    return placed_shapes[placed_shapes[object].place].role;
}

fn enter_shape(walk: ptr<function, Walk>, placed: PlacedShape) {
    if HAS_ROLES && !is_there(placed, (*walk).rays) {
        go_back(walk);
        return;
    }
    let direction = transform_by_rows(placed.to_shape, vec4f((*walk).ray.direction, 0.0));
    (*walk).origin = transform_by_rows(placed.to_shape, vec4f((*walk).ray.origin, 1.0));
    (*walk).inverse = safe_inverse(direction);
    (*walk).shear = shear_to(direction);
    (*walk).is_inside = true;
    (*walk).object = placed.object;
    (*walk).role = placed.role;
    (*walk).outside = (*walk).height;
    (*walk).branch = placed.root;
}

// Whether such rays meet the object at all.
fn is_there(placed: PlacedShape, rays: u32) -> bool {
    let is_left_out = rays == RAYS_CAMERA && is_object_left_out(placed.object);
    return (placed.role & rays) != 0u && !is_left_out;
}

fn transform_by_rows(rows: array<vec4f, 3>, v: vec4f) -> vec3f {
    return vec3f(dot(rows[0], v), dot(rows[1], v), dot(rows[2], v));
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
