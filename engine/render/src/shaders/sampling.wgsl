// Random numbers that spread evenly, and what they are turned into.

const PI = 3.141592653589793;

// The numbers one path draws. Each pair is a point of the same well-spread sequence,
// shuffled differently for every pixel and every purpose. After Burley, "Practical
// Hash-based Owen Scrambling" (2020).
struct Dice {
    sample: u32,
    pixel: u32,
}

fn roll(dice: Dice, purpose: u32) -> vec2f {
    let seed = mix_bits(dice.pixel ^ mix_bits(purpose + 0x9e3779b9u));
    let index = reverseBits(scramble(reverseBits(dice.sample), mix_bits(seed ^ 0x79c68e4au)));
    let x = reverseBits(scramble(index, mix_bits(seed ^ 0x912f69bau)));
    let y = reverseBits(scramble(second_dimension(index), mix_bits(seed ^ 0x174f18abu)));
    return vec2f(vec2u(x, y) >> vec2u(8u)) / 16777216.0;
}

// Replacing a choice made from earlier weights needs an independent number
// each time. Use different purposes. Successive samples for the same purpose
// deliberately avoid the previous numbers.
fn replaces(dice: Dice, first: u32, candidate: u32, weight: f32, total: f32) -> bool {
    return roll(dice, first + candidate).x * total < weight;
}

// Sobol's second dimension with its bits reversed: each bit is the parity of all bits
// of `index` at places that contain its own place.
fn second_dimension(index: u32) -> u32 {
    var bits = index;
    bits ^= (bits >> 1u) & 0x55555555u;
    bits ^= (bits >> 2u) & 0x33333333u;
    bits ^= (bits >> 4u) & 0x0f0f0f0fu;
    bits ^= (bits >> 8u) & 0x00ff00ffu;
    bits ^= (bits >> 16u) & 0x0000ffffu;
    return bits;
}

// Owen scrambling of a number whose bits are reversed. The constants are by Nathan
// Vegdahl, https://psychopath.io/post/2021_01_30_building_a_better_lk_hash
fn scramble(reversed: u32, seed: u32) -> u32 {
    var bits = reversed;
    bits ^= bits * 0x3d20adeau;
    bits += seed;
    bits *= (seed >> 16u) | 1u;
    bits ^= bits * 0x05526c56u;
    bits ^= bits * 0x53a22864u;
    return bits;
}

fn mix_bits(value: u32) -> u32 {
    var bits = value;
    bits ^= bits >> 16u;
    bits *= 0x85ebca6bu;
    bits ^= bits >> 13u;
    bits *= 0xc2b2ae35u;
    bits ^= bits >> 16u;
    return bits;
}

// Even spread over a disk of radius 1, keeping neighbors together. After Shirley and
// Chiu, "A Low Distortion Map Between Disk and Square" (1997).
fn on_disk(u: vec2f) -> vec2f {
    let p = 2.0 * u - 1.0;
    if all(p == vec2f(0.0)) {
        return vec2f(0.0);
    }
    if abs(p.x) > abs(p.y) {
        let angle = PI / 4.0 * p.y / p.x;
        return p.x * vec2f(cos(angle), sin(angle));
    }
    let angle = PI / 2.0 - PI / 4.0 * p.x / p.y;
    return p.y * vec2f(cos(angle), sin(angle));
}

// A direction above the plane of `normal`, more often where a matte surface sends more
// light. Its probability density is its cosine divided by pi.
fn on_matte_hemisphere(u: vec2f, normal: vec3f) -> vec3f {
    let d = on_disk(u);
    let height = sqrt(max(0.0, 1.0 - dot(d, d)));
    return basis_around(normal) * vec3f(d, height);
}

// Two directions at right angles to `z` and to each other. After Duff and others,
// "Building an Orthonormal Basis, Revisited" (2017).
fn basis_around(z: vec3f) -> mat3x3f {
    let s = select(-1.0, 1.0, z.z >= 0.0);
    let a = -1.0 / (s + z.z);
    let b = z.x * z.y * a;
    return mat3x3f(vec3f(1.0 + s * z.x * z.x * a, s * b, -s * z.x), vec3f(b, s + z.y * z.y * a, -z.y), z);
}

// How much to trust a sample when another way could have found it too. After Veach.
fn trust(own: f32, other: f32) -> f32 {
    if own <= 0.0 {
        return 0.0;
    }
    // Divided first, because the squares of large densities do not fit.
    let ratio = other / own;
    return 1.0 / (1.0 + ratio * ratio);
}
