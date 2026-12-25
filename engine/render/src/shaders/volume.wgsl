// What light travels through: colored glass, a drink, milk, fog.
//
// On every meter, tiny things take some of the light away, and turn some of it around. How much of
// it gets how far without meeting one of them is known. Where it does meet one is left to chance.

// Something that light can be in.
struct Inside {
    // How much of the light meets something on every meter, for each color.
    extinction: vec3f,
    // Where light turns to. 0: in all directions alike. Close to 1 it hardly turns, and close to -1
    // it goes back. This is the mean cosine of the angle.
    anisotropy: f32,
    // The part of the extinction that turns. The rest is lost.
    scattering: vec3f,
}

// All of that together, where light is in several things.
struct Medium {
    extinction: vec3f,
    scattering: vec3f,
}

// Without this, a scene should look as if light went on straight wherever it turns.
fn without_turns(medium: Medium) -> Medium {
    return Medium(max(medium.extinction - medium.scattering, vec3f(0.0)), vec3f(0.0));
}

// For light from infinitely far away, in meters. Times any extinction, that is still a number.
const ENDLESS = 1e15;

// What is left of light that goes so far in a straight line.
fn left_of_light(extinction: vec3f, way: f32) -> vec3f {
    return exp(-extinction * min(way, ENDLESS));
}

// The colors get differently far, but a path has only one way. So one of them decides about it, and
// this is how likely each of them is to do that. Whatever chance says, no color ever carries more
// than all of them together had before, divided by `LEAST_TURNING`. Zero for all: the light does
// not turn, and nothing is left to chance.
fn chances_of_colors(medium: Medium, carries: vec3f) -> vec3f {
    if all(medium.scattering <= vec3f(0.0)) {
        return vec3f(0.0);
    }
    // What is only taken away does not have to know where.
    let turning = medium.scattering / max(medium.extinction, vec3f(1e-20));
    let weights = carries * max(turning, vec3f(LEAST_TURNING));
    let sum = weights.x + weights.y + weights.z;
    return select(vec3f(1.0 / 3.0), weights / sum, sum > 0.0);
}

const LEAST_TURNING = 0.25;

// How far light gets until it turns, by chance.
fn way_by_chance(medium: Medium, chances: vec3f, u: f32) -> f32 {
    var color = 0u;
    var rest = u;
    while color < 2u && rest >= chances[color] {
        rest -= chances[color];
        color += 1u;
    }
    let extinction = medium.extinction[color];
    if extinction <= 0.0 || chances[color] <= 0.0 {
        return FARTHEST;
    }
    return -log(1.0 - min(rest / chances[color], 0.99999994)) / extinction;
}

// How much of its light a path still has after a way on which it did not turn, although it could
// have.
fn left_by_chance(medium: Medium, chances: vec3f, way: f32) -> vec3f {
    let left = left_of_light(medium.extinction, way);
    let likely = dot(chances, left);
    return select(left, left / likely, likely > 0.0);
}

// The same if it turns at the end of this way.
fn turned_by_chance(medium: Medium, chances: vec3f, way: f32) -> vec3f {
    let left = left_of_light(medium.extinction, way);
    let likely = dot(chances, left * medium.extinction);
    return select(vec3f(0.0), left * medium.scattering / likely, likely > 0.0);
}

// How likely light turns into a direction, per solid angle. `cosine` is that of the angle between
// where it was going and where it goes. After Henyey and Greenstein (1941).
fn turning_density(anisotropy: f32, cosine: f32) -> f32 {
    let g = clamp(anisotropy, -MOST_ANISOTROPY, MOST_ANISOTROPY);
    let away = (1.0 - g) * (1.0 - g) + 2.0 * g * (1.0 - cosine);
    return (1.0 - g * g) / (4.0 * PI * away * sqrt(away));
}

// And this chooses such a cosine by chance.
fn turn_by_chance(anisotropy: f32, u: f32) -> f32 {
    let g = clamp(anisotropy, -MOST_ANISOTROPY, MOST_ANISOTROPY);
    let even = 2.0 * u - 1.0;
    if abs(g) < 1e-3 {
        // The other way divides by it.
        return clamp(even + 1.5 * g * (1.0 - even * even), -1.0, 1.0);
    }
    let part = (1.0 - g * g) / (1.0 + g * even);
    return clamp((1.0 + g * g - part * part) / (2.0 * g), -1.0, 1.0);
}

// Beyond that, numbers have too few digits for it. Light hardly turns there anyway.
const MOST_ANISOTROPY = 0.999;
