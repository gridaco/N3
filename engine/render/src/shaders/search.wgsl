// The programs that ask what rays meet. `solid.wgsl` or `holes.wgsl` says what rays go through.

// What a ray has gone through so far.
struct Passage {
    // It is stopped as soon as no more than this is left of it. With one number for all
    // surfaces, each stops the share of rays that it should: it is as if one long ruler was cut
    // into pieces.
    chance: f32,
    left: f32,
    surfaces: u32,
}

fn throws_shadow(hit: Hit) -> bool {
    return hit.distance < 0.0 || (objects[hit.object].role_and_glow & RAYS_SHADOW) != 0u;
}

// Looks through the middle of each pixel. `note` writes down what is there.
@compute @workgroup_size(64)
fn look(@builtin(global_invocation_id) id: vec3u) {
    let pixel = pixel_of(slice.first_cell + id.x);
    if id.x >= slice.count || any(pixel >= view.size) || is_given_up() {
        return;
    }
    // Looks for the surface that hides more than half of what is behind it, together with those
    // before it.
    var passage = Passage(0.5, 1.0, 0u);
    let ray = middle_ray(pixel);
    var place = NO_PLACE;
    var hit = next_hit(ray, RAYS_CAMERA, &place);
    while hit.distance >= 0.0 && goes_through(&passage, ray, hit) {
        hit = next_hit(ray, RAYS_CAMERA, &place);
    }
    hits[id.x] = hit;
    tell_work();
}

// Whether the rays of this program lead to lamps. If not, paths follow them.
override TO_LAMPS = false;
// Whether some of those lead to points on things that glow instead.
override TO_GLOW = false;

// Rays take very different times, and threads that run together end together. If each had only one
// ray, most would wait for the slowest. So they go on with other rays, as soon as one out of so
// many has nothing to do.
const ONE_IDLE_OF = 4u;

// Whoever has done this much leaves further rays to others, so that every ray can take many steps.
const ENOUGH_STEPS = MOST_STEPS / 4u;

// What a thread is doing.
struct Task {
    has_ray: bool,
    // Which ray of this round.
    ray: u32,
    // The lower bits of `ShadowRay.goal`, if this program knows about that.
    goal: u32,
    // Is done as well when there is no ray.
    walk: Walk,
    passage: Passage,
    // Something that the ray has met, or has gone through, throws no shadow. Lamps and the sky
    // shine through it, even where matte things see it.
    lets_light_through: bool,
    // The end of the path is known. Now it asks how far that light comes along it.
    is_for_light: bool,
}

// Searches for all rays of this round.
@compute @workgroup_size(64)
fn search() {
    if is_given_up() {
        return;
    }
    var task: Task;
    task.walk.is_done = true;
    // Whether there may be rays that nobody has taken.
    var are_more = true;
    loop {
        let is_idle = task.walk.is_done && (task.has_ray || are_more);
        let idle = threads_with(is_idle);
        let walking = threads_with(!task.walk.is_done);
        if idle + walking == 0u {
            break;
        }
        if walking == 0u || ONE_IDLE_OF * idle >= threads_with(true) {
            if is_idle {
                if task.has_ray {
                    end_walk(&task);
                }
                if !task.has_ray && are_more {
                    are_more = take_ray(&task);
                }
            }
            are_more = subgroupAll(are_more && steps_done < ENOUGH_STEPS);
        }
        if are_more {
            // As long as there is something to do for everybody, nobody has to wait.
            steps_shared = steps_done;
        }
        if !walk_on(&task.walk, TO_LAMPS && ANYTHING_STOPS_LIGHT && !has_goal(&task)) {
            if task.has_ray {
                paths[path_of(task.ray)].stops = BROKEN;
            }
            break;
        }
    }
    tell_work();
}

// Whether the ray leads to a point on something that glows. It has to find out what it meets there.
fn has_goal(task: ptr<function, Task>) -> bool {
    return TO_GLOW && (*task).goal != 0u;
}

fn path_of(ray: u32) -> u32 {
    if TO_LAMPS {
        return shadow_rays[ray].path;
    }
    return path_at(ray);
}

// Nothing gets past the first thing in the way of a lamp, wherever that is. Only if there are holes
// and the walk does not ask about them, rays have to meet one thing after the other.
const ANYTHING_STOPS_LIGHT = ASKS || !HAS_HOLES;

// The ray that a thread follows for what it is doing.
fn ray_to_follow(task: ptr<function, Task>) -> Ray {
    let number = (*task).ray;
    if TO_LAMPS {
        let to_light = shadow_rays[number];
        return Ray(to_light.origin, 0.0, to_light.direction, to_light.distance);
    }
    let path = path_at(number);
    var ray = ray_of(path, paths[path]);
    if HAS_ROLES && (*task).is_for_light && has_other_light(path) {
        ray.t_max = FARTHEST;
    }
    return ray;
}

// Whether a path is in something that lamps and the sky do not notice, because it throws no shadow.
// Chance does not say how far they shine then. Where the path turns means nothing to them.
fn has_other_light(path: u32) -> bool {
    if HAS_ROLES && view.max_turns > 0u {
        let around = insides[path].objects;
        for (var i = 0u; i < 4u; i++) {
            if around[i] != NOBODY && (objects[around[i]].role_and_glow & RAYS_SHADOW) == 0u {
                return true;
            }
        }
    }
    return false;
}

// What the ray of a path starts on.
fn start_of_ray(path: u32) -> Start {
    if !TOUCHES || view.has_starts == 0u {
        return start_in(ANYWHERE);
    }
    if (paths[path].guides & IN_A_CROWD) == 0u {
        // Where some rays see more than others, every walk has to be careful. See `note_start`.
        return start_in(select(IN_THE_AIR, ANYWHERE, HAS_ROLES));
    }
    return start_of(path);
}

// Where the walk has ended, the next rays of the path will start.
fn note_start(path: u32, walk: Walk) {
    // Other rays can meet things there that this one did not.
    let is_crowded = walk.best.distance >= 0.0 && (HAS_ROLES || walk.is_crowded);
    if is_crowded {
        let place = place_of(walk);
        set_start(path, walk.best.object, deed_of(place.order) == LEAVES, place.rounding * length(walk.ray.direction));
    } else if walk.start != IN_THE_AIR {
        paths[path].guides &= ~IN_A_CROWD;
    }
}

// Begins with the next ray of this round. False: there are no more.
fn take_ray(task: ptr<function, Task>) -> bool {
    let taken = next_number(select(TAKEN_PATHS, TAKEN_SHADOW_RAYS, TO_LAMPS));
    if taken >= select(waiting.paths, waiting.shadow_rays, TO_LAMPS) {
        return false;
    }
    let path = path_of(taken);
    if paths[path].stops == BROKEN {
        return true;
    }
    (*task).ray = taken;
    (*task).is_for_light = false;
    let ray = ray_to_follow(task);
    if !is_sound(ray) {
        paths[path].stops = BROKEN;
        return true;
    }
    (*task).has_ray = true;
    var rays = RAYS_SHADOW;
    if !TO_LAMPS {
        rays = rays_of(paths[path]);
    } else if TO_GLOW || HAS_ROLES {
        // An optical guide can use the lamp ray to check a mirror direction.
        let goal = shadow_rays[taken].goal;
        (*task).goal = goal & GOAL;
        if goal != 0u {
            rays = goal >> 24u;
        }
    }
    (*task).walk = begin_walk(ray, rays, start_of_ray(path));
    (*task).passage = Passage(chance_of(path), 1.0, 0u);
    (*task).lets_light_through = false;
    return true;
}

// Says whether something has a hole where the ray meets it.
fn answer(task: ptr<function, Task>, ray: Ray) {
    let hit = asked_about(&(*task).walk);
    let is_solid = is_held(task, hit.object);
    if !TO_LAMPS || has_goal(task) {
        hear(&(*task).walk, !is_solid && has_hole(ray, hit));
        return;
    }
    // Every surface on the way to a lamp takes its share of the light, in whatever order.
    let goes_on = !is_solid && goes_through(&(*task).passage, ray, hit);
    if is_exhausted() {
        // Nobody knows the share.
        return;
    }
    if goes_on {
        hear(&(*task).walk, true);
    } else {
        (*task).has_ray = false;
    }
}

// The ray goes on behind what it met, or this was the end, and others will use what it found.
fn end_walk(task: ptr<function, Task>) {
    let ray = ray_to_follow(task);
    if (*task).walk.asks {
        answer(task, ray);
        return;
    }
    if looks_again(&(*task).walk, ray) {
        return;
    }
    let hit = hit_of(&(*task).walk);
    let rays = (*task).walk.rays;
    (*task).lets_light_through |= HAS_ROLES && !throws_shadow(hit);
    var is_there = false;
    if has_goal(task) {
        let goal = hits[(*task).goal - 1u];
        is_there = is_at_goal(ray, hit, goal);
        if is_there {
            arrive(&(*task).passage, ray, goal);
        }
    }
    if !is_there && hit.distance >= 0.0 && !is_held(task, hit.object) && goes_through(&(*task).passage, ray, hit) {
        begin_again(&(*task).walk, ray, rays, place_of((*task).walk));
        return;
    }
    if is_exhausted() {
        // Nobody knows whether it goes through. The thread is about to find out that it is over.
        return;
    }
    if has_goal(task) {
        (*task).has_ray = false;
        // `glow` hands out what is left of its light.
        shadow_rays[(*task).ray].light *= select(0.0, (*task).passage.left, is_there);
        return;
    }
    if TO_LAMPS {
        (*task).has_ray = false;
        if hit.distance < 0.0 {
            let to_light = shadow_rays[(*task).ray];
            paths[to_light.path].found += (*task).passage.left * to_light.light;
        }
        return;
    }
    var met = hit;
    if (*task).is_for_light {
        hits[(*task).ray].gave_up = bitcast<u32>(min(reach_of(hit), ray.t_max));
        met = hits[(*task).ray];
    } else {
        let path = path_at((*task).ray);
        let turn = way_to_turn(path);
        if hit.distance < 0.0 && turn < FARTHEST && turn <= ray.t_max {
            met = Hit(turn, NOBODY, 0u, 0u, vec2f(0.0));
            (*task).lets_light_through |= has_other_light(path);
        }
        if TOUCHES && view.has_starts == 1u {
            note_start(path, (*task).walk);
        }
        hits[(*task).ray] = with_reach_of_light(met, reach_of(met));
        if (*task).lets_light_through && (rays & RAYS_SHADOW) != 0u {
            (*task).is_for_light = true;
            begin_again(&(*task).walk, ray_to_follow(task), RAYS_SHADOW, NO_PLACE);
            (*task).passage = Passage(chance_of(path), 1.0, 0u);
            return;
        }
    }
    (*task).has_ray = false;
    var kind = surroundings.kind_of_nothing;
    if met.distance >= 0.0 {
        kind = CLOUD;
        if met.object != NOBODY {
            kind = materials[objects[met.object].material].kind;
        }
    }
    // One kind after the other, because threads that ask for a number together must ask for the
    // same one. All stay until the last kind is done: what a thread does right before it leaves a
    // loop, the card does only after the loop, for all threads at once.
    var waits = true;
    loop {
        let next = subgroupMin(select(KINDS, kind, waits));
        if next == KINDS {
            break;
        }
        if waits && kind == next {
            waiting.list[list_of(kind) + next_number(MET + kind)] = (*task).ray;
            waits = false;
        }
    }
}

// Light that is in something has met it, so it is all there, also if half of the light went by as if
// there was nothing. Only through its surface can light get out again: its walls have no holes from
// inside.
fn is_held(task: ptr<function, Task>, object: u32) -> bool {
    if !HAS_HOLES || view.has_insides == 0u {
        return false;
    }
    let path = path_of((*task).ray);
    if TO_LAMPS {
        return is_among(insides[path].of_shadow_ray, object);
    }
    return is_among(insides[path].objects, object);
}

// Whether a ray has come to the point of a triangle that it was sent to.
fn is_at_goal(ray: Ray, hit: Hit, goal: Hit) -> bool {
    let is_nothing = hit.distance < 0.0;
    if !is_nothing && hit.object == goal.object && hit.triangle == goal.triangle {
        return true;
    }
    if TOUCHES && !is_nothing && hit.object != goal.object && way_through(role_of(hit.object)) != CLOSED {
        // Glass that touches the goal is still in front of it.
        return false;
    }
    // Of several triangles in the same place, rays only ever meet one. But at the edge of a
    // triangle, rounding may take the ray to its neighbor, or past both of them.
    let seen = triangle_from(goal.object, goal.triangle, ray.origin);
    let object = objects[goal.object];
    let off = 16.0 * (rounding_of(object, seen.farthest) + ROUNDING * goal.distance);
    if !is_nothing && hit.distance < goal.distance - off {
        return false;
    }
    // How long the sides across from its corners look to the ray, and how far away the goal is
    // from each of them, times that length.
    let sides = vec3f(
        length(cross(seen.to_third - seen.to_second, ray.direction)),
        length(cross(seen.to_third, ray.direction)),
        length(cross(seen.to_second, ray.direction)),
    );
    let weights = vec3f(1.0 - goal.weights.x - goal.weights.y, goal.weights);
    return any(weights * abs(dot(seen.upright, ray.direction)) < off * sides);
}
