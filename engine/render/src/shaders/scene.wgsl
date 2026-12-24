// The scene's tables. They match the Rust types in `scene/tables.rs`.

struct PlacedObject {
    // Shape to world, three rows.
    to_world: array<vec4f, 3>,
    shape: u32,
    material: u32,
    // 1 or -1. Negative for a mirrored copy, whose outside stays outside.
    handedness: f32,
    // Together with the place in this table, the object's name.
    serial: u32,
}

struct Shape {
    first_point: u32,
    first_triangle: u32,
    normals: Values,
    colors: Values,
    padding: vec2u,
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

struct Material {
    base_color: vec3f,
    uses_shape_color: u32,
}

struct Surroundings {
    // Light from everywhere that nothing else covers.
    sky: vec3f,
    light_count: u32,
    // What the camera sees there.
    backdrop: vec3f,
    padding: u32,
}

@group(0) @binding(0) var<storage, read> points: array<vec4f>;
@group(0) @binding(1) var<storage, read> triangles: array<u32>;
// Normals take one word, colors three.
@group(0) @binding(2) var<storage, read> words: array<u32>;
@group(0) @binding(3) var<storage, read> shapes: array<Shape>;
@group(0) @binding(4) var<storage, read> objects: array<PlacedObject>;
@group(0) @binding(5) var<storage, read> materials: array<Material>;
@group(0) @binding(6) var<storage, read> lights: array<Light>;
@group(0) @binding(7) var<uniform> surroundings: Surroundings;

fn to_world_point(object: PlacedObject, p: vec3f) -> vec3f {
    return vec3f(dot(object.to_world[0], vec4f(p, 1.0)), dot(object.to_world[1], vec4f(p, 1.0)), dot(object.to_world[2], vec4f(p, 1.0)));
}

// Turns a direction that stands upright on a surface. That needs the matrix of
// cofactors, which is the inverse transpose without the division.
fn to_world_normal(object: PlacedObject, n: vec3f) -> vec3f {
    let x = object.to_world[0].xyz;
    let y = object.to_world[1].xyz;
    let z = object.to_world[2].xyz;
    return object.handedness * vec3f(dot(cross(y, z), n), dot(cross(z, x), n), dot(cross(x, y), n));
}
