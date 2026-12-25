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
    var walk = begin_walk(ray, rays, *place);
    while !walk.is_done {
        if !walk_on(&walk, any) {
            return NO_ANSWER;
        }
    }
    *place = walk.place;
    return walk.best;
}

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
