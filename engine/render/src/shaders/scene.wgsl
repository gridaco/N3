// The scene's tables. They match the Rust types in `scene/tables.rs`.

struct PlacedObject {
    // Shape to world, three rows.
    to_world: array<vec4f, 3>,
    shape: u32,
    material: u32,
    // Together with the place in this table, the object's name.
    serial: u32,
    // Who sees it, see `roles.wgsl`. Above these six bits, if surfaces can choose it because it
    // glows: its number in the tree of all lights, counted from 1.
    role_and_glow: u32,
}

struct Shape {
    first_point: u32,
    first_triangle: u32,
    normals: Values,
    // What materials ask for by its name: a list of `Named` in `words`.
    first_named: u32,
    named_count: u32,
    // If something with this shape glows, the tree over its triangles: the first node, and the
    // one after the last.
    light_nodes: vec2u,
    point_count: u32,
}

// Values on a shape: where they start in `words`, and how they are spread.
struct Values {
    first_word: u32,
    spread: u32,
}

const SPREAD_NONE = 0u;
const SPREAD_EVERYWHERE = 1u;
const SPREAD_TRIANGLES = 2u;
const SPREAD_POINTS = 3u;
const SPREAD_CORNERS = 4u;

const HAIR = 6u;

struct Material {
    settings: OpenPbr,
    // Its network, which is a part of `steps`. See `network.wgsl`.
    first_step: u32,
    step_count: u32,
    // Which shading program knows how to deal with it: a `Kind` in `scene/material.rs`.
    kind: u32,
    // How many more steps follow for the opacity, which `holes.wgsl` needs without the rest.
    hole_step_count: u32,
}

struct Light {
    // Of a sun: the unit direction to it. Of a dome: that to the middle of its picture.
    center: vec3f,
    // One of the forms below.
    form: u32,
    // Flat lights: unit directions of the sides, and how long they are. The light shines to
    // the side of cross(up, right). A tube runs along `right`, and `width` is its length. The
    // picture of a dome has the direction `right` in the middle of its left half, and `up` at
    // its upper edge.
    right: vec3f,
    width: f32,
    up: vec3f,
    height: f32,
    radiance: vec3f,
    // Of a ball or a tube. Of a sun: the size of the cone it covers.
    radius: f32,
    // Where a beam points to, or zero for light that is the same in all directions.
    axis: vec3f,
    focus: f32,
    focus_tint: vec3f,
    // Angles between the axis and the light that leaves: the beam begins to fade here,
    fades_from: f32,
    // and ends here.
    ends_at: f32,
    seen_by_camera: u32,
    // The light's name, in two parts.
    index: u32,
    serial: u32,
    // Of a dome, in the list of textures: its picture, how much light comes from each direction,
    // and how much of it surfaces want.
    picture: u32,
    chances: u32,
    facings: u32,
    // Its node in the tree of all lights.
    leaf: u32,
}

// Forms.
const RECTANGLE = 0u;
const DISK = 1u;
const BALL = 2u;
const TUBE = 3u;
// From here on they are infinitely far away.
const SUN = 4u;
const DOME = 5u;

// All lights below one place in a tree. The next node is the first branch from here, and
// `after` is the next node that is not on this branch. Leaves have nothing in between.
struct LightNode {
    // The middle of the box around them, and how far it is from there to its sides. What is
    // infinitely far away has no box.
    middle: vec3f,
    // How much light they have together. Only the shares count.
    light: f32,
    half: vec3f,
    // Leaf: which light it is, or GLOWS and which object. In the tree of a shape, which triangle.
    // Other nodes: GLOWS if all of it glows, and there is no lamp among it.
    what: u32,
    // The middle of the directions that they face. What is infinitely far away is around this
    // direction.
    axis: vec3f,
    // The cosines of how far they turn away from the axis, and of how far light reaches away from
    // it at most.
    turn: f32,
    reach: f32,
    after: u32,
    // This has nothing to do with the rest. In node n of a tree, it says which node is the leaf of
    // triangle n, or of the object with this number.
    leaf_of: u32,
    padding: u32,
}

const GLOWS = 0x80000000u;

struct Surroundings {
    // Light from everywhere that nothing else covers.
    sky: vec3f,
    // The shading program for paths that met nothing.
    kind_of_nothing: u32,
    // What the camera sees there, or `NO_BACKDROP`.
    backdrop: vec3f,
    // The tree of all lights: its first node, the one after the last, and the first of what is
    // infinitely far away.
    first_light_node: u32,
    // Where the world's zero is, seen from the zero of the coordinates here.
    zero: vec3f,
    light_nodes_end: u32,
    first_far: u32,
    lights: array<Light>,
}

// In place of a color where there is nothing at all, not even something black. No color comes near
// it, not even one that a screen cannot show, whose numbers may be below zero.
const NO_BACKDROP = -1e30;

fn is_nothing(color: vec3f) -> bool {
    return color.x <= NO_BACKDROP;
}

@group(1) @binding(0) var<storage, read> points: array<vec4f>;
@group(1) @binding(1) var<storage, read> triangles: array<u32>;
// Normals take one word, everything else one for each number.
@group(1) @binding(2) var<storage, read> words: array<u32>;
@group(1) @binding(3) var<storage, read> shapes: array<Shape>;
@group(1) @binding(4) var<storage, read> objects: array<PlacedObject>;
@group(1) @binding(5) var<storage, read> materials: array<Material>;
@group(1) @binding(6) var<storage, read> steps: array<vec4u>;
@group(1) @binding(7) var<storage, read> surroundings: Surroundings;
@group(1) @binding(8) var<storage, read> light_tree: array<LightNode>;

fn to_world_point(object: PlacedObject, p: vec3f) -> vec3f {
    return vec3f(dot(object.to_world[0], vec4f(p, 1.0)), dot(object.to_world[1], vec4f(p, 1.0)), dot(object.to_world[2], vec4f(p, 1.0)));
}

fn to_world_direction(object: PlacedObject, v: vec3f) -> vec3f {
    return vec3f(dot(object.to_world[0].xyz, v), dot(object.to_world[1].xyz, v), dot(object.to_world[2].xyz, v));
}

// How much a single rounding changes a number, at most.
const ROUNDING = 1.1920929e-7;

// How far off a point may be after `to_world_point`, in meters. Every coordinate is a sum. What
// counts is how large its parts are: far from the shape's own zero they can be huge, even when the
// sum is small.
fn rounding_of(object: PlacedObject, p: vec3f) -> f32 {
    let size = vec4f(abs(p), 1.0);
    let parts = vec3f(dot(abs(object.to_world[0]), size), dot(abs(object.to_world[1]), size), dot(abs(object.to_world[2]), size));
    return ROUNDING * max(parts.x, max(parts.y, parts.z));
}

// Turns a direction that stands upright on a surface. That needs the matrix of
// cofactors, which is the inverse transpose without the division. What points outside
// still does so in a mirrored copy.
fn to_world_normal(object: PlacedObject, n: vec3f) -> vec3f {
    let x = object.to_world[0].xyz;
    let y = object.to_world[1].xyz;
    let z = object.to_world[2].xyz;
    let yz = cross(y, z);
    let turned = vec3f(dot(yz, n), dot(cross(z, x), n), dot(cross(x, y), n));
    return select(turned, -turned, dot(x, yz) < 0.0);
}
