// A straight search through the scene, and what it met.

struct Ray {
    origin: vec3f,
    // The search covers the stretch between these two distances.
    t_min: f32,
    direction: vec3f,
    t_max: f32,
}

// As far as a ray can go.
const FARTHEST = 3.4028234e38;

struct Hit {
    // Distance along the ray in units of its direction. Negative: nothing was met.
    distance: f32,
    // Where the placed object is in the scene's table.
    object: u32,
    // Which of its triangles, counted from the shape's first.
    triangle: u32,
    // 1: the search was cut short, and the rest of this says nothing.
    gave_up: u32,
    // Weights of the triangle's second and third corner.
    weights: vec2f,
}

const NOTHING_MET = Hit(-1.0, 0u, 0u, 0u, vec2f(0.0));
