// Which light should a surface ask? One that probably gives it much. To find it, the surface goes
// down in a tree of all lights. At every fork, the chance of a branch is its share of the light
// that they all seem to give.
//
// The tree is from "Importance Sampling of Many Lights with Adaptive Tree Splitting" by Conty
// Estevez and Kulla (2018), but their rule for how much a branch seems to give works with angles.
// They say little about a box that is large or close by, as those around whole branches mostly
// are. Here heights take their place, which makes better choices with less work.
//
// Something that glows is one of the lights. Its triangles have a tree of their own, which is the
// same for all objects with that shape.

// Whether there can be clouds. In them, light counts wherever it comes from. Without any, a program
// that does not know that is faster.
override HAS_CLOUDS: bool = true;

// A surface that wants light, or a place in a cloud.
struct Receiver {
    position: vec3f,
    // Upright on it, on the side of the viewer.
    facing: vec3f,
    // Light that comes from behind counts as well.
    is_open: bool,
    // There is no surface, and light counts the same from everywhere.
    is_in_cloud: bool,
}

// The switch comes first. So where there are no clouds, the compiler leaves out all that would depend
// on this.
fn is_in_cloud(receiver: Receiver) -> bool {
    return HAS_CLOUDS && receiver.is_in_cloud;
}

// What a path has to remember of a surface, together with a position, in 24 bits. So the next ray
// can ask which lights the surface would have chosen.
fn packed_receiver(facing: vec3f, is_open: bool) -> u32 {
    // Upright and level directions stay exactly what they are.
    let steps = vec2u(round((clamp(flattened(facing), vec2f(-1.0), vec2f(1.0)) + 1.0) * MIDDLE_STEP));
    return steps.x | (steps.y << 12u) | (u32(is_open) << 23u);
}

// The same for a place in a cloud. No direction has these steps.
const FROM_ALL_SIDES = 0x7fffffu;

fn receiver_from(position: vec3f, word: u32) -> Receiver {
    if HAS_CLOUDS && word == FROM_ALL_SIDES {
        return Receiver(position, vec3f(0.0), false, true);
    }
    let steps = vec2u(word & 0xfffu, (word >> 12u) & 0x7ffu);
    return Receiver(position, unfolded(vec2f(steps) / MIDDLE_STEP - 1.0), (word >> 23u) == 1u, false);
}

const MIDDLE_STEP = vec2f(2047.0, 1023.0);

struct Pick {
    // What its leaf says: `LightNode.what`.
    what: u32,
    // How likely this was. Zero: no light seems to reach the surface.
    chance: f32,
}

fn light_by_chance(receiver: Receiver, u: f32) -> Pick {
    return leaf_by_chance(first_fork(), NO_SHAPE, receiver, u);
}

// One of the triangles of an object that glows.
fn triangle_by_chance(object: u32, receiver: Receiver, u: f32) -> Pick {
    return leaf_by_chance(first_fork_of(object), shape_in_world(object), receiver, u);
}

// How likely `light_by_chance` takes the light with this leaf. Whoever asks for several lights
// has to ask in the order of their leaves.
fn chance_of_light(receiver: Receiver, leaf: u32, way: ptr<function, WayDown>) -> f32 {
    return chance_of_leaf(first_fork(), NO_SHAPE, receiver, leaf, way);
}

// How likely somebody takes this triangle who first chooses a light and then a triangle.
fn chance_of_triangle(receiver: Receiver, object: u32, triangle: u32) -> f32 {
    let number = objects[object].role_and_glow >> 6u;
    if number == 0u {
        return 0.0;
    }
    var way: WayDown;
    let chance = chance_of_light(receiver, leaf_of(first_fork(), number - 1u), &way);
    if chance <= 0.0 {
        return 0.0;
    }
    let start = first_fork_of(object);
    var way_in_shape: WayDown;
    return chance * chance_of_leaf(start, shape_in_world(object), receiver, leaf_of(start, triangle), &way_in_shape);
}

fn leaf_of(start: Fork, number: u32) -> u32 {
    return light_tree[start.first + number].leaf_of;
}

fn leaf_by_chance(start: Fork, shape: ShapeInWorld, receiver: Receiver, u: f32) -> Pick {
    var rest = u;
    var fork = start;
    var steps = 0u;
    for (; steps < MOST_FORKS && !is_leaf(fork) && fork.chance > 0.0; steps++) {
        var branches = branches_at(fork, shape, receiver);
        // Whatever rounding says, one is taken that has a chance.
        while rest >= branches.chances.x && any(branches.chances.yzw > vec3f(0.0)) {
            rest -= branches.chances.x;
            branches = without_first(branches);
        }
        rest = min(rest / branches.chances.x, ALMOST_ONE);
        fork = first_of(branches, fork.chance);
    }
    may_do(steps, steps * WORK_PER_FORK);
    if !is_leaf(fork) || fork.chance <= 0.0 {
        return Pick(0u, 0.0);
    }
    return Pick(light_tree[fork.first - 1u].what, fork.chance);
}

fn chance_of_leaf(start: Fork, shape: ShapeInWorld, receiver: Receiver, leaf: u32, way: ptr<function, WayDown>) -> f32 {
    var fork = start;
    if (*way).last.end > leaf {
        fork = (*way).last;
        (*way).last = (*way).before;
    } else if (*way).before.end > leaf {
        fork = (*way).before;
    }
    var steps = 0u;
    for (; steps < MOST_FORKS && !is_leaf(fork) && fork.chance > 0.0; steps++) {
        *way = WayDown(fork, (*way).last);
        var branches = branches_at(fork, shape, receiver);
        for (var i = 1u; i < BRANCHES && branches.ends.x <= leaf; i++) {
            branches = without_first(branches);
        }
        fork = first_of(branches, fork.chance);
    }
    may_do(steps, steps * WORK_PER_FORK);
    return select(0.0, fork.chance, is_leaf(fork));
}

// Where somebody is in a tree.
struct Fork {
    // All its branches lie between these nodes. A leaf has none.
    first: u32,
    end: u32,
    // How likely it was to get here.
    chance: f32,
}

fn first_fork() -> Fork {
    let first = surroundings.first_light_node;
    let end = surroundings.light_nodes_end;
    return Fork(first, end, select(0.0, 1.0, first < end));
}

fn first_fork_of(object: u32) -> Fork {
    let nodes = shapes[objects[object].shape].light_nodes;
    return Fork(nodes.x, nodes.y, 1.0);
}

fn is_leaf(fork: Fork) -> bool {
    return fork.first == fork.end;
}

// No tree is taller: `LEVELS` in `scene/light/tree.rs`, and the first fork.
const MOST_FORKS = 33u;

// The last two forks on the way to the light that somebody has asked for last. The next light
// that a ray crosses is mostly on one of their branches, too.
struct WayDown {
    last: Fork,
    before: Fork,
}

// How many branches start at one fork at most. Matches `BRANCHES` in `scene/light/tree.rs`.
const BRANCHES = 4u;

// Those of a fork, from left to right. If there are fewer, the others have no chance.
struct Branches {
    // Where the first one begins.
    begin: u32,
    // Where each of them ends, and the next one begins.
    ends: vec4u,
    // How likely it is to take each of them.
    chances: vec4f,
}

fn without_first(branches: Branches) -> Branches {
    return Branches(branches.ends.x, branches.ends.yzww, vec4f(branches.chances.yzw, 0.0));
}

// The fork at the end of the first branch.
fn first_of(branches: Branches, chance: f32) -> Fork {
    return Fork(branches.begin + 1u, branches.ends.x, chance * branches.chances.x);
}

// Both those who choose and those who ask how likely that was have their chances from here. Only
// so are they sure to agree.
fn branches_at(fork: Fork, shape: ShapeInWorld, receiver: Receiver) -> Branches {
    var branches = Branches(fork.first, vec4u(fork.end), vec4f(1.0, 0.0, 0.0, 0.0));
    if light_tree[fork.first].after == fork.end {
        // There is no choice.
        return branches;
    }
    var node = fork.first;
    var light = vec4f(0.0);
    for (var i = 0u; i < BRANCHES; i++) {
        var from_here = 0.0;
        if node < fork.end {
            let branch = light_tree[node];
            if shape.object == NO_OBJECT {
                from_here = light_from_branch(branch, node, receiver);
            } else {
                from_here = light_from_triangles(branch, node, shape, receiver);
            }
            node = branch.after;
        }
        // Everybody moves up one place. In the end, the first branch is in front.
        light = vec4f(light.yzw, from_here);
        branches.ends = vec4u(branches.ends.yzw, node);
    }
    let sum = light.x + light.y + light.z + light.w;
    if sum <= 0.0 {
        branches.chances.x = 0.0;
        return branches;
    }
    branches.chances = light / sum;
    let is_first = fork.first == surroundings.first_light_node;
    if is_first && surroundings.first_far < surroundings.light_nodes_end {
        let is_lit = select(vec4f(0.0), vec4f(1.0), light > vec4f(0.0));
        let fair = is_lit / dot(is_lit, vec4f(1.0));
        branches.chances = mix(branches.chances, fair, FAIR_SHARE);
    }
    return branches;
}

// Whether a sun reaches a surface or a wall is in the way, the tree cannot know. Neither the sun
// nor the lamps in a room may be forgotten when the others seem to be much brighter. So on the
// first fork, where they meet, this share of the chances is the same for all.
const FAIR_SHARE = 0.5;

// How much light seems to come from a branch. It may be wrong, and then the picture is noisier.
// Zero only where no light can come from.
fn light_from_branch(branch: LightNode, node: u32, receiver: Receiver) -> f32 {
    if node < surroundings.first_far {
        return light_from_box(box_around(branch), receiver);
    }
    var height = dot(branch.axis, receiver.facing);
    if receiver.is_open {
        height = abs(height);
    }
    if is_in_cloud(receiver) {
        height = 1.0;
    }
    var light = branch.light;
    if branch.after == node + 1u && surroundings.lights[branch.what].form == DOME {
        light *= mean_of_dome(surroundings.lights[branch.what]);
    }
    return light * max(cosine_beyond(height, branch.turn), 0.0);
}

// What a box says about the lights in it.
struct LitBox {
    middle: vec3f,
    // From there to its sides.
    half: vec3f,
    // The others are from its node.
    light: f32,
    axis: vec3f,
    turn: f32,
    reach: f32,
    // Some lights may face the surface even when most of them do not. So whatever faces them,
    // this much seems to leave for it.
    least_leaving: f32,
}

fn box_around(branch: LightNode) -> LitBox {
    return LitBox(branch.middle, branch.half, branch.light, branch.axis, branch.turn, branch.reach, 0.1);
}

fn light_from_box(box: LitBox, receiver: Receiver) -> f32 {
    let half = box.half;
    let way = box.middle - receiver.position;
    // How high above the surface the box is: its middle, and its highest corner.
    var height = dot(way, receiver.facing);
    if receiver.is_open {
        height = abs(height);
    }
    let highest = height + dot(half, abs(receiver.facing));
    // The other way around, how far the surface is in front of the lights.
    let depth = -dot(way, box.axis);
    let deepest = depth + dot(half, abs(box.axis));
    let is_below = highest <= 0.0 && !is_in_cloud(receiver);
    if is_below || (box.reach >= 0.0 && deepest <= 0.0) {
        return 0.0;
    }
    let squared = dot(way, way);
    let radius_squared = dot(half, half);
    // What shines to half of the world was dealt with above.
    if box.reach > -1.0 && box.reach != 0.0 && squared > radius_squared {
        // From the axis to the closest direction in which something in the box can be.
        let beside = cosine_beyond(depth / sqrt(squared), sqrt(1.0 - radius_squared / squared));
        if beside <= box.reach {
            return 0.0;
        }
    }
    // Nobody knows where in the box the lights are, so half way from the middle to the corner
    // has to do. They are not all in the middle either, even when the surface is there.
    let closer = inverseSqrt(max(max(squared, 0.25 * radius_squared), 1e-30));
    var arriving = min(0.5 * (highest + max(height, 0.0)) * closer, 1.0);
    if is_in_cloud(receiver) {
        arriving = 1.0;
    }
    let leaving = cosine_beyond(clamp(0.5 * (deepest + max(depth, 0.0)) * closer, -1.0, 1.0), box.turn);
    return box.light * arriving * max(leaving, box.least_leaving) * closer * closer;
}

// The cosine of how much one angle is larger than another. Zero degrees if it is not.
fn cosine_beyond(cosine: f32, limit: f32) -> f32 {
    if cosine >= limit {
        return 1.0;
    }
    return cosine * limit + sqrt(max((1.0 - cosine * cosine) * (1.0 - limit * limit), 0.0));
}
