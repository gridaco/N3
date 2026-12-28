// A straight search through the scene, and what it met.

struct Ray {
    origin: vec3f,
    // The search covers the stretch between these two distances.
    t_min: f32,
    direction: vec3f,
    t_max: f32,
}

// Rays start a little off the surfaces that they leave. The flatter a ray is, the longer it takes
// until it is that far off. For one that goes along the surface, there is no end to it.
const FLATTEST = 1.0 / 256.0;

// As far as a ray can go.
const FARTHEST = 3.4028234e38;

struct Hit {
    // Distance along the ray in units of its direction. Negative: nothing was met.
    distance: f32,
    // Where the placed object is in the scene's table.
    object: u32,
    // Local triangle number, or absolute first point of a segment with CURVE set.
    triangle: u32,
    // 1: the search was cut short, and the rest of this says nothing.
    gave_up: u32,
    // Triangle's other two weights. On curves: fraction along the segment and packed normal.
    weights: vec2f,
}

const CURVE = 0x80000000u;

const NOTHING_MET = Hit(-1.0, 0u, 0u, 0u, vec2f(0.0));

// No object of the scene.
const NOBODY = 0xffffffffu;

// Where to look on after a surface. The same ray always meets a triangle at exactly the same
// distance, so the next larger number is enough.
fn beyond(distance: f32) -> f32 {
    return max(bitcast<f32>(bitcast<u32>(distance) + 1u), 1e-30);
}

// Lamps often lie in the surface of a ceiling. Rounding must not put them behind it, so a ray
// that gets this far has reached its lamp. The same share as in pbrt.
const ALMOST_THERE = 0.9999;

// A direction component of zero would divide zero by zero on a box's own plane.
fn safe_inverse(direction: vec3f) -> vec3f {
    let tiny = select(vec3f(1e-20), vec3f(-1e-20), direction < vec3f(0.0));
    return 1.0 / select(direction, tiny, abs(direction) < vec3f(1e-20));
}
