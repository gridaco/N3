//! How bright the scaler gets to see a picture.
//!
//! It thinks of colors as a screen shows them, so its light is brought to the brightness of a
//! photo. In darker pictures, it does not notice that light has changed: shadows of things that
//! are gone stay where they were. In brighter ones, it swallows light.
//!
//! It remembers pictures, so all of them have to be multiplied with the same number, the scale.
//! The scaler takes a second one that is only for its own eyes, the exposure. That one may
//! change, so it follows the light. But for some pictures after each change, moving things are
//! less sharp, so it stays what it is until it is wrong by a factor of two.
//!
//! What is much brighter than the rest is brought closer to it, and back afterwards. Otherwise
//! bright things lose half of their light, and small ones nearly all of it.

/// Goes before the other programs that work on light.
pub(super) const SOURCE: &str = "
#include <metal_stdlib>
using namespace metal;

// Settings for the small picture. See Settings in moving.rs.
struct Optics {
    float2 axes;
    float scale;
    float inverse_focus;
};

constant float MAX_RADIUS = 48.f;

float lens_radius(constant Optics& optics, float inverse_depth) {
    return clamp(optics.scale * (inverse_depth - optics.inverse_focus), -MAX_RADIUS, MAX_RADIUS);
}

// One golden angle. With radii proportional to the square root of the
// sample number this spreads a fixed number of samples evenly over a disc.
float2 turn(float2 dir) {
    return -0.737368879f * dir + 0.675490294f * float2(-dir.y, dir.x);
}

struct Levels {
    float scale;
    float exposure;
};

// Up to here, light stays as it is. That is seven times the middle of the picture.
constant float KNEE = 1;

// How much of the rest is left, for each factor of e.
constant float ABOVE = 0.25;

// The most that half floats can hold, or a little less.
constant float MOST = 60000;

float most_of(float3 color) {
    return max3(color.r, color.g, color.b);
}

float3 squeezed(float3 light) {
    float most = most_of(light);
    return most > KNEE ? light / most * (KNEE + ABOVE * log(most / KNEE)) : light;
}

float3 unsqueezed(float3 light) {
    float most = most_of(light);
    return most > KNEE ? light / most * min(KNEE * exp((most - KNEE) / ABOVE), MOST) : light;
}
";

/// The two numbers. Only the card knows them.
#[derive(Debug, Clone, Copy, PartialEq)]
#[repr(C)]
pub(super) struct Levels {
    pub scale: f32,
    pub exposure: f32,
}
