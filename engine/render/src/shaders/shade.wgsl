// The passes that start paths, decide what happens where they meet something, and add
// up what they found.

// There is a program for each kind of material that knows no more than it needs, because
// more would take more time.
override KIND: u32 = 0u;
// About how much it takes for one surface, in the unit of `work.wgsl`.
override WORK: u32 = 0u;
// Whether surfaces choose things that glow, as they choose lamps. Scenes without any do not need
// the programs that can do that.
override CHOOSES_GLOW: bool = false;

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
    if in_sight.row != NO_LIGHT {
        let light = surroundings.lights[in_sight.row];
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
    let dice = dice_of(path.pixel);
    let u = roll(dice, ROLL_PLACE_IN_PIXEL);
    let spread = view.spread * vec2f(spread_by_filter(u.x), spread_by_filter(u.y));
    let place = vec2f(pixel) + 0.5 + view.place_in_pixel + spread;
    var spot = vec2f(0.0);
    if view.lens_radius > 0.0 {
        spot = view.lens_radius * on_disk(roll(dice, ROLL_SPOT_ON_LENS));
    }
    let sight = sight_through(place, spot);
    path.origin = sight.origin;
    path.direction = sight.direction;
    path.carries = vec3f(1.0);
    if view.is_in_something == 1u {
        insides[id.x] = insides[arrayLength(&insides) - 1u];
    } else if view.has_insides == 1u {
        insides[id.x].objects = vec4u(NOBODY);
    }
    start_notes(&path, id.x);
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
    if id.x >= atomicLoad(&waiting.counts[MET + KIND]) || is_given_up() {
        return;
    }
    let at = waiting.list[list_of(KIND) + id.x];
    let index = path_at(at);
    var path = paths[index];
    var to_light: ShadowRay;
    var goal = NOTHING_MET;
    let goes_on = follow(&path, index, hits[at], &to_light, &goal);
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
        if CHOOSES_GLOW && goal.distance >= 0.0 {
            // Nobody needs any more what was there.
            hits[at] = goal;
            to_light.goal |= at + 1u;
        }
        shadow_rays[next_number(NEXT_SHADOW_RAYS)] = to_light;
    }
}

// What a ray meets, and what light does there.
struct Stop {
    surface: Surface,
    look: Look,
    // Back along the ray.
    viewer: vec3f,
    scattering: Scattering,
}

fn stop_at(ray: Ray, hit: Hit, carries: vec3f) -> Stop {
    let surface = surface_at(ray, hit);
    // Never quite along the surface, where rounding would decide what is in front of it.
    let back = -normalize(ray.direction);
    let viewer = normalize(back + max(1e-3 - dot(back, surface.facing), 0.0) * surface.facing);
    var look = look_at(surface);
    let matte_normal = look.normal;
    // Matte things, the first kind, mirror nothing.
    if KIND != 0u {
        look.normal = lifted(look.normal, viewer, surface.facing);
        look.coat_normal = lifted(look.coat_normal, viewer, surface.facing);
    }
    return Stop(surface, look, viewer, scattering_at(surface, look, matte_normal, viewer, carries));
}

// Collects the light on the way to what the path met, and sends it on from there. `to_light`
// becomes the ray that has to reach a light, and `goal` where that is, if it is a point on
// something that glows. False: the path ends here.
fn follow(
    path: ptr<function, Path>,
    index: u32,
    hit: Hit,
    to_light: ptr<function, ShadowRay>,
    goal: ptr<function, Hit>,
) -> bool {
    let ray = ray_of(*path);
    let met = surfaces_met(*path);
    let from_camera = met == 0u;
    let rays = rays_of(*path);
    let has_guides = ((*path).guides & 0xffffffu) != 0u;
    let around = around_path(index);
    let absorption = absorption_of(around);
    // The camera sees nothing before its rays begin, and their directions are longer than others.
    let begins = ray.t_min;
    let meters = length(ray.direction);
    if from_camera {
        let in_sight = light_in_sight(ray, reach_of(hit));
        if in_sight.distance < FARTHEST {
            let left = left_of_light(absorption, (in_sight.distance - begins) * meters);
            let light = left * radiance_against(surroundings.lights[in_sight.row], ray.direction);
            (*path).found += light;
            note_thing(index, surroundings.lights[in_sight.row].serial, NO_ARTWORK);
            if has_guides {
                let place = ray.origin + in_sight.distance * ray.direction;
                note_end(path, index, light, in_sight.distance, vec4f(place, 1.0));
            }
            return false;
        }
        if hit.distance < 0.0 {
            var light = sky_in_sight(ray);
            if any(absorption > vec3f(0.0)) {
                // The camera is in something, and sees at least that.
                light = left_of_light(absorption, FARTHEST) * select(light, vec3f(0.0), is_nothing(light));
            }
            (*path).found += light;
            if has_guides {
                note_end(path, index, light, SKY_DEPTH, vec4f(ray.direction, 0.0));
            }
            return false;
        }
    } else {
        let reach = reach_of_light(hit);
        let on_light = absorption_of(seen_around(around, rays_of_light(rays)));
        var light = light_on_the_way(ray, reach, (*path).density, (*path).surfaces >> 8u, on_light);
        if reach == FARTHEST {
            light += left_of_light(on_light, FARTHEST) * surroundings.sky;
        }
        (*path).found += (*path).carries * light;
        if has_guides {
            note_light(*path, index, light);
        }
        if hit.distance < 0.0 || is_black(hit, rays) {
            return false;
        }
    }
    may_do(WORK / 2u, WORK);
    let way = (hit.distance - begins) * meters;
    (*path).carries *= left_of_light(absorption, way);
    let stop = stop_at(ray, hit, (*path).carries);
    (*path).carries *= left_unnoticed(stop, around.objects, way);
    let surface = stop.surface;
    let look = stop.look;
    let viewer = stop.viewer;
    let scattering = stop.scattering;
    var trusted = 1.0;
    if CHOOSES_GLOW && !from_camera && any(scattering.glow > vec3f(0.0)) {
        // `light_from_glow` could have found it as well.
        let left = receiver_from(ray.origin, (*path).surfaces >> 8u);
        let other = glow_density(ray, hit, left);
        trusted = trust((*path).density, other);
    }
    var glow = trusted * (*path).carries * scattering.glow;
    if from_camera {
        glow = note_object(index, surface.object, glow);
    }
    (*path).found += glow;
    if has_guides {
        note_light(*path, index, scattering.glow);
        note_surface(path, index, surface, traits_of(scattering, viewer), hit.distance);
    }
    // The last stretch only picks up light.
    if met > view.max_bounces {
        return false;
    }

    let dice = dice_of((*path).pixel);
    let first_roll = ROLLS_PER_SURFACE * met;
    let choice = roll(dice, first_roll + ROLL_LIGHT_AND_END);
    let place_on_light = roll(dice, first_roll + ROLL_PLACE_ON_LIGHT);
    // From where the next ray starts if it does not go through, and with a direction as rough as
    // the path remembers it. So that ray knows exactly which lights could have been chosen here.
    let asks = packed_receiver(surface.facing, is_open(look));
    let receiver = receiver_from(leave(surface, surface.facing), asks);
    let pick = light_by_chance(receiver, choice.x);
    if pick.chance > 0.0 && (pick.what & GLOWS) == 0u {
        *to_light = light_from_lamp(surface, look, scattering, receiver, pick, place_on_light);
    } else if pick.chance > 0.0 && CHOOSES_GLOW {
        let u = roll(dice, first_roll + ROLL_TRIANGLE);
        *to_light = light_from_glow(surface, look, scattering, receiver, pick, u, place_on_light, goal);
    }
    (*to_light).light *= (*path).carries;
    // What is around light that goes on behind the surface.
    var behind = around;
    if HAS_INSIDES {
        if is_open(look) {
            go_through(&behind, surface, absorption_inside(look, scattering));
        }
        send_off(to_light, index, surface, around, behind);
    }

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
    (*path).surfaces = (asks << 8u) | (met + 1u);
    (*path).guides = ((*path).guides & 0xffffffu) | (next.rays << 24u);
    if HAS_INSIDES {
        if dot(next.direction, surface.facing) < 0.0 {
            insides[index].objects = seen_around(behind, next.rays).objects;
            insides[index].absorption = behind.absorption;
        } else {
            insides[index].objects = seen_around(around, next.rays).objects;
        }
    }
    return true;
}

// What is left of light after its last stretch, if that led through the thing it has come to and
// nobody knew: `objects` are those that count already.
fn left_unnoticed(stop: Stop, objects: vec4u, way: f32) -> vec3f {
    if stop.surface.side > 0.0 || is_among(objects, stop.surface.object) {
        return vec3f(1.0);
    }
    return left_of_light(absorption_inside(stop.look, stop.scattering), way);
}

// What is around a ray to a light takes its share, too.
fn send_off(ray: ptr<function, ShadowRay>, path: u32, surface: Surface, around: Around, behind: Around) {
    if (*ray).distance <= 0.0 {
        return;
    }
    var around_ray = around;
    if dot((*ray).direction, surface.facing) < 0.0 {
        around_ray = behind;
    }
    let rays = select((*ray).goal >> 24u, RAYS_SHADOW, (*ray).goal == 0u);
    around_ray = seen_around(around_ray, rays);
    (*ray).light *= left_of_light(absorption_of(around_ray), (*ray).distance);
    insides[path].of_shadow_ray = around_ray.objects;
}

// Smooth normals and bumps can lean so far that the surface would mirror what is below it, and
// from there no light can come. The normal then turns towards the upright one, just until what
// is mirrored is a little above the surface. That is the rule of Cycles, with its numbers, in
// `ensure_valid_specular_reflection`.
fn lifted(given: vec3f, viewer: vec3f, facing: vec3f) -> vec3f {
    // A mirror is the same from both sides, and some files have normals on the wrong one.
    let is_behind = dot(given, viewer) < 0.0 && dot(given, facing) < 0.0;
    let normal = select(given, -given, is_behind);
    let height = dot(viewer, facing);
    // From a flat angle, even a flat mirror shows what is hardly above it.
    let least = min(0.9 * height, 0.01);
    if dot(reflect(-viewer, normal), facing) >= least {
        return normal;
    }
    // In the plane of both normals, the view and what is mirrored are equally long, and the
    // new normal is half way between them.
    let across = normalize(normal - dot(normal, facing) * facing);
    let seen = dot(viewer, across);
    let mirrored = sqrt(seen * seen + height * height - least * least);
    return normalize((seen + mirrored) * across + (height + least) * facing);
}

// The smooth normal and the triangle itself have to agree on which side a direction is.
// Otherwise light would leak through at the edges of what looks round. A coat can have a normal
// of its own: what is above either of them comes from there, and only what is below both has
// gone through. The matte part has one as well, and `layers.wgsl` looks after that. It leans
// the same way as the lifted one, but further. Whatever is above it and the triangle is above
// the lifted one, too. Only if it is on the wrong side, the matte part gets no light.
fn can_go(surface: Surface, look: Look, direction: vec3f) -> bool {
    var above = dot(direction, look.normal);
    if look.settings.coat_weight > 0.0 {
        above = max(above, dot(direction, look.coat_normal));
    }
    return above * dot(direction, surface.facing) > 0.0;
}

// Whether the ray met something only because that throws shadows.
fn is_black(hit: Hit, rays: u32) -> bool {
    return (objects[hit.object].role_and_glow & rays & ~RAYS_SHADOW) == 0u;
}

// Light from the lamps a bounced ray crosses before it reaches a surface. They do not
// stop it. The ray has just left a surface that could have asked them itself: `left` is what
// `packed_receiver` said there.
fn light_on_the_way(ray: Ray, reach: f32, density: f32, left: u32, absorption: vec3f) -> vec3f {
    var sum = vec3f(0.0);
    var next = next_crossing(ray, reach, surroundings.first_light_node);
    if next.row == NO_LIGHT {
        return sum;
    }
    let receiver = receiver_from(ray.origin, left);
    var way: WayDown;
    while next.row != NO_LIGHT {
        let light = surroundings.lights[next.row];
        // `light_from_lamp` could have found it as well.
        let chance = chance_of_light(receiver, light.leaf, &way);
        let other = chance * light_density(light, receiver, ray.direction, next.distance);
        let arrives = left_of_light(absorption, next.distance) * radiance_against(light, ray.direction);
        sum += trust_in(light, density, other) * arrives;
        next = next_crossing(ray, reach, next.after);
    }
    return sum;
}

// Light that comes to a surface straight from a lamp that was chosen by chance.
fn light_from_lamp(
    surface: Surface,
    look: Look,
    scattering: Scattering,
    receiver: Receiver,
    pick: Pick,
    place: vec2f,
) -> ShadowRay {
    var ray: ShadowRay;
    let light = surroundings.lights[pick.what];
    let towards = point_on_light(light, receiver, place);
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
        // On the other side of the surface, the same point is in a slightly different direction.
        let way = receiver.position - ray.origin + towards.distance * towards.direction;
        ray.direction = normalize(way);
        ray.distance = ALMOST_THERE * length(way);
    }
    let density = pick.chance * towards.density;
    // `light_on_the_way` could have found it as well.
    let other = scatter_density(scattering, towards.direction);
    ray.light = trust_in(light, density, other) * arrives / density;
    return ray;
}

// The same for an object that glows, as if it had a brightness of one. Which one it has at the
// point that is chosen here, `glow` finds out.
fn light_from_glow(
    surface: Surface,
    look: Look,
    scattering: Scattering,
    receiver: Receiver,
    pick: Pick,
    u: vec2f,
    place: vec2f,
    goal: ptr<function, Hit>,
) -> ShadowRay {
    var ray: ShadowRay;
    let object = pick.what & ~GLOWS;
    let triangle = triangle_by_chance(object, receiver, u.x);
    // What is flat does not light itself.
    let is_here = object == surface.object && triangle.what == surface.triangle;
    if triangle.chance <= 0.0 || is_here {
        return ray;
    }
    let seen = triangle_from(object, triangle.what, receiver.position);
    let towards = point_on_triangle(seen, place);
    if towards.density <= 0.0 || !can_go(surface, look, towards.direction) {
        return ray;
    }
    // What stops paths stops this ray, too, or both ways would not find the same light.
    var rays: u32;
    let share = share_and_rays_from(scattering, towards.direction, u.y, &rays);
    if all(share == vec3f(0.0)) {
        return ray;
    }
    ray.goal = rays << 24u;
    ray.origin = leave(surface, towards.direction);
    // On the other side of the surface, the same point is in a slightly different direction.
    let way = receiver.position - ray.origin + towards.distance * towards.direction;
    let distance = length(way);
    ray.direction = way / distance;
    ray.distance = distance / ALMOST_THERE;
    *goal = Hit(distance, object, triangle.what, 0u, towards.weights);
    let density = pick.chance * triangle.chance * towards.density;
    // `follow` could have found it as well.
    let other = scatter_density(scattering, towards.direction);
    ray.light = trust(density, other) * share / density;
    return ray;
}

// How likely `light_from_glow` was to choose the direction in which a path has met a triangle.
fn glow_density(ray: Ray, hit: Hit, left: Receiver) -> f32 {
    let chance = chance_of_triangle(left, hit.object, hit.triangle);
    if chance <= 0.0 {
        return 0.0;
    }
    let seen = triangle_from(hit.object, hit.triangle, ray.origin);
    return chance * triangle_density(seen, ray.direction, hit.distance);
}

// Hands out the light of things that glow, as far as nothing is in its way. This looks at them
// like a path that comes by, so both see the same.
@compute @workgroup_size(64)
fn glow(@builtin(global_invocation_id) id: vec3u) {
    if id.x >= waiting.shadow_rays || is_given_up() {
        return;
    }
    let to_light = shadow_rays[id.x];
    if to_light.goal == 0u || all(to_light.light == vec3f(0.0)) {
        return;
    }
    may_do(WORK / 2u, WORK);
    let hit = hits[(to_light.goal & GOAL) - 1u];
    let stop = stop_at(Ray(to_light.origin, 0.0, to_light.direction, FARTHEST), hit, vec3f(1.0));
    var known = vec4u(NOBODY);
    if view.has_insides == 1u {
        known = insides[to_light.path].of_shadow_ray;
    }
    let left = left_unnoticed(stop, known, hit.distance);
    tell_work();
    if is_exhausted() {
        paths[to_light.path].surfaces = BROKEN;
        return;
    }
    paths[to_light.path].found += to_light.light * left * stop.scattering.glow;
}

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
    let path = paths[id.x];
    if path.surfaces == BROKEN || !is_usable(vec4f(path.found, 1.0)) {
        atomicAdd(&receipt.broken, 1u);
        return;
    }
    let saw_nothing = is_nothing(path.found);
    film[path.pixel].light += select(path.found, vec3f(0.0), saw_nothing);
    film[path.pixel].counts += select(ONE_SOLID_SAMPLE, ONE_SAMPLE, saw_nothing);
    add_notes(id.x, path.pixel);
}
