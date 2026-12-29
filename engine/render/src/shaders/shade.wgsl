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
        path.stops = OUTSIDE;
        paths[id.x] = path;
        return;
    }
    path.pixel = pixel.y * view.size.x + pixel.x;
    let dice = dice_of(path.pixel);
    let u = roll(dice, ROLL_PLACE_IN_PIXEL);
    let spread = view.spread * vec2f(spread_by_filter(u.x), spread_by_filter(u.y));
    let place = vec2f(pixel) + 0.5 + view.place_in_pixel + spread;
    var spot = vec2f(0.0);
    if view.lens_radius > 0.0 && (view.optical_guides == 0u || view.parallel == 1u) {
        spot = view.lens_radius * on_disk(roll(dice, ROLL_SPOT_ON_LENS));
    }
    let sight = sight_through(place, spot);
    path.origin = sight.origin;
    path.direction = sight.direction;
    path.carries = vec3f(1.0);
    if view.has_insides == 1u {
        begin_inside(id.x, path, dice);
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
    let next = follow(&path, index, hits[at], &to_light, &goal);
    tell_work();
    if is_exhausted() {
        // Nobody knows what happens here.
        paths[index].stops = BROKEN;
        return;
    }
    if next == GOES_ON {
        path_goes_on(index);
    }
    if HAS_SKIN && next == GOES_BELOW {
        path_goes_below(index);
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

// What becomes of a path.
const ENDS = 0u;
const GOES_ON = 1u;
const GOES_BELOW = 2u;

// Collects the light on the way to what the path met, and sends it on from there. `to_light`
// becomes the ray that has to reach a light, and `goal` where that is, if it is a point on
// something that glows.
fn follow(
    path: ptr<function, Path>,
    index: u32,
    hit: Hit,
    to_light: ptr<function, ShadowRay>,
    goal: ptr<function, Hit>,
) -> u32 {
    let ray = ray_of(index, *path);
    let stops = stops_of(*path);
    let from_camera = stops == 0u;
    let rays = rays_of(*path);
    let has_guides = ((*path).guides & 0xffffffu) != 0u;
    var around = around_row(index);
    let turns = turns_of(index);
    around.is_leaving = is_time_to_leave(stops, turns);
    if COMES_OUT {
        // Whatever was on the way here, the path has collected before it went below the skin.
        may_do(WORK / 2u, WORK);
        let stop = stop_at(ray, rays, hit, around, (*path).carries);
        return send_on(path, index, stop, hit.weights, around, false, to_light, goal);
    }
    let medium = medium_of(around, turns);
    let chances = chances_of_colors(medium, (*path).carries);
    // The camera sees nothing before its rays begin, and their directions are longer than others.
    let begins = ray.t_min - behind_wall_of(index);
    let meters = length(ray.direction);
    if from_camera {
        let in_sight = light_in_sight(ray, reach_of(hit));
        if in_sight.distance < FARTHEST {
            let left = left_by_chance(medium, chances, (in_sight.distance - begins) * meters);
            let light = left * radiance_against(surroundings.lights[in_sight.row], ray.direction);
            (*path).found += light;
            note_thing(index, surroundings.lights[in_sight.row].serial, NO_ARTWORK);
            if has_guides {
                let place = ray.origin + in_sight.distance * ray.direction;
                note_end(path, index, light, in_sight.distance, vec4f(place, 1.0));
            }
            return ENDS;
        }
        if hit.distance < 0.0 {
            var light = sky_in_sight(ray);
            if any(medium.extinction > vec3f(0.0)) {
                // The camera is in something, and sees at least that.
                light = select(light, vec3f(0.0), is_nothing(light));
                light *= left_by_chance(medium, chances, FARTHEST);
            }
            (*path).found += light;
            if in_sight.row != NO_LIGHT {
                // A sun is a thing, although it is as far away as the sky.
                note_thing(index, surroundings.lights[in_sight.row].serial, NO_ARTWORK);
            }
            if has_guides {
                note_end(path, index, light, SKY_DEPTH, vec4f(ray.direction, 0.0));
            }
            return ENDS;
        }
    } else {
        let reach = reach_of_light(hit);
        let on_light = seen_around(around, rays_of_light(rays));
        // Chance has said where the path turns, for everything that is around it. If light is not
        // in all of that, the search has found out how far it comes without chance.
        let is_alike = all(on_light.objects == around.objects);
        let chances_of_light = select(vec3f(0.0), chances, is_alike);
        let medium_of_light = medium_of(on_light, turns);
        var to_lamps = ray;
        if HAS_INSIDES {
            // Light that does not notice a cloud also comes from beyond the place where the path
            // turns.
            to_lamps.t_max = FARTHEST;
        }
        let asks = (*path).stops >> 8u;
        var spread = 0.0;
        if view.optical_guides == 1u && view.lens_radius > 0.0 && has_guides && (*path).density < 0.0
            && all(on_light.objects == vec4u(NOBODY)) {
            spread = angle_at_lens(notes[index * ROWS_OF_MOVING].w, stops > 1u || rays == RAYS_GLASS);
        }
        var light = light_on_the_way(to_lamps, begins, reach, (*path).density, asks,
            medium_of_light, chances_of_light, spread);
        if reach == FARTHEST {
            light += left_by_chance(medium_of_light, chances_of_light, FARTHEST) * surroundings.sky;
        }
        if view.optical_guides == 1u && stops == 1u {
            let detail = index * ROWS_OF_MOVING + 3u;
            if notes[detail].z < 0.0 {
                // The ray from in_window has already reported the direct light
                // that reaches us by reflection from an unobstructed direction.
                if rays == RAYS_MIRROR && reach == FARTHEST {
                    light = vec3f(0.0);
                }
                let known = (*path).found;
                notes[detail].z = max(0.0, max(known.r, max(known.g, known.b)));
            }
        }
        (*path).found += (*path).carries * light;
        if has_guides {
            if view.optical_guides == 1u && hit.distance < 0.0 {
                note_sky_behind(*path, index, light);
            } else {
                note_light(*path, index, light);
            }
        }
        if hit.distance < 0.0 || (!IN_CLOUD && is_black(hit, rays)) {
            return ENDS;
        }
    }
    may_do(WORK / 2u, WORK);
    let way = (hit.distance - begins) * meters;
    if IN_CLOUD {
        (*path).carries *= turned_by_chance(medium, chances, way);
    } else {
        (*path).carries *= left_by_chance(medium, chances, way);
    }
    var sight = ray;
    // Only the glass material programs can show a second surface through this one.
    if from_camera && view.optical_guides == 1u && view.parallel == 0u && view.lens_radius > 0.0
        && KIND >= 3u && KIND <= 5u && hit.distance > 0.0 {
        sight = sight_from_lens(ray, hit.distance, (*path).pixel);
    }
    let stop = stop_at(sight, rays, hit, around, (*path).carries);
    let surface = stop.surface;
    let scattering = stop.scattering;
    let inside = inside_of(stop.look, scattering);
    (*path).carries *= left_unnoticed(surface, inside, around.objects, way);
    let is_news = HAS_INSIDES && is_unnoticed(surface, around.objects);
    if is_news {
        go_in(&around, surface.object, inside);
    }
    var trusted = 1.0;
    if CHOOSES_GLOW && !from_camera && (*path).density >= 0.0 && any(scattering.glow > vec3f(0.0)) {
        // `light_from_glow` could have found it as well.
        let left = receiver_from(ray.origin, (*path).stops >> 8u);
        let other = glow_density(ray, hit, left);
        trusted = trust((*path).density, other);
    }
    var glow = trusted * (*path).carries * scattering.glow;
    if from_camera {
        glow = note_object(index, object_at(stop), glow);
    }
    (*path).found += glow;
    if has_guides {
        note_light(*path, index, scattering.glow);
        var traits = traits_of(scattering, stop.viewer);
        // For a plain dielectric a change of view changes the reflected light, not
        // the painted pattern. Give the filter the base and normal-incidence colors.
        let p = stop.look.settings;
        if view.optical_guides == 1u && KIND == 1u && p.base_metalness == 0.0
            && p.subsurface_weight == 0.0 && p.base_weight > 0.0 && average(traits.even) > 0.015 {
            let f = (p.specular_ior - 1.0) / (p.specular_ior + 1.0);
            traits.even = p.base_weight * p.base_color;
            traits.sharp = p.specular_weight * p.specular_color * f * f;
            traits.roughness = p.specular_roughness;
        }
        note_surface(path, index, surface, traits, hit.distance);
    }
    // The last stretch only picks up light.
    if !IN_CLOUD && stops - turns > view.max_bounces {
        return ENDS;
    }
    return send_on(path, index, stop, hit.weights, around, is_news, to_light, goal);
}

// The second half: asks a light, and chooses where the path goes on. `is_news` is whether nobody
// has written down yet what is around the path.
fn send_on(
    path: ptr<function, Path>,
    index: u32,
    stop: Stop,
    hit_weights: vec2f,
    around: Around,
    is_news: bool,
    to_light: ptr<function, ShadowRay>,
    goal: ptr<function, Hit>,
) -> u32 {
    let surface = stop.surface;
    let look = stop.look;
    let scattering = stop.scattering;
    let stops = stops_of(*path);
    let turns = turns_of(index);
    let dice = dice_of((*path).pixel);
    let first_roll = ROLLS_PER_STOP * stops + select(0u, ROLLS_OUT_OF_SKIN, COMES_OUT);
    let several = COMES_OUT && !CHOOSES_GLOW && view.optical_guides == 1u;
    let lamps = Dice(select(dice.sample, EXIT_CHOICES * dice.sample, several), dice.pixel);
    let choice = draw_for_stop(lamps, first_roll, ROLL_LIGHT_AND_END, (*path).pixel);
    let place_on_light = draw_for_stop(lamps, first_roll, ROLL_PLACE_ON_LIGHT, (*path).pixel);
    // From where the next ray starts if it does not go through, and with a direction as rough as
    // the path remembers it. So that ray knows exactly which lights could have been chosen here.
    let asks = asks_from(stop);
    // Even if the path ends here, the ray to the light has to know what it starts on. And if there is
    // more in that place, how far off it starts.
    (*path).stops = (asks << 8u) | stops;
    if ((*path).guides & IN_A_CROWD) != 0u {
        set_start_off(index, clearance(surface));
    }
    let receiver = receiver_from(leave(surface, surface.facing), asks);
    let sharp = follows_light(look);
    if sharp {
        if stops == 0u && has_clear_front(stop, around) {
            *to_light = in_window(stop, angle_at_lens(notes[index * ROWS_OF_MOVING].w, true));
            notes[index * ROWS_OF_MOVING + 3u].z = -1.0;
        }
    } else {
        let pick = light_by_chance(receiver, choice.x);
        if pick.chance > 0.0 && (pick.what & GLOWS) == 0u {
            *to_light = light_from_lamp(surface, look, scattering, receiver, pick, place_on_light);
        } else if pick.chance > 0.0 && CHOOSES_GLOW {
            let u = roll(dice, first_roll + ROLL_TRIANGLE);
            *to_light = light_from_glow(surface, look, scattering, receiver, pick, u, place_on_light, goal);
        }
        // A glowing object's brightness is only known after the shadow ray.
        if several {
            *to_light = choose_for_exit(stop, receiver, (*path).carries, lamps, first_roll, *to_light);
        }
        (*to_light).light *= (*path).carries;
    }
    // What is around light that goes on behind the surface.
    var behind = around;
    let turned = turns + select(0u, 1u, IN_CLOUD);
    if HAS_INSIDES {
        if is_open(look) {
            go_through(&behind, surface, inside_of(look, scattering));
        }
        if (*to_light).distance > 0.0 {
            let is_behind = dot((*to_light).direction, surface.facing) < 0.0;
            let kinds = select((*to_light).goal >> 24u, RAYS_SHADOW, (*to_light).goal == 0u);
            let around_ray = seen_around(around_which(is_behind, around, behind), kinds);
            let way = (*to_light).distance + gap_to_lamp(surface, (*to_light).direction);
            (*to_light).light *= left_of_light(medium_of(around_ray, turned).extinction, way);
            insides[index].of_shadow_ray = around_ray.objects;
        }
    }

    let way_through = draw_for_stop(dice, first_roll, ROLL_WAY_THROUGH, (*path).pixel).x;
    let next = scatter(scattering, vec3f(draw_for_stop(dice, first_roll, ROLL_DIRECTION, (*path).pixel), way_through));
    if next.density <= 0.0 || !(next.is_below || can_go(surface, look, next.direction)) {
        return ENDS;
    }
    (*path).carries *= next.share;
    // Do not lose the guide halfway through a polished chain. Paths that continue
    // without a lottery also keep their actual weight.
    let finding_color = view.optical_guides == 1u && ((*path).guides & 0xffffffu) != 0u;
    if finding_color && !IN_CLOUD && !COMES_OUT && next.rays == RAYS_MIRROR && can_refract(stop) {
        notes[index * ROWS_OF_MOVING + 3u].w = 1.0;
    }
    if (stops > 0u || COMES_OUT) && !finding_color {
        // Paths that carry little end early, and the ones that survive carry more. The
        // square root matches how strongly the eye sees dark places.
        let most = max((*path).carries.x, max((*path).carries.y, (*path).carries.z));
        let survives = min(1.0, sqrt(max(most, 0.0)));
        if choice.y >= survives {
            return ENDS;
        }
        (*path).carries /= survives;
    }
    (*path).origin = leave(surface, next.direction);
    (*path).direction = next.direction;
    if HAS_SKIN && next.is_below {
        if is_news {
            remember(index, around);
        }
        let skin = skin_of(surface, look.settings);
        ways_below[index] = WayBelow(
            skin.extinction, surface.object, skin.albedo, surface.triangle, surface.facing, clearance(surface), hit_weights);
        return GOES_BELOW;
    }
    (*path).density = select(next.density, -1.0, sharp);
    (*path).stops += 1u;
    (*path).guides = insertBits((*path).guides, next.rays, 24u, 7u);
    if HAS_INSIDES {
        let is_behind = dot(next.direction, surface.facing) < 0.0;
        let around_next = seen_around(around_which(is_behind, around, behind), next.rays);
        remember(index, around_next);
        let behind = behind_wall(surface, next.direction);
        insides[index].behind_wall = behind;
        if view.max_turns > 0u {
            let medium = medium_of(around_next, turned);
            let u = roll(dice, ROLL_WAY_TO_TURN + stops + 1u).x;
            let way = way_by_chance(medium, chances_of_colors(medium, (*path).carries), u);
            insides[index].reach = max(way - behind, 0.0);
            insides[index].turns = turned;
        }
    }
    return GOES_ON;
}

// Whether the ray met something only because that throws shadows.
fn is_black(hit: Hit, rays: u32) -> bool {
    return (objects[hit.object].role_and_glow & rays & ~RAYS_SHADOW) == 0u;
}

// Rays start a little off the wall that they leave, see `clearance`. So many meters of their way are
// behind them then.
fn behind_wall(surface: Surface, direction: vec3f) -> f32 {
    if IN_CLOUD {
        return 0.0;
    }
    return clearance(surface) / max(abs(dot(direction, surface.facing)), FLATTEST);
}

// A lamp is so much farther away from the wall itself than from where the ray to it starts.
fn gap_to_lamp(surface: Surface, direction: vec3f) -> f32 {
    if IN_CLOUD {
        return 0.0;
    }
    return clearance(surface) * abs(dot(direction, surface.facing));
}

// Light from the lamps a bounced ray crosses before it reaches a surface. They do not
// stop it. The path has just left a stop that could have asked them itself, as `asks_from` says.
// `density` is that of the path, and `chances` are those of the colors on this way, which `begins` a
// little before the ray.
fn light_on_the_way(
    ray: Ray,
    begins: f32,
    reach: f32,
    density: f32,
    asks: u32,
    medium: Medium,
    chances: vec3f,
    spread: f32,
) -> vec3f {
    var sum = vec3f(0.0);
    var next = in_beam(ray, reach, surroundings.first_light_node, spread);
    if next.row == NO_LIGHT {
        return sum;
    }
    let receiver = receiver_from(ray.origin, asks);
    var way: WayDown;
    while next.row != NO_LIGHT {
        let light = surroundings.lights[next.row];
        let left = left_by_chance(medium, chances, next.distance - begins);
        let arrives = left * radiance_against(light, ray.direction);
        if density < 0.0 {
            // A polished path is the only way of finding this light.
            sum += next.covered * arrives;
        } else {
            // `light_from_lamp` could have found it as well.
            let chance = chance_of_light(receiver, light.leaf, &way);
            let other = chance * light_density(light, receiver, ray.direction, next.distance);
            sum += trust_in(light, density, other) * arrives;
        }
        next = in_beam(ray, reach, next.after, spread);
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

const EXIT_CHOICES = 4u;

// After a random walk below a surface, a rare, very bright choice of lamp
// gives the noise remover a colored spot. Choose among four before tracing
// the one shadow ray we have. A candidate with weight w wins with probability
// w / total. Multiplying by total / (4 w) gives exactly the mean in expectation,
// including visibility. A black candidate counts in that mean too.
fn choose_for_exit(
    stop: Stop,
    receiver: Receiver,
    carries: vec3f,
    dice: Dice,
    first_roll: u32,
    first: ShadowRay,
) -> ShadowRay {
    var chosen = first;
    var weight = average(first.light * carries);
    var total = weight;
    for (var i = 1u; i < EXIT_CHOICES; i++) {
        if !may_do(WORK / 3u, WORK / 2u) {
            break;
        }
        let more = Dice(dice.sample + i, dice.pixel);
        let u = roll(more, first_roll + ROLL_LIGHT_AND_END);
        let pick = light_by_chance(receiver, u.x);
        if pick.chance <= 0.0 || (pick.what & GLOWS) != 0u {
            continue;
        }
        let place = roll(more, first_roll + ROLL_PLACE_ON_LIGHT);
        let candidate = light_from_lamp(stop.surface, stop.look, stop.scattering, receiver, pick, place);
        let power = average(candidate.light * carries);
        total += power;
        // Independent of which lamps and which places on them were drawn.
        if replaces(dice, ROLL_REPLACE + EXIT_CHOICES * first_roll, i, power, total) {
            chosen = candidate;
            weight = power;
        }
    }
    if weight > 0.0 {
        chosen.light *= total / (f32(EXIT_CHOICES) * weight);
    }
    return chosen;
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
    // Curve emission is found only by following the path.
    if (hit.triangle & CURVE) != 0u { return 0.0; }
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
    if (to_light.goal & GOAL) == 0u || all(to_light.light == vec3f(0.0)) {
        return;
    }
    may_do(WORK / 2u, WORK);
    let hit = hits[(to_light.goal & GOAL) - 1u];
    // What is around the ray has taken its share already. Only a wall that is met from inside could
    // still tell of something that nobody knew of, but glass does not glow to that side.
    let around = around_row(to_light.path);
    let ray = Ray(to_light.origin, 0.0, to_light.direction, FARTHEST);
    let stop = stop_at(ray, to_light.goal >> 24u, hit, around, vec3f(1.0));
    tell_work();
    if is_exhausted() {
        paths[to_light.path].stops = BROKEN;
        return;
    }
    paths[to_light.path].found += to_light.light * stop.scattering.glow;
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
    if id.x >= slice.count || given_up || paths[id.x].stops == OUTSIDE {
        return;
    }
    let path = paths[id.x];
    if path.stops == BROKEN || !is_usable(vec4f(path.found, 1.0)) {
        atomicAdd(&receipt.broken, 1u);
        return;
    }
    let saw_nothing = is_nothing(path.found);
    film[path.pixel].light += select(path.found, vec3f(0.0), saw_nothing);
    film[path.pixel].counts += select(ONE_SOLID_SAMPLE, ONE_SAMPLE, saw_nothing);
    add_notes(id.x, path.pixel);
}
