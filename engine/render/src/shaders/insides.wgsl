// What light loses inside of things: in colored glass, in a drink, and in both where they overlap.
//
// A path remembers what it is in. It goes into a thing where it gets through its surface from
// outside, and leaves it where it gets out again. What all of them take away adds up, like the
// volumes of Cycles, and counts for whatever is in there: other glass, a stone, a lamp.
//
// How much a surface mirrors and bends light still does not depend on what else is around it. All
// have their index of refraction against air, also where glass touches a drink. If they should
// know better one day, this is the place that can tell them what is on the other side.

// Whether a program knows about all this. It does not have to when nothing changes light on its
// way.
override HAS_INSIDES: bool = false;

// What is around a path, or around a ray to a light.
struct Around {
    // As in `Insides`.
    objects: vec4u,
    absorption: array<vec3f, 4>,
}

fn around_path(path: u32) -> Around {
    var around: Around;
    around.objects = vec4u(NOBODY);
    if HAS_INSIDES {
        around.objects = insides[path].objects;
        if any(around.objects != vec4u(NOBODY)) {
            around.absorption = insides[path].absorption;
        }
    }
    return around;
}

// What of that is there for rays like these. They go through the walls of what they do not see,
// and nobody tells the path when it gets out, so it has to forget those things. If it is still in
// there when it goes on with other rays, `left_unnoticed` sees to it at the wall.
fn seen_around(around: Around, rays: u32) -> Around {
    var seen = around;
    if HAS_INSIDES {
        for (var i = 0u; i < 4u; i++) {
            let object = around.objects[i];
            if object != NOBODY && (objects[object].role_and_glow & rays) == 0u {
                seen.objects[i] = NOBODY;
            }
        }
    }
    return seen;
}

// How much light is lost in all of it on every meter.
fn absorption_of(around: Around) -> vec3f {
    var sum = vec3f(0.0);
    if HAS_INSIDES {
        for (var i = 0u; i < 4u; i++) {
            sum += select(vec3f(0.0), around.absorption[i], around.objects[i] != NOBODY);
        }
    }
    return sum;
}

// Goes in or out where light gets through the surface of something. Without a free place, nobody
// knows later that the path is in there. The wall on the other side then has to do. See
// `left_unnoticed`.
fn go_through(around: ptr<function, Around>, surface: Surface, absorption: vec3f) {
    let is_known = is_among((*around).objects, surface.object);
    for (var i = 0u; i < 4u; i++) {
        let object = (*around).objects[i];
        if surface.side < 0.0 && object == surface.object {
            (*around).objects[i] = NOBODY;
            return;
        }
        if surface.side > 0.0 && !is_known && object == NOBODY && any(absorption > vec3f(0.0)) {
            (*around).objects[i] = surface.object;
            (*around).absorption[i] = absorption;
            return;
        }
    }
}

// What is left of light after a way through something that takes so much of it on every meter.
fn left_of_light(absorption: vec3f, way: f32) -> vec3f {
    return exp(-absorption * min(way, ENDLESS));
}

// For light from infinitely far away, in meters. Times any absorption, that is still a number.
const ENDLESS = 1e15;
