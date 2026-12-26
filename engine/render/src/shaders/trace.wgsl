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
    while !walk.is_done || (!any && looks_again(&walk, ray)) {
        if !walk_on(&walk, any) {
            return NO_ANSWER;
        }
        if walk.asks {
            hear(&walk, has_hole(ray, asked_about(&walk)));
        }
    }
    *place = place_of(walk);
    return hit_of(&walk);
}

// For programs that only meet the walls of one object, and know nothing of places. Where two parts of
// it have a wall in common, a walk ends at the way out of one and not at the way into the other,
// though rounding may have moved that closer by as much as this. The hardware does not do that.
override EXITS_FIRST: bool = false;
var<private> lead_of_exits: f32;

// The surface that a ray starts on, if something else may be in the same place.
struct Start {
    // Or IN_THE_AIR, or ANYWHERE.
    object: u32,
    // Upright on the surface, to the outside of the object.
    outside: vec3f,
    // How far off its surface the ray starts, in meters.
    off: f32,
    // The same or more, if rounding may have moved the surface further.
    rounding: f32,
}

// Nothing else is where the ray starts.
const IN_THE_AIR = NOBODY;
// Nobody knows what is there.
const ANYWHERE = NOBODY - 1u;

// No surface that anything touches.
fn start_in(place: u32) -> Start {
    return Start(place, vec3f(0.0), 0.0, 0.0);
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
        let order = order_of(role_of(start.object), slope);
        let surface = back - start.off / speed / max(abs(slope), FLATTEST);
        keep(START, Place(0.0, start.object, order, rounding, slope, surface));
    }
}

// Whether the ray enters another part of the object that it starts on, where it leaves one. Everything
// else of this object that the ray has behind it, it has left.
fn enters_next_part(walk: ptr<function, Walk>, found: Place) -> bool {
    var start = kept(START, Met(0.0, found.object));
    // The walk begins further back, but its surface is there. Its slope is the one in the world, and in
    // a shape that was stretched, angles are others. So only the distance counts.
    start.distance = start.until;
    return deed_of(found.order) == ENTERS && is_next_part((*walk).ray, start, found);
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
    if KNOWS_PLACES {
        aside[BEST + UNTIL] = bitcast<u32>(FARTHEST);
        aside[PASSED_OVER] = NOBODY_ELSE;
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
const LAST = 4u;
const START = 8u;
// Four words for each: its order, its rounding, its slope and this. For the best one, it is as far as
// the walk knows, and counts before there is one. For the start, it is how far away its surface is.
const UNTIL = 3u;
// Whether a careful walk has passed over something because another thing comes before it.
const PASSED_OVER = 12u;
const NOBODY_ELSE = 0u;
const SOMETHING = 1u;
// That other thing does not come next either. So the walk has to look again.
const PERHAPS_THE_NEXT = 2u;
const WORDS_ASIDE = 13u;
var<private> aside: array<u32, WORDS_ASIDE>;

fn keep(which: u32, place: Place) {
    if KNOWS_PLACES {
        aside[which] = place.order;
        aside[which + 1u] = bitcast<u32>(place.rounding);
        aside[which + 2u] = bitcast<u32>(place.slope);
        aside[which + UNTIL] = bitcast<u32>(place.until);
    }
}

fn kept(which: u32, met: Met) -> Place {
    if !KNOWS_PLACES {
        return alone_at(met);
    }
    let words = vec3u(aside[which + 1u], aside[which + 2u], aside[which + UNTIL]);
    let rest = bitcast<vec3f>(words);
    return Place(met.distance, met.object, aside[which], rest.x, rest.y, rest.z);
}

// Where a walk has ended.
fn place_of(walk: Walk) -> Place {
    let met = Met(walk.best.distance, walk.best.object);
    if KNOWS_PLACES && walk.is_careful {
        return kept(BEST, met);
    }
    return alone_at(met);
}

// Nothing else is there, so nobody asks for more.
fn alone_at(met: Met) -> Place {
    return Place(met.distance, met.object, 0u, 0.0, 1.0, met.distance);
}

// If a walk that is done has found several surfaces close to each other, it looks again, and
// carefully now. A careful one may have to do that once more. False: there is no need.
fn looks_again(walk: ptr<function, Walk>, ray: Ray) -> bool {
    if !KNOWS_PLACES {
        return false;
    }
    let is_careful = (*walk).is_careful;
    let is_unsure = select((*walk).is_crowded, aside[PASSED_OVER] == PERHAPS_THE_NEXT, is_careful);
    if !is_unsure {
        return false;
    }
    let found = (*walk).best.distance;
    let until = aside[BEST + UNTIL];
    var last = alone_at((*walk).last);
    if is_careful {
        last = kept(LAST, (*walk).last);
    }
    begin_again(walk, ray, (*walk).rays, last);
    if is_careful {
        // Now this is known from the beginning, and says of everything whether it can be the next.
        aside[BEST + UNTIL] = until;
    }
    (*walk).is_careful = true;
    // The next one is no further away than that from what the walk has found.
    let gap = widest_gap((*walk).ray, found);
    (*walk).ray.t_min = max((*walk).ray.t_min, found - gap);
    (*walk).ray.t_max = min((*walk).ray.t_max, found + gap);
    return true;
}

// What a walk has found.
fn hit_of(walk: ptr<function, Walk>) -> Hit {
    return seen_from_start(walk, (*walk).best);
}

// A walk may begin a little before the ray does.
fn seen_from_start(walk: ptr<function, Walk>, met: Hit) -> Hit {
    var hit = met;
    if TOUCHES && hit.distance >= 0.0 {
        hit.distance = max(hit.distance - (*walk).back, 0.0);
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
        let apart = abs(found.distance - best.distance);
        let gap = widest_gap((*walk).ray, found.distance);
        if best.distance >= 0.0 && apart <= gap {
            // Parts of one object are in the same place only if they are closer than that.
            (*walk).is_crowded |= found.object != best.object || (TOUCHES && apart <= SAME_WALL * gap);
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
    let stretch = stretch_of(ray, found);
    if GOES_ON && last.distance >= 0.0 {
        let place = kept(LAST, last);
        if stretch.y < place.until || (stretch.x <= place.until && !comes_before(ray, place, found)) {
            return false;
        }
    }
    let is_alone = best.distance < 0.0;
    let rival = kept(BEST, Met(best.distance, best.object));
    if !is_alone && abs(found.distance - best.distance) <= gap {
        (*walk).is_crowded |= found.object != best.object || is_shared_wall(ray, found, rival);
    } else if is_alone || found.distance < best.distance {
        // What is this close to the start may be in the same place as that.
        (*walk).is_crowded = (*walk).start != IN_THE_AIR && found.distance - (*walk).back <= gap;
    }
    var next = found;
    next.until = min(stretch.y, bitcast<f32>(aside[BEST + UNTIL]));
    aside[BEST + UNTIL] = bitcast<u32>(next.until);
    if stretch.x > next.until {
        return false;
    }
    if !is_alone {
        if stretch_of(ray, rival).x <= next.until {
            aside[PASSED_OVER] = max(aside[PASSED_OVER], SOMETHING);
            if comes_before(ray, rival, found) {
                return false;
            }
        } else if aside[PASSED_OVER] == SOMETHING {
            aside[PASSED_OVER] = PERHAPS_THE_NEXT;
        }
    }
    keep(BEST, next);
    return true;
}

// Whether a ray had a surface behind it already when it started. The walk may begin before that, and
// comes by there.
fn is_behind_start(walk: ptr<function, Walk>, found: Place) -> bool {
    if (*walk).start == IN_THE_AIR {
        return false;
    }
    let ahead = found.distance - (*walk).back;
    if TOUCHES && ahead < 0.0 && found.object == (*walk).start && !enters_next_part(walk, found) {
        return true;
    }
    return ahead <= widest_gap((*walk).ray, found.distance) && has_left(walk, found);
}

// The same for something in the same place as the surface that the ray starts on, or close to it.
fn has_left(walk: ptr<function, Walk>, found: Place) -> bool {
    if found.object == (*walk).start {
        // Nobody asks about what it has behind it of this object. See `enters_next_part`.
        return false;
    }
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
    let start = kept(START, Met(0.0, (*walk).start));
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
