// What a path is in: colored glass, a drink, milk, and all of them at once where they overlap.
//
// A path goes into a thing where it gets through its surface from outside, and leaves it where it
// gets out again. In between it remembers the thing. What several of them do to light adds up,
// like the volumes of Cycles, and counts for whatever is in there: other glass, a stone, a lamp.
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
    things: array<Inside, 4>,
}

fn around_path(path: u32) -> Around {
    var around: Around;
    around.objects = vec4u(NOBODY);
    if HAS_INSIDES {
        around.objects = insides[path].objects;
        if any(around.objects != vec4u(NOBODY)) {
            around.things = insides[path].things;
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

// What is around light on one side of a surface.
fn around_which(is_behind: bool, around: Around, behind: Around) -> Around {
    if is_behind {
        return behind;
    }
    return around;
}

// How often the path has turned in clouds so far.
fn turns_of(path: u32) -> u32 {
    if HAS_INSIDES && view.max_turns > 0u {
        return insides[path].turns;
    }
    return 0u;
}

// Everything that is around, for light that has turned so often. After the last turn that it may
// take, it goes on straight and only loses what it would lose anyway. So a cloud that is too deep
// for the picture is not too dark, only its light has not spread as far as it should.
fn medium_of(around: Around, turns: u32) -> Medium {
    var medium: Medium;
    if HAS_INSIDES {
        for (var i = 0u; i < 4u; i++) {
            if around.objects[i] != NOBODY {
                medium.extinction += around.things[i].extinction;
                medium.scattering += around.things[i].scattering;
            }
        }
        if turns >= view.max_turns {
            return without_turns(medium);
        }
    }
    return medium;
}

// Goes in or out where light gets through the surface of something.
fn go_through(around: ptr<function, Around>, surface: Surface, inside: Inside) {
    if surface.side > 0.0 {
        go_in(around, surface.object, inside);
        return;
    }
    for (var i = 0u; i < 4u; i++) {
        if (*around).objects[i] == surface.object {
            (*around).objects[i] = NOBODY;
        }
    }
}

// Without a free place, nobody knows later that the path is in there. The next wall that it meets
// from inside then has to do. See `left_unnoticed`.
fn go_in(around: ptr<function, Around>, object: u32, inside: Inside) {
    if is_among((*around).objects, object) || all(inside.extinction <= vec3f(0.0)) {
        return;
    }
    for (var i = 0u; i < 4u; i++) {
        if (*around).objects[i] == NOBODY {
            (*around).objects[i] = object;
            (*around).things[i] = inside;
            return;
        }
    }
}

// Whether a path meets a wall from inside of a thing, and did not know that it was in there: it
// came in through a hole, or it started there.
fn is_unnoticed(surface: Surface, objects: vec4u) -> bool {
    return surface.side < 0.0 && !is_among(objects, surface.object);
}

// What is left of light after its last stretch, if that led through the thing it has come to and
// nobody knew: `objects` are those that count already.
fn left_unnoticed(surface: Surface, inside: Inside, objects: vec4u, way: f32) -> vec3f {
    if !is_unnoticed(surface, objects) {
        return vec3f(1.0);
    }
    let medium = without_turns(Medium(inside.extinction, inside.scattering));
    return left_of_light(medium.extinction, way);
}
