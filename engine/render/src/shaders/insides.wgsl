// What a path is in: colored glass, a drink, milk, and all of them at once where they overlap.
//
// A path goes into a thing where it gets through its surface from outside, and leaves it where it
// gets out again. In between it remembers the thing. What several of them do to light adds up,
// like the volumes of Cycles, and counts for whatever is in there: other glass, a stone, a lamp.
//
// How much a surface mirrors and bends light still does not depend on what else is around it. All
// have their index of refraction against air, also where glass touches a drink. If they should
// know better one day, this is the place that can tell them what is on the other side.

// What is around a path, or around a ray to a light.
struct Around {
    // As in `Insides`.
    objects: vec4u,
    // The row of `insides` that says what these objects are like.
    row: u32,
    // Except for the one that light goes through right now. That one is in this place, and NOBODY
    // has written it down yet.
    place: u32,
    thing: Inside,
    // The path has turned in a cloud, and will soon have to end. See `is_time_to_leave`.
    is_leaving: bool,
}

// What some row of `insides` says.
fn around_row(row: u32) -> Around {
    var around = Around(vec4u(NOBODY), row, NOBODY, Inside(), false);
    if HAS_INSIDES {
        around.objects = insides[row].objects;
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

fn thing_in(around: Around, place: u32) -> Inside {
    if place == around.place {
        return around.thing;
    }
    return insides[around.row].things[place];
}

// Writes down what is around a path from here on.
fn remember(path: u32, around: Around) {
    insides[path].objects = around.objects;
    if around.place != NOBODY {
        insides[path].things[around.place] = around.thing;
    }
}

// What is around the camera is around a path that begins there.
fn begin_inside(index: u32, path: Path, dice: Dice) {
    insides[index].objects = vec4u(NOBODY);
    insides[index].reach = FARTHEST;
    insides[index].turns = 0u;
    insides[index].behind_wall = 0.0;
    if view.is_in_something == 1u {
        let row = arrayLength(&insides) - 1u;
        insides[index].objects = insides[row].objects;
        insides[index].things = insides[row].things;
        insides[index].reach = first_reach(index, path, dice);
    }
}

// How far a path gets from where it begins until it turns for the first time, if nothing stops it.
fn first_reach(index: u32, path: Path, dice: Dice) -> f32 {
    let medium = medium_of(around_row(index), 0u);
    let way = way_by_chance(medium, chances_of_colors(medium, path.carries), roll(dice, ROLL_WAY_TO_TURN).x);
    return select(FARTHEST, view.near + way / length(path.direction), way < FARTHEST);
}

// What is around light on one side of a surface.
fn around_which(is_behind: bool, around: Around, behind: Around) -> Around {
    if is_behind {
        return behind;
    }
    return around;
}

fn behind_wall_of(path: u32) -> f32 {
    if HAS_INSIDES {
        return insides[path].behind_wall;
    }
    return 0.0;
}

// How often the path has turned in clouds so far.
fn turns_of(path: u32) -> u32 {
    if HAS_INSIDES && view.max_turns > 0u {
        return insides[path].turns;
    }
    return 0u;
}

// From inside, glass is a mirror to most directions. Light that turns in a cloud comes from all of
// them, and goes around in there for a long time. If the path ended before it is out, its light
// would be lost. So the last walls let it out straight, as if they had the index of air.
fn is_time_to_leave(stops: u32, turns: u32) -> bool {
    return turns > 0u && (turns >= view.max_turns || stops - turns + WALLS_AROUND > view.max_bounces);
}

// So many walls are usually enough to get out, also where things are in other things.
const WALLS_AROUND = 4u;

// Everything that is around, for light that has turned so often. After the last turn that it may
// take, it goes on straight and only loses what it would lose anyway. So a cloud that is too deep
// for the picture is not too dark, only its light has not spread as far as it should.
fn medium_of(around: Around, turns: u32) -> Medium {
    var medium: Medium;
    if HAS_INSIDES {
        for (var i = 0u; i < 4u; i++) {
            if around.objects[i] != NOBODY {
                let thing = thing_in(around, i);
                medium.extinction += thing.extinction;
                medium.scattering += thing.scattering;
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
            (*around).place = i;
            (*around).thing = inside;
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
