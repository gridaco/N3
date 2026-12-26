// The questions about a ray. A walk through the scene answers them. There are two kinds of walks,
// one in `trace_software.wgsl` and the other in `trace_hardware.wgsl`. A ray only meets objects
// that some of its `rays` see. Their names are in `roles.wgsl`.

const NO_ANSWER = Hit(-1.0, 0u, 0u, 1u, vec2f(0.0));

fn closest_hit(ray: Ray, rays: u32) -> Hit {
    var place = NO_PLACE;
    return next_hit(ray, rays, &place);
}

// What comes after a `place` where the ray has gone through a surface. That becomes the place of
// the next one.
fn next_hit(ray: Ray, rays: u32, place: ptr<function, Place>) -> Hit {
    return search_if_sound(ray, rays, place, false);
}

// The first thing found in the ray's way, not necessarily the closest.
fn any_hit(ray: Ray, rays: u32) -> Hit {
    var place = NO_PLACE;
    return search_if_sound(ray, rays, &place, true);
}

fn search_if_sound(ray: Ray, rays: u32, place: ptr<function, Place>, any: bool) -> Hit {
    if !is_sound(ray) {
        return NO_ANSWER;
    }
    var walk = begin_walk(ray, rays, start_in(ANYWHERE));
    walk.is_careful = KNOWS_PLACES;
    if (*place).distance >= 0.0 {
        begin_again(&walk, ray, rays, *place);
    }
    while !walk.is_done {
        if !walk_on(&walk, any) {
            return NO_ANSWER;
        }
    }
    *place = place_of(walk);
    return hit_of(walk);
}

// The surface that a ray starts on, if something else may be in the same place.
struct Start {
    // Or IN_THE_AIR, or ANYWHERE.
    object: u32,
    // Upright on the surface, to the outside of the object.
    outside: vec3f,
    // The ray starts no further off than this, and rounding moves the surface no further. In meters.
    rounding: f32,
}

// Nothing else is where the ray starts.
const IN_THE_AIR = NOBODY;
// Nobody knows what is there.
const ANYWHERE = NOBODY - 1u;

// No surface that anything touches.
fn start_in(place: u32) -> Start {
    return Start(place, vec3f(0.0), 0.0);
}

// How every walk begins. If something may touch what the ray starts on, the walk begins a little
// before that, to meet it.
fn set_out(walk: ptr<function, Walk>, ray: Ray, start: Start) {
    (*walk).ray = ray;
    (*walk).start = select(IN_THE_AIR, start.object, TOUCHES || ORDERED);
    // Most walks only ask what is closer, and take notice if something else is almost as close.
    (*walk).is_careful = KNOWS_PLACES && (*walk).start != IN_THE_AIR;
    if TOUCHES && start.object < ANYWHERE {
        let speed = length(ray.direction);
        let slope = dot(start.outside, ray.direction) / speed;
        let rounding = start.rounding / speed;
        let back = (4.0 * rounding + LOOKS_BACK / speed) / max(abs(slope), FLATTEST);
        (*walk).back = back;
        (*walk).ray.origin -= back * ray.direction;
        keep(START, Place(0.0, start.object, order_of(role_of(start.object), slope), rounding, slope));
    }
}

// The same ray again, from its start or behind the `last` surface that it has gone through.
fn set_out_again(walk: ptr<function, Walk>, ray: Ray, rays: u32, last: Place) {
    (*walk).rays = rays;
    (*walk).best = NOTHING_MET;
    (*walk).is_crowded = false;
    (*walk).is_done = false;
    (*walk).ray.t_min = ray.t_min;
    (*walk).ray.t_max = ray.t_max;
    if TOUCHES {
        (*walk).ray.t_max += (*walk).back;
    }
    if GOES_ON {
        (*walk).last = Met(last.distance, last.object);
        keep(LAST, last);
        // What is in the same place may be behind the last surface though it looks a little closer.
        (*walk).ray.t_min = max(ray.t_min, last.distance - widest_gap((*walk).ray, last.distance));
    }
}

// The least that is always at hand about a surface.
struct Met {
    distance: f32,
    object: u32,
}

// The rest is only needed if surfaces are close to each other. A thread has few registers, and
// without this rest in them, every step is faster. So it is kept aside, for three surfaces: the
// best one, the last one, and the one that the ray starts on.
const BEST = 0u;
const LAST = 3u;
const START = 6u;
const WORDS_ASIDE = 9u;
var<private> aside: array<u32, WORDS_ASIDE>;

fn keep(which: u32, place: Place) {
    if KNOWS_PLACES {
        aside[which] = place.order;
        aside[which + 1u] = bitcast<u32>(place.rounding);
        aside[which + 2u] = bitcast<u32>(place.slope);
    }
}

fn kept(which: u32, distance: f32, object: u32) -> Place {
    if !KNOWS_PLACES {
        return Place(distance, object, 0u, 0.0, 1.0);
    }
    return Place(distance, object, aside[which], bitcast<f32>(aside[which + 1u]), bitcast<f32>(aside[which + 2u]));
}

// Where a walk has ended.
fn place_of(walk: Walk) -> Place {
    if KNOWS_PLACES && walk.is_careful {
        return kept(BEST, walk.best.distance, walk.best.object);
    }
    return alone_at(Met(walk.best.distance, walk.best.object));
}

// Nothing else is there, so nobody asks for more.
fn alone_at(met: Met) -> Place {
    return Place(met.distance, met.object, 0u, 0.0, 1.0);
}

// If a walk that is done has found several surfaces close to each other, it looks again, and
// carefully now. False: there is no need.
fn looks_again(walk: ptr<function, Walk>, ray: Ray) -> bool {
    if !KNOWS_PLACES || (*walk).is_careful || !(*walk).is_crowded {
        return false;
    }
    let closest = (*walk).best.distance;
    begin_again(walk, ray, (*walk).rays, alone_at((*walk).last));
    (*walk).is_careful = true;
    // There is nothing before that.
    (*walk).ray.t_min = max((*walk).ray.t_min, closest - widest_gap((*walk).ray, closest));
    return true;
}

// What a walk has found, as seen from the start of the ray.
fn hit_of(walk: Walk) -> Hit {
    var hit = walk.best;
    if TOUCHES && hit.distance >= 0.0 {
        hit.distance = max(hit.distance - walk.back, 0.0);
    }
    return hit;
}

// Whether the ray meets this next, as far as the walk knows, if only distances count.
fn is_closest(walk: ptr<function, Walk>, found: Met) -> bool {
    let last = (*walk).last;
    let best = Met((*walk).best.distance, (*walk).best.object);
    if GOES_ON && (found.distance <= 0.0 || (last.distance >= 0.0 && !is_closer(last, found))) {
        return false;
    }
    let is_first = best.distance < 0.0 || is_closer(found, best);
    if KNOWS_PLACES {
        let is_close = best.distance >= 0.0 && abs(found.distance - best.distance) <= widest_gap((*walk).ray, found.distance);
        if is_close {
            (*walk).is_crowded |= found.object != best.object;
        } else if is_first {
            (*walk).is_crowded = false;
        }
    }
    return is_first;
}

// Of equals, one is in front of the other nevertheless, so that a ray goes through both.
fn is_closer(a: Met, b: Met) -> bool {
    return a.distance < b.distance || (a.distance == b.distance && a.object < b.object);
}

// The same if everything counts. Then the walk keeps its place.
fn comes_next(walk: ptr<function, Walk>, found: Place) -> bool {
    let ray = (*walk).ray;
    let last = (*walk).last;
    let best = (*walk).best;
    let gap = widest_gap(ray, found.distance);
    let is_at_start = (*walk).start != IN_THE_AIR && found.distance - (*walk).back <= gap;
    if is_at_start && has_left(walk, found) {
        return false;
    }
    if GOES_ON && last.distance >= 0.0 && found.distance - last.distance <= gap {
        if !is_in_front(ray, kept(LAST, last.distance, last.object), found) {
            return false;
        }
    }
    let is_close = best.distance >= 0.0 && abs(found.distance - best.distance) <= gap;
    var is_first = best.distance < 0.0 || found.distance < best.distance;
    if is_close {
        is_first = is_in_front(ray, found, kept(BEST, best.distance, best.object));
        (*walk).is_crowded |= found.object != best.object;
    } else if is_first {
        (*walk).is_crowded = is_at_start;
    }
    if is_first {
        keep(BEST, found);
    }
    return is_first;
}

// Whether a ray had a surface behind it already when it started, though it is in the same place as the
// one that the ray starts on, or close to it.
fn has_left(walk: ptr<function, Walk>, found: Place) -> bool {
    let ahead = found.distance - (*walk).back;
    // The flatter the ray is, the farther away along it something is that is a little higher.
    let unsure = found.rounding / max(abs(found.slope), FLATTEST);
    if ahead > unsure {
        return false;
    }
    if !TOUCHES || (*walk).start == ANYWHERE {
        // What starts on one of several surfaces in the same place has left all of them. If there is
        // no order, nobody asks.
        return ORDERED;
    }
    // Rays start a little off their surfaces, to be clear of them.
    let start = kept(START, 0.0, (*walk).start);
    if ahead < -unsure - 2.0 * start.rounding / max(abs(start.slope), FLATTEST) {
        return true;
    }
    let deed = deed_of(start.order);
    let found_deed = deed_of(found.order);
    if deed == STOPS && found_deed == STOPS && !ORDERED {
        return ahead < 0.0;
    }
    if rank_in(start.order) != rank_in(found.order) {
        return true;
    }
    switch deed {
        case STOPS: {
            // Whatever lets light through lies on top of it.
            return found_deed != PASSES && found_deed != ENTERS;
        }
        case PASSES: {
            // Things have sheets on their outside.
            return found_deed != ENTERS && !(found_deed == STOPS && found.slope < 0.0);
        }
        default: {
            let is_next = (start.object < found.object) == (deed == LEAVES);
            return found_deed < deed || (found_deed == deed && !is_next);
        }
    }
}

// What touches a small thing can be larger, like the ground, and rounding moves it further up or
// down: by up to so many meters if it is ten kilometers wide.
const LOOKS_BACK = 1e-3;

// Threads that run together do every step together: while some look at a fork, those at a leaf
// have to wait. Rays meet more forks than leaves, so all take up to so many steps at forks, and
// then one at a leaf. That takes as long as two steps of other loops.
const FORKS_PER_LEAF = 3u;

// Takes the next few steps. False: the thread has to stop here, and the walk has no end.
fn walk_on(walk: ptr<function, Walk>, any: bool) -> bool {
    var steps = 0u;
    for (var i = 0u; i < FORKS_PER_LEAF; i++) {
        if !(*walk).is_done && is_at_fork(walk) {
            look_at_fork(walk);
            steps += 1u;
        }
    }
    if !(*walk).is_done && !is_at_fork(walk) {
        look_at_leaf(walk, any);
        steps += 1u;
    }
    return may_do(2u, steps * WORK_PER_SEARCH_STEP);
}

// Whether a ray has a start, a direction and an end. A search with anything else would
// say nothing, and nobody knows what ray hardware does with it. Looks at the bits,
// because the card's compiler takes for granted that all numbers are finite.
fn is_sound(ray: Ray) -> bool {
    let start = bitcast<vec4u>(vec4f(ray.origin, ray.t_min)) & vec4u(0x7f800000u);
    let way = bitcast<vec4u>(vec4f(ray.direction, ray.t_max)) & vec4u(0x7f800000u);
    let finite = all(start != vec4u(0x7f800000u)) && all(way != vec4u(0x7f800000u));
    return finite && any(ray.direction != vec3f(0.0));
}
