// Runs a material's network: a list of small steps that work out what the settings of the
// material are at one place. It matches `scene/network.rs` and what is in `scene/network`.
//
// Nothing has to be translated for the graphics card when a network changes, so changes
// show at once.
//
// A row of `steps` says what to do, where the numbers for it are, and where the result
// goes. Some steps have more numbers in the rows that follow.
//
//   x: the step, then the places of its result, of a and of b, 8 bits each
//   y: the places of c and d, 8 bits each, then a small number in 16 bits
//   z: a larger number

// So many results are kept at a time. With twice as many, all materials would take longer, also
// those that need two.
const PLACES = 16u;
// The host accepts no longer networks.
const MOST_ROWS = 512u;

const STEP_SET = 0u;
const STEP_VALUE = 1u;
const STEP_NAMED = 2u;
const STEP_POSITION = 3u;
const STEP_NORMAL = 4u;
const STEP_TEXTURE = 5u;
const STEP_BEND = 6u;
const STEP_MIX = 7u;
const STEP_CHOOSE = 8u;
const STEP_PICK = 9u;
const STEP_COMBINE = 10u;
const STEP_TRANSFORM = 11u;
const STEP_NOISE = 12u;
const STEP_TO_WORLD = 13u;

// The steps with one input, in the order of `Unary`.
const STEP_ABSOLUTE = 32u;
const STEP_SIGN = 33u;
const STEP_FLOOR = 34u;
const STEP_CEILING = 35u;
const STEP_ROUND = 36u;
const STEP_FRACTION = 37u;
const STEP_SQUARE_ROOT = 38u;
const STEP_EXPONENTIAL = 39u;
const STEP_LOGARITHM = 40u;
const STEP_SINE = 41u;
const STEP_COSINE = 42u;
const STEP_TANGENT = 43u;
const STEP_ARC_SINE = 44u;
const STEP_ARC_COSINE = 45u;
const STEP_LENGTH = 46u;
const STEP_NORMALIZE = 47u;
const STEP_TO_HSV = 48u;
const STEP_FROM_HSV = 49u;

// The steps with two inputs, in the order of `Binary`.
const STEP_ADD = 64u;
const STEP_SUBTRACT = 65u;
const STEP_MULTIPLY = 66u;
const STEP_DIVIDE = 67u;
const STEP_MODULO = 68u;
const STEP_POWER = 69u;
const STEP_MINIMUM = 70u;
const STEP_MAXIMUM = 71u;
const STEP_ARC_TANGENT = 72u;
const STEP_DOT = 73u;
const STEP_CROSS = 74u;

// Whoever uses this has a `Look` and a function `put`, which takes the settings: `look.wgsl`
// or `holes.wgsl`.
fn run_network(first: u32, count: u32, surface: Surface, look: ptr<function, Look>) {
    var results: array<vec4f, PLACES>;
    var row = first;
    while row < first + min(count, MOST_ROWS) && may_do(1u, WORK_PER_ROW) {
        let step = steps[row];
        row++;
        let a = results[(step.x >> 16u) % PLACES];
        // Only where the others are. To look at them takes time, and few steps need them.
        let b = (step.x >> 24u) % PLACES;
        let c = step.y % PLACES;
        let d = (step.y >> 8u) % PLACES;
        let small = step.y >> 16u;
        var result: vec4f;
        switch step.x & 0xffu {
            case STEP_SET: {
                put(look, surface.side, step.z, a);
                continue;
            }
            case STEP_VALUE: {
                result = numbers_in(row);
                row++;
            }
            case STEP_NAMED: {
                result = named_value(surface, step.z, numbers_in(row));
                row++;
            }
            case STEP_POSITION: {
                result = vec4f(position_in(surface, small), 1.0);
            }
            case STEP_NORMAL: {
                result = vec4f(normal_in(surface, small), 1.0);
            }
            case STEP_TEXTURE: {
                result = read_texture(step.z, a.xy, vec2u(small & 0xffu, small >> 8u), numbers_in(row));
                row++;
            }
            case STEP_BEND: {
                result = vec4f(bent_normal(surface, a.xyz, results[b]), 1.0);
            }
            case STEP_MIX: {
                result = mix(a, results[b], results[c]);
            }
            case STEP_CHOOSE: {
                result = select(results[d], results[c], a > results[b]);
            }
            case STEP_PICK: {
                result = vec4f(a[small & 3u], a[(small >> 2u) & 3u], a[(small >> 4u) & 3u], a[(small >> 6u) & 3u]);
            }
            case STEP_COMBINE: {
                result = vec4f(a.x, results[b].x, results[c].x, results[d].x);
            }
            case STEP_TRANSFORM: {
                let v = vec4f(a.xyz, 1.0);
                result = vec4f(dot(numbers_in(row), v), dot(numbers_in(row + 1u), v), dot(numbers_in(row + 2u), v), a.w);
                row += 3u;
            }
            case STEP_NOISE: {
                result = vec4f(fractal_noise(a.xyz, small, results[b].x, results[c].x));
            }
            case STEP_TO_WORLD: {
                let to_world = objects[surface.object].to_world;
                result = vec4f(dot(to_world[0].xyz, a.xyz), dot(to_world[1].xyz, a.xyz), dot(to_world[2].xyz, a.xyz), 1.0);
            }
            default: {
                if (step.x & 0xffu) < STEP_ADD {
                    result = of_one(step.x & 0xffu, a);
                } else {
                    result = of_two(step.x & 0xffu, a, results[b]);
                }
            }
        }
        results[(step.x >> 8u) % PLACES] = result;
    }
}

fn numbers_in(row: u32) -> vec4f {
    return bitcast<vec4f>(steps[row]);
}

fn of_one(step: u32, a: vec4f) -> vec4f {
    switch step {
        case STEP_ABSOLUTE: { return abs(a); }
        case STEP_SIGN: { return sign(a); }
        case STEP_FLOOR: { return floor(a); }
        case STEP_CEILING: { return ceil(a); }
        case STEP_ROUND: { return floor(a + 0.5); }
        case STEP_FRACTION: { return a - floor(a); }
        case STEP_SQUARE_ROOT: { return sqrt(max(a, vec4f(0.0))); }
        case STEP_EXPONENTIAL: { return exp(a); }
        case STEP_LOGARITHM: { return select(vec4f(0.0), log(max(a, vec4f(1e-37))), a > vec4f(0.0)); }
        case STEP_SINE: { return sin(a); }
        case STEP_COSINE: { return cos(a); }
        case STEP_TANGENT: { return tan(a); }
        case STEP_ARC_SINE: { return asin(clamp(a, vec4f(-1.0), vec4f(1.0))); }
        case STEP_ARC_COSINE: { return acos(clamp(a, vec4f(-1.0), vec4f(1.0))); }
        case STEP_LENGTH: { return vec4f(length(a.xyz)); }
        case STEP_NORMALIZE: { return vec4f(a.xyz / max(length(a.xyz), 1e-37), 1.0); }
        case STEP_TO_HSV: { return vec4f(hsv_from_rgb(a.xyz), a.w); }
        default: { return vec4f(rgb_from_hsv(a.xyz), a.w); }
    }
}

fn of_two(step: u32, a: vec4f, b: vec4f) -> vec4f {
    switch step {
        case STEP_ADD: { return a + b; }
        case STEP_SUBTRACT: { return a - b; }
        case STEP_MULTIPLY: { return a * b; }
        case STEP_DIVIDE: { return divided(a, b); }
        case STEP_MODULO: { return a - b * floor(divided(a, b)); }
        case STEP_POWER: { return raised(a, b); }
        case STEP_MINIMUM: { return min(a, b); }
        case STEP_MAXIMUM: { return max(a, b); }
        case STEP_ARC_TANGENT: { return angle_of(a, b); }
        case STEP_DOT: { return vec4f(dot(a.xyz, b.xyz)); }
        default: { return vec4f(cross(a.xyz, b.xyz), 1.0); }
    }
}

// Zero for a point in the middle, where cards differ.
fn angle_of(y: vec4f, x: vec4f) -> vec4f {
    let middle = (x == vec4f(0.0)) & (y == vec4f(0.0));
    return select(atan2(y, x), vec4f(0.0), middle);
}

// Zero where there is no answer.
fn divided(a: vec4f, b: vec4f) -> vec4f {
    return select(a / b, vec4f(0.0), b == vec4f(0.0));
}

// Numbers below zero can only be raised to whole numbers. Everything else gives zero.
fn raised(a: vec4f, b: vec4f) -> vec4f {
    let size = pow(max(abs(a), vec4f(1e-37)), b);
    let is_whole = b == floor(b);
    let is_odd = abs(b - 2.0 * floor(0.5 * b)) == vec4f(1.0);
    let below = select(vec4f(0.0), select(size, -size, is_odd), is_whole);
    let raised = select(below, size, a > vec4f(0.0));
    return select(raised, select(vec4f(0.0), vec4f(1.0), b == vec4f(0.0)), a == vec4f(0.0));
}

// Hue, saturation and value, each from 0 to 1, by the rules of Open Shading Language.
fn hsv_from_rgb(c: vec3f) -> vec3f {
    let most = max(c.r, max(c.g, c.b));
    let range = most - min(c.r, min(c.g, c.b));
    if most <= 0.0 || range <= 0.0 {
        return vec3f(0.0, 0.0, most);
    }
    var hue: f32;
    if c.r >= most {
        hue = (c.g - c.b) / range;
    } else if c.g >= most {
        hue = 2.0 + (c.b - c.r) / range;
    } else {
        hue = 4.0 + (c.r - c.g) / range;
    }
    return vec3f(fract(hue / 6.0), range / most, most);
}

fn rgb_from_hsv(c: vec3f) -> vec3f {
    let place = 6.0 * fract(c.x);
    let shares = clamp(vec3f(abs(place - 3.0) - 1.0, 2.0 - abs(place - 2.0), 2.0 - abs(place - 4.0)), vec3f(0.0), vec3f(1.0));
    return c.z * mix(vec3f(1.0), shares, c.y);
}

const SPACE_SHAPE = 0u;

fn position_in(surface: Surface, space: u32) -> vec3f {
    if space != SPACE_SHAPE {
        return surface.position - surroundings.zero;
    }
    let first = shapes[objects[surface.object].shape].first_point;
    return surface.weights.x * points[first + surface.corners.x].xyz
        + surface.weights.y * points[first + surface.corners.y].xyz
        + surface.weights.z * points[first + surface.corners.z].xyz;
}

// It points outside, wherever the ray came from.
fn normal_in(surface: Surface, space: u32) -> vec3f {
    if space != SPACE_SHAPE {
        return surface.side * surface.normal;
    }
    return normalize(outward(surface));
}

// The normal in the shape's own space, not of length one.
fn outward(surface: Surface) -> vec3f {
    let shape = shapes[objects[surface.object].shape];
    if shape.normals.spread != SPREAD_NONE {
        return given_normal(shape, surface);
    }
    let a = points[shape.first_point + surface.corners.x].xyz;
    let b = points[shape.first_point + surface.corners.y].xyz;
    let c = points[shape.first_point + surface.corners.z].xyz;
    return normalize(cross(b - a, c - a));
}

// A normal that was given relative to the surface, as in a normal map: x along the tangent,
// y across it, z upright. The tangent comes with the side that y goes to. Everything is
// blended and turned by the rules of MikkTSpace, http://www.mikktspace.com.
fn bent_normal(surface: Surface, way: vec3f, tangent: vec4f) -> vec3f {
    let upright = outward(surface);
    let across = tangent.w * cross(upright, tangent.xyz);
    let bent = to_world_normal(objects[surface.object], way.x * tangent.xyz + way.y * across + way.z * upright);
    if dot(bent, bent) == 0.0 {
        return surface.side * surface.normal;
    }
    return normalize(bent);
}

// A list entry in `words`: the number of the name, where its values start, and how they
// are spread, with the count of numbers in each value 8 bits higher.
const NAMED_WORDS = 3u;

// What the shape says under this name, blended between the corners of the triangle.
fn named_value(surface: Surface, name: u32, otherwise: vec4f) -> vec4f {
    let shape = shapes[objects[surface.object].shape];
    for (var i = 0u; i < shape.named_count && may_do(1u, WORK_PER_ROW); i++) {
        let entry = shape.first_named + NAMED_WORDS * i;
        if words[entry] == name {
            let width = words[entry + 2u] >> 8u;
            return blended(words[entry + 1u], width, words[entry + 2u] & 0xffu, surface);
        }
    }
    return otherwise;
}

// A single number comes in all four places. Otherwise what is missing is 0, and the last
// one is 1.
fn blended(first: u32, width: u32, spread: u32, surface: Surface) -> vec4f {
    let at = first + width * places(spread, surface);
    var value = vec4f(blended_word(at, surface), 0.0, 0.0, 1.0);
    if width == 1u {
        return value.xxxx;
    }
    value.y = blended_word(at + 1u, surface);
    if width > 2u {
        value.z = blended_word(at + 2u, surface);
    }
    if width > 3u {
        value.w = blended_word(at + 3u, surface);
    }
    return value;
}

fn blended_word(at: vec3u, surface: Surface) -> f32 {
    return dot(surface.weights, bitcast<vec3f>(vec3u(words[at.x], words[at.y], words[at.z])));
}
