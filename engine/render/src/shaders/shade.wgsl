// The passes that start paths, decide what happens where they meet something, and add
// up what they found.

// There is a program for each kind of material that knows no more than it needs, because
// more would take more time.
override KIND: u32 = 0u;
// About how much it takes for one surface, in the unit of `work.wgsl`.
override WORK: u32 = 0u;

@compute @workgroup_size(64)
fn note(@builtin(global_invocation_id) id: vec3u) {
    let pixel = pixel_of(slice.first_cell + id.x);
    if id.x >= slice.count || any(pixel >= view.size) || is_given_up() {
        return;
    }
    let hit = hits[id.x];
    let ray = middle_ray(pixel);
    let in_sight = light_in_sight(ray, reach_of(hit));
    var seen = FirstHit(FARTHEST, SEEN_NOTHING, 0u, 0u);
    if in_sight.light != NO_LIGHT {
        let light = lights[in_sight.light];
        seen = FirstHit(in_sight.distance, SEEN_LIGHT, light.index, light.serial);
    } else if hit.distance >= 0.0 {
        seen = FirstHit(hit.distance, SEEN_OBJECT, hit.object, objects[hit.object].serial);
    }
    first_hits[pixel.y * view.size.x + pixel.x] = seen;
    tell_work();
}

@compute @workgroup_size(64)
fn begin(@builtin(global_invocation_id) id: vec3u) {
    if id.x >= slice.count || is_given_up() {
        return;
    }
    var path: Path;
    let pixel = pixel_of(slice.first_cell + id.x);
    if any(pixel >= view.size) {
        path.surfaces = OUTSIDE;
        paths[id.x] = path;
        return;
    }
    path.pixel = pixel.y * view.size.x + pixel.x;
    let u = roll(dice_of(path.pixel), ROLL_PLACE_IN_PIXEL);
    let place = vec2f(pixel) + 0.5 + vec2f(spread_by_filter(u.x), spread_by_filter(u.y));
    let sight = sight_through(place);
    path.origin = sight.origin;
    path.direction = sight.direction;
    path.carries = vec3f(1.0);
    paths[id.x] = path;
    path_goes_on(id.x);
    share_work(WORK_PER_PATH, 0u);
}

fn spread_by_filter(u: f32) -> f32 {
    let steps = f32(arrayLength(&pixel_filter) - 1u);
    let at = u * steps;
    let step = min(u32(at), arrayLength(&pixel_filter) - 2u);
    return mix(pixel_filter[step], pixel_filter[step + 1u], at - f32(step));
}

@compute @workgroup_size(64)
fn shade(@builtin(global_invocation_id) id: vec3u) {
    if id.x >= atomicLoad(&waiting.kinds[KIND]) || is_given_up() {
        return;
    }
    let at = waiting.list[list_of(KIND) + id.x];
    let index = path_at(at);
    var path = paths[index];
    var to_light: ShadowRay;
    let goes_on = follow(&path, hits[at], &to_light);
    tell_work();
    if is_exhausted() {
        // Nobody knows what happens here.
        paths[index].surfaces = BROKEN;
        return;
    }
    if goes_on {
        path_goes_on(index);
    }
    paths[index] = path;
    if to_light.distance > 0.0 {
        to_light.path = index;
        shadow_rays[atomicAdd(&waiting.next_shadow_rays, 1u)] = to_light;
    }
}

// Collects the light on the way to what the path met, and sends it on from there.
// `to_light` becomes the ray that has to reach a lamp. False: the path ends here.
fn follow(path: ptr<function, Path>, hit: Hit, to_light: ptr<function, ShadowRay>) -> bool {
    let ray = ray_of(*path);
    let from_camera = (*path).surfaces == 0u;
    if from_camera {
        let in_sight = light_in_sight(ray, reach_of(hit));
        if in_sight.distance < FARTHEST {
            (*path).found += radiance_against(lights[in_sight.light], ray.direction);
            return false;
        }
        if hit.distance < 0.0 {
            (*path).found += sky_in_sight(ray);
            return false;
        }
    } else {
        (*path).found += (*path).carries * light_on_the_way(ray, reach_of(hit), (*path).density);
        if hit.distance < 0.0 {
            (*path).found += (*path).carries * surroundings.sky;
            return false;
        }
    }
    may_do(WORK / 2u, WORK);
    let surface = surface_at(ray, hit);
    let viewer = -normalize(ray.direction);
    var look = look_at(surface);
    look.normal = in_view_of(viewer, look.normal);
    look.coat_normal = in_view_of(viewer, look.coat_normal);
    let scattering = scattering_at(surface, look, viewer, (*path).carries);
    (*path).carries *= left_after(surface, look, scattering, hit.distance * length(ray.direction));
    (*path).found += (*path).carries * scattering.glow;
    // The last stretch only picks up light.
    if (*path).surfaces > view.max_bounces {
        return false;
    }

    let dice = dice_of((*path).pixel);
    let first_roll = ROLLS_PER_SURFACE * (*path).surfaces;
    let choice = roll(dice, first_roll + ROLL_LIGHT_AND_END);
    let place_on_light = roll(dice, first_roll + ROLL_PLACE_ON_LIGHT);
    *to_light = light_from_lights(surface, look, scattering, choice.x, place_on_light);
    (*to_light).light *= (*path).carries;

    let way_through = roll(dice, first_roll + ROLL_WAY_THROUGH).x;
    let next = scatter(scattering, vec3f(roll(dice, first_roll + ROLL_DIRECTION), way_through));
    if next.density <= 0.0 || !can_go(surface, look, next.direction) {
        return false;
    }
    (*path).carries *= next.share;
    if !from_camera {
        // Paths that carry little end early, and the ones that survive carry more. The
        // square root matches how strongly the eye sees dark places.
        let most = max((*path).carries.x, max((*path).carries.y, (*path).carries.z));
        let survives = min(1.0, sqrt(max(most, 0.0)));
        if choice.y >= survives {
            return false;
        }
        (*path).carries /= survives;
    }
    (*path).origin = leave(surface, next.direction);
    (*path).direction = next.direction;
    (*path).density = next.density;
    (*path).surfaces += 1u;
    return true;
}

// Smooth normals and normal maps can lean so far that the viewer would be behind the
// surface. The normal then turns back until it is in view again. Only matte things, the first
// kind, look the same from everywhere.
const LEAST_IN_VIEW = 1e-3;

fn in_view_of(viewer: vec3f, normal: vec3f) -> vec3f {
    let in_view = dot(normal, viewer);
    if in_view >= LEAST_IN_VIEW || KIND == 0u {
        return normal;
    }
    return normalize(normal + (LEAST_IN_VIEW - in_view) * viewer);
}

// Where light goes on after a surface.
struct Scattered {
    direction: vec3f,
    // What it still carries of the light, given that it was chosen by chance.
    share: vec3f,
    // How likely that was. Zero: it does not go on.
    density: f32,
}

// The smooth normal and the triangle itself have to agree on which side a direction is.
// Otherwise light would leak through at the edges of what looks round. A coat can have a normal
// of its own: what is above either of them comes from there, and only what is below both has
// gone through.
fn can_go(surface: Surface, look: Look, direction: vec3f) -> bool {
    var above = dot(direction, look.normal);
    if look.settings.coat_weight > 0.0 {
        above = max(above, dot(direction, look.coat_normal));
    }
    return above * dot(direction, surface.facing) > 0.0;
}

// How far a ray gets.
fn reach_of(hit: Hit) -> f32 {
    return select(hit.distance, FARTHEST, hit.distance < 0.0);
}

const NO_LIGHT = 0xffffffffu;

struct LightInSight {
    distance: f32,
    // Its place in the table, or NO_LIGHT.
    light: u32,
}

// Lamps often lie in the surface of a ceiling. Rounding must not put them behind it, so a ray
// that gets this far has reached its lamp. The same share as in pbrt.
const ALMOST_THERE = 0.9999;

// Where a ray that gets as far as `reach` crosses a light. Negative when it does not.
fn cross_in_reach(light: Light, ray: Ray, reach: f32) -> f32 {
    let distance = cross_light(light, ray);
    return select(-1.0, distance, ALMOST_THERE * distance < reach);
}

// The host accepts no more lights than a thread can visit.
fn lights_to_visit() -> u32 {
    let count = min(surroundings.light_count, arrayLength(&lights));
    let steps = count / LIGHTS_PER_STEP;
    return select(0u, count, may_do(steps, steps));
}

// The closest light on a line of sight. To the camera, lights are solid. A sun is behind
// everything else, and a dome is not a thing that somebody could point at.
fn light_in_sight(ray: Ray, reach: f32) -> LightInSight {
    var closest = LightInSight(FARTHEST, NO_LIGHT);
    let count = lights_to_visit();
    for (var i = 0u; i < count; i++) {
        if lights[i].seen_by_camera == 0u || lights[i].form == DOME {
            continue;
        }
        let distance = cross_in_reach(lights[i], ray, reach);
        let is_closest = closest.light == NO_LIGHT || distance < closest.distance;
        if distance >= 0.0 && is_closest {
            closest = LightInSight(distance, i);
        }
    }
    return closest;
}

// What the camera sees where nothing is in the way. Whatever is infinitely far away adds up.
fn sky_in_sight(ray: Ray) -> vec3f {
    var sum = surroundings.backdrop;
    let count = lights_to_visit();
    for (var i = 0u; i < count; i++) {
        let light = lights[i];
        if light.seen_by_camera == 1u && light.form >= SUN && cross_light(light, ray) >= 0.0 {
            sum += radiance_against(light, ray.direction);
        }
    }
    return sum;
}

// Light from the lamps a bounced ray crosses before it reaches a surface. They do not
// stop it.
fn light_on_the_way(ray: Ray, reach: f32, density: f32) -> vec3f {
    var sum = vec3f(0.0);
    let count = lights_to_visit();
    for (var i = 0u; i < count; i++) {
        let light = lights[i];
        let distance = cross_in_reach(light, ray, reach);
        if distance < 0.0 {
            continue;
        }
        // `light_from_lights` could have found it as well.
        let other = light_density(light, ray.origin, ray.direction, distance) / f32(surroundings.light_count);
        sum += trust(density, other) * radiance_against(light, ray.direction);
    }
    return sum;
}

// Light that comes to a surface straight from one light, chosen by chance.
fn light_from_lights(surface: Surface, look: Look, scattering: Scattering, choice: f32, place: vec2f) -> ShadowRay {
    var ray: ShadowRay;
    let count = surroundings.light_count;
    if count == 0u {
        return ray;
    }
    let light = lights[min(u32(choice * f32(count)), count - 1u)];
    let towards = point_on_light(light, surface.position, place);
    if towards.density <= 0.0 || !can_go(surface, look, towards.direction) {
        return ray;
    }
    let arrives = radiance_against(light, towards.direction) * share_from(scattering, towards.direction);
    if all(arrives == vec3f(0.0)) {
        return ray;
    }
    ray.origin = leave(surface, towards.direction);
    ray.direction = towards.direction;
    ray.distance = towards.distance;
    if light.form < SUN {
        // From there, the same point on the light is in a slightly different direction.
        let way = surface.position - ray.origin + towards.distance * towards.direction;
        ray.direction = normalize(way);
        ray.distance = ALMOST_THERE * length(way);
    }
    let density = towards.density / f32(count);
    // `light_on_the_way` could have found it as well.
    let other = scatter_density(scattering, towards.direction);
    ray.light = trust(density, other) * arrives / density;
    return ray;
}

// The bits of 2 to the power of 111. As many samples as a picture may have, all just below
// it, are together still a number.
const TOO_BRIGHT = 0x77000000u;

@compute @workgroup_size(64)
fn finish(@builtin(global_invocation_id) id: vec3u) {
    let given_up = is_given_up();
    if id.x == 0u {
        receipt.serial = slice.serial;
        receipt.work = atomicLoad(&waiting.work);
        receipt.waited = waiting.waited + atomicLoad(&waiting.longest);
        if given_up && receipt.work != NOT_STARTED {
            receipt.given_up += 1u;
        }
        if !given_up && slice.sample == 0u {
            receipt.begun_cells += slice.count;
        }
    }
    if id.x >= slice.count || given_up || paths[id.x].surfaces == OUTSIDE {
        return;
    }
    let found = paths[id.x].found;
    // The bits of larger numbers are larger, and those of anything that is not a number
    // even more so. That would stay in the picture forever.
    let is_usable = all((bitcast<vec3u>(found) & vec3u(0x7fffffffu)) < vec3u(TOO_BRIGHT));
    if paths[id.x].surfaces == BROKEN || !is_usable {
        atomicAdd(&receipt.broken, 1u);
        return;
    }
    film[paths[id.x].pixel] += vec4f(found, 1.0);
}
