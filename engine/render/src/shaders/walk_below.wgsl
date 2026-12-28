// Follows light below the skin of things. It goes in at one place, turns many times on what is
// below, and comes out again at another one. `skin.wgsl` tells the whole story.
//
// Every thread takes a path, goes from turn to turn until it meets a wall of the same object from
// inside, and hands the path to the program for the kind EXIT. Then it takes the next one. Nothing
// but the triangles of that object has to be searched, and nothing shaded.
//
// A path must stay clear of the walls, or rounding could take it through them. So light goes on as
// if each wall was a little further inside, just where the path begins.
//
// Light that goes deep is mostly lost. So three of four turns are steered back to where the path
// went in, and their light counts less for it. After Krivanek and d'Eon, "A Zero-Variance-Based
// Sampling Scheme for Monte Carlo Subsurface Scattering" (2014).

// Only the walls of one object matter, whoever sees them.
const GOES_ON = false;
const HAS_ROLES = false;
const ORDERED = false;
const TOUCHES = false;

const STEERED = 0.75;

// Everybody may turn so often. Paths that go below a skin right behind the camera may do it as often
// as `View` says, and half as often after every stop, because then others wait less for the last
// ones, and nobody sees the difference.
const LEAST_TURNS = 16u;

// Of what a color does not lose, it decides at least as often as if it was this much.
const LEAST_ALBEDO = 0.1;

// About how much one turn takes, in the unit of `work.wgsl`, without the search.
const WORK_PER_TURN = 16u;

// As in `search.wgsl`.
const ONE_IDLE_OF = 4u;
const ENOUGH_STEPS = MOST_STEPS / 4u;

// So many times further than to the next turn a path looks for walls, because they count as closer
// than they are. Seen at a flatter angle than this allows for, a wall may be missed. Then the path
// turns once more on its way out.
const FLAT = 16.0;

// What a path does: it goes from turn to turn. After too many of them it looks how far below it
// the next wall is, and then goes straight to some wall.
const TURNS = 0u;
const LOOKS_DOWN = 1u;
const GOES_OUT = 2u;

// What a thread is doing.
struct Task {
    has_path: bool,
    does: u32,
    // Which path, and its place in the list of this round.
    path: u32,
    at: u32,
    // How much of the light that it finds from here on reaches the camera.
    carries: vec3f,
    // How often it may still turn.
    turns: u32,
    dice: u32,
    // How hard light is steered. See `begin_steering`.
    depth: f32,
    span: f32,
    // How far the stretch leads that it is on, if there is no wall.
    reach: f32,
    // Whether it was steered onto it. How much more likely its direction is if it was, and how much
    // more of the light then turns on every meter.
    is_steered: bool,
    favor: f32,
    more: f32,
    // Things can have parts that stick in each other. So many of them the path is in, besides the
    // first.
    parts: u32,
    // Is done as well when there is no path.
    walk: Walk,
}

@compute @workgroup_size(64)
fn walk() {
    if is_given_up() {
        return;
    }
    var task: Task;
    task.walk.is_done = true;
    // As in `search`.
    var are_more = true;
    loop {
        let is_idle = task.walk.is_done && (task.has_path || are_more);
        let idle = threads_with(is_idle);
        let walking = threads_with(!task.walk.is_done);
        if idle + walking == 0u {
            break;
        }
        if ONE_IDLE_OF * idle >= idle + walking {
            if is_idle {
                if task.has_path {
                    end_stretch(&task);
                }
                if !task.has_path && are_more {
                    are_more = take_path(&task);
                }
            }
            are_more = subgroupAll(are_more && steps_done < ENOUGH_STEPS);
        }
        if are_more {
            steps_shared = steps_done;
        }
        if !walk_on(&task.walk, false) {
            if task.has_path {
                paths[task.path].stops = BROKEN;
            }
            break;
        }
    }
    tell_work();
}

// Begins with the next path that is below something. False: there are no more.
fn take_path(task: ptr<function, Task>) -> bool {
    let taken = next_number(TAKEN_BELOW);
    if taken >= waiting.below {
        return false;
    }
    let at = below_number(taken);
    let index = path_at(at);
    let path = paths[index];
    if path.stops == BROKEN {
        return true;
    }
    let way = ways_below[index];
    (*task).path = index;
    (*task).at = at;
    (*task).carries = path.carries;
    (*task).turns = max(view.max_turns_below >> min(stops_of(path), 31u), LEAST_TURNS);
    (*task).dice = mix_bits(mix_bits(dice_of(path.pixel).pixel ^ mix_bits(slice.sample)) + stops_of(path));
    begin_steering(task, way.albedo);
    (*task).is_steered = false;
    (*task).favor = 1.0;
    (*task).more = 1.0;
    (*task).parts = 0u;
    begin_stretch(task, way, path.origin, path.direction);
    return true;
}

fn begin_stretch(task: ptr<function, Task>, way: WayBelow, origin: vec3f, direction: vec3f) {
    var extinction = way.extinction[color_by_chance(task, way.albedo)];
    if (*task).is_steered {
        extinction *= (*task).more;
    }
    (*task).reach = -log(1.0 - toss(task)) / extinction;
    let ray = Ray(origin, 0.0, direction, sight(task, way));
    (*task).does = TURNS;
    (*task).has_path = is_sound(ray);
    if !(*task).has_path {
        paths[(*task).path].stops = BROKEN;
        return;
    }
    // Far less than the path stays clear of the walls, and much more than rounding.
    lead_of_exits = way.clear / 8.0;
    (*task).walk = begin_walk_in(ray, way.object);
}

// How far the path looks for walls.
fn sight(task: ptr<function, Task>, way: WayBelow) -> f32 {
    return (*task).reach + FLAT * way.clear;
}

// The path has come to a wall, or it turns.
fn end_stretch(task: ptr<function, Task>) {
    may_do(1u, WORK_PER_TURN);
    let way = ways_below[(*task).path];
    let hit = (*task).walk.best;
    let ray = (*task).walk.ray;
    var length = (*task).reach;
    var is_at_wall = false;
    var outside = way.upright;
    if hit.distance >= 0.0 {
        outside = normalize(upright_on(hit));
        // Walls that are seen from outside belong to other parts of the same thing.
        let slope = dot(outside, ray.direction);
        let comes_out = slope > 0.0;
        let is_last = comes_out && (*task).parts == 0u;
        let distance = select(hit.distance, max(hit.distance - way.clear / slope, 0.0), is_last);
        is_at_wall = distance < length;
        if is_at_wall {
            if !is_last {
                (*task).parts = select((*task).parts + 1u, (*task).parts - 1u, comes_out);
                // The search has made the ray shorter.
                let rest = Ray(ray.origin, beyond(hit.distance), ray.direction, sight(task, way));
                (*task).walk = begin_walk_in(rest, way.object);
                return;
            }
            length = distance;
        }
    }
    if (*task).does == LOOKS_DOWN {
        go_out(task, way, ray.origin, select(FARTHEST, length, is_at_wall));
        return;
    }
    if (*task).does == TURNS {
        weigh_stretch(task, way, is_at_wall, length);
    }
    if is_at_wall {
        come_out(task, hit, outside);
        return;
    }
    if (*task).does == GOES_OUT {
        // There is a hole in the wall. So it comes out where it went in.
        come_out(task, Hit(0.0, way.object, way.triangle, 0u, way.weights), way.upright);
        return;
    }
    (*task).turns -= 1u;
    let place = ray.origin + length * ray.direction;
    if (*task).turns == 0u {
        go_straight(task, way, place, -way.upright, LOOKS_DOWN);
        return;
    }
    begin_stretch(task, way, place, turn(task, way.upright));
}

// To the next wall, however far that is.
fn go_straight(task: ptr<function, Task>, way: WayBelow, place: vec3f, direction: vec3f, does: u32) {
    (*task).does = does;
    (*task).reach = FARTHEST;
    (*task).walk = begin_walk_in(Ray(place, 0.0, direction, FARTHEST), way.object);
}

// Nobody follows a path forever. What is left of its light then comes out above or below,
// whichever chance says, as much of it as gets there through a flat plate on average. So nothing is
// lost, and even after few turns the right share of it arrives on the other side.
fn go_out(task: ptr<function, Task>, way: WayBelow, place: vec3f, below: f32) {
    // Counted in ways. A million of them are as good as endless.
    let to_top = max(dot(paths[(*task).path].origin - place, way.upright), 0.0) * way.extinction;
    let to_bottom = min(below, 1e6 / max(way.extinction.x, max(way.extinction.y, way.extinction.z))) * way.extinction;
    // Light that has turned often enough spreads as if there was none at a certain way beyond the
    // walls. By which share it gets weaker on each way: white light does not, but nothing can be
    // divided by that.
    let up = to_top + beyond_wall(to_top);
    let down = to_bottom + beyond_wall(to_bottom);
    let lost = sqrt(1.0 - way.albedo);
    let rate = max(sqrt(3.0) * lost, 0.01 / (up + down));
    // This makes it exact at the surface of a thick block.
    let most = exp(lost) / (1.0 + lost) / (1.0 - exp(-2.0 * rate * (up + down)));
    let gets_up = most * exp(-rate * up) * (1.0 - exp(-2.0 * rate * down));
    let gets_down = most * exp(-rate * down) * (1.0 - exp(-2.0 * rate * up));
    let carries = (*task).carries;
    let chance = dot(carries, gets_down) / max(dot(carries, gets_up + gets_down), 1e-30);
    let is_down = toss(task) < chance;
    (*task).carries *= select(gets_up / max(1.0 - chance, 1e-30), gets_down / max(chance, 1e-30), is_down);
    // Light that spreads comes to a flat wall where straight lines in all directions do.
    let cosine = 1.0 - toss(task);
    let direction = direction_below(task, way.upright, select(cosine, -cosine, is_down));
    go_straight(task, way, place, direction, GOES_OUT);
}

// Beyond a wall that is so many ways away. The function is known from the light of stars: Hopf,
// "Mathematical Problems of Radiative Equilibrium" (1934). This one is never off by more than 0.012.
fn beyond_wall(ways: vec3f) -> vec3f {
    return 0.7104 - 0.1331 * exp(-3.4488 * ways);
}

// How much of its light the path still has after a stretch, given that all of it was left to
// chance: which color decides, whether it is steered, and how far it gets.
fn weigh_stretch(task: ptr<function, Task>, way: WayBelow, is_at_wall: bool, length: f32) {
    let left = exp(-way.extinction * length);
    let steered = (*task).more * way.extinction;
    let left_if_steered = exp(-steered * length);
    // For each color how likely it was to get to the wall, or to turn just here.
    let likely = left * select(way.extinction, vec3f(1.0), is_at_wall);
    let likely_if_steered = left_if_steered * select(steered, vec3f(1.0), is_at_wall);
    let of_both = mix(likely, (*task).favor * likely_if_steered, STEERED);
    let density = dot(chances_below((*task).carries, way.albedo), of_both);
    let stays = likely * select(way.albedo, vec3f(1.0), is_at_wall);
    (*task).carries *= select(vec3f(0.0), stays / density, density > 0.0);
}

// How likely each color is to decide how far a path gets.
fn chances_below(carries: vec3f, albedo: vec3f) -> vec3f {
    let weights = carries * max(albedo, vec3f(LEAST_ALBEDO));
    let sum = weights.x + weights.y + weights.z;
    return select(vec3f(1.0 / 3.0), weights / sum, sum > 0.0);
}

fn color_by_chance(task: ptr<function, Task>, albedo: vec3f) -> u32 {
    let chances = chances_below((*task).carries, albedo);
    let u = toss(task);
    return select(select(2u, 1u, u < chances.x + chances.y), 0u, u < chances.x);
}

// Deep down, light gets the weaker the deeper it is, by the same share on every meter. Steering
// makes paths as rare there. `depth` is how far it takes until there is only a third of it, counted
// in stretches. The color that gets deepest decides about it.
fn begin_steering(task: ptr<function, Task>, albedo: vec3f) {
    // White light has no such depth, and with much less than a third nothing changes any more.
    let most = clamp(max(albedo.x, max(albedo.y, albedo.z)), 0.3, 0.99999);
    // A good fit to the answer, which has no formula.
    let depth = 1.0 / sqrt(1.0 - pow(most, 2.44294 - 0.0215813 * most + 0.578637 / most));
    (*task).depth = depth;
    (*task).span = log((depth + 1.0) / (depth - 1.0));
}

// A new direction. `upright` is the way back to the surface.
fn turn(task: ptr<function, Task>, upright: vec3f) -> vec3f {
    let depth = (*task).depth;
    let is_steered = toss(task) < STEERED;
    (*task).is_steered = is_steered;
    let u = toss(task);
    let steered = depth - (depth + 1.0) * exp(-u * (*task).span);
    let cosine = clamp(select(1.0 - 2.0 * u, steered, is_steered), -1.0, 1.0);
    (*task).favor = 2.0 / ((depth - cosine) * (*task).span);
    (*task).more = 1.0 - cosine / depth;
    return direction_below(task, upright, cosine);
}

// Any direction with this angle to the way back to the surface.
fn direction_below(task: ptr<function, Task>, upright: vec3f, cosine: f32) -> vec3f {
    let across = sqrt(1.0 - cosine * cosine);
    let around = 2.0 * PI * toss(task);
    return normalize(basis_around(upright) * vec3f(across * cos(around), across * sin(around), cosine));
}

// `shade` goes on where the path comes out, as if it came from outside.
fn come_out(task: ptr<function, Task>, hit: Hit, outside: vec3f) {
    (*task).has_path = false;
    let index = (*task).path;
    paths[index].direction = -outside;
    paths[index].carries = (*task).carries;
    hits[(*task).at] = Hit(0.0, hit.object, hit.triangle, 0u, hit.weights);
    if view.has_starts == 1u {
        // This walk did not see what else is there.
        set_start(index, hit.object, false, ways_below[index].clear);
    }
    waiting.list[list_of(EXIT) + next_number(MET + EXIT)] = (*task).at;
}

// Upright on what a ray has met, to the outside, and of any length.
fn upright_on(hit: Hit) -> vec3f {
    let object = objects[hit.object];
    if (hit.triangle & CURVE) != 0u {
        return normalize(to_world_normal(object, facing_in(u32(hit.weights.y))));
    }
    let shape = shapes[object.shape];
    let first = 3u * (shape.first_triangle + hit.triangle);
    let a = points[shape.first_point + triangles[first]].xyz;
    let b = points[shape.first_point + triangles[first + 1u]].xyz;
    let c = points[shape.first_point + triangles[first + 2u]].xyz;
    return to_world_normal(object, cross(b - a, c - a));
}

// The next number from 0 to 1. There are too many turns for the dice that all others use. After
// O'Neill, "PCG: A Family of Simple Fast Space-Efficient Statistically Good Algorithms for Random
// Number Generation" (2014).
fn toss(task: ptr<function, Task>) -> f32 {
    let state = (*task).dice;
    (*task).dice = state * 747796405u + 2891336453u;
    let word = ((state >> ((state >> 28u) + 4u)) ^ state) * 277803737u;
    return f32(((word >> 22u) ^ word) >> 8u) / 16777216.0;
}
