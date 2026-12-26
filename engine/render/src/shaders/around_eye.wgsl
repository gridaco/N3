// Finds out what paths are in when they begin. Goes behind `insides.wgsl`.
//
// Whatever light can get out of, without having gone into it before, has been around it from the
// start. So one thread follows a ray from the camera past all surfaces that the camera sees.
//
// That is about the middle of the picture. Not all paths begin there: a camera can see in parallel,
// or through a lens, or only what is some way ahead. So paths then go from there to their own start
// first. Nearly always there is no wall in between.

// It does not matter which of several surfaces in the same place is in front.
const GOES_ON = true;
const HAS_ROLES = true;
const ORDERED = false;
const TOUCHES = false;

// Up, where there is usually the least, and a little to the side, because walls are upright.
const AWAY = vec3f(0.0599, 0.9974, 0.0402);

// Behind so many surfaces it does not look any more. For what it misses, `left_unnoticed` does the
// best it can.
const MOST_WALLS = 64u;

@compute @workgroup_size(1)
fn look_around() {
    if is_given_up() {
        return;
    }
    let row = arrayLength(&insides) - 1u;
    insides[row].objects = vec4u(NOBODY);
    var around_eye = around_row(row);
    // What is around the ray, but not around the camera.
    var entered = around_eye;
    let ray = Ray(start_of_middle(), 0.0, AWAY, FARTHEST);
    var place = NO_PLACE;
    for (var i = 0u; i < MOST_WALLS; i++) {
        let hit = next_hit(ray, RAYS_CAMERA, &place);
        if hit.distance < 0.0 {
            break;
        }
        let surface = surface_at(ray, hit);
        let inside = behind(surface, ray);
        if is_unnoticed(surface, entered.objects) {
            go_in(&around_eye, surface.object, inside);
            remember(row, around_eye);
        } else {
            go_through(&entered, surface, inside);
        }
    }
    tell_work();
}

@compute @workgroup_size(64)
fn go_to_start(@builtin(global_invocation_id) id: vec3u) {
    if id.x >= slice.count || is_given_up() {
        return;
    }
    let path = paths[id.x];
    if path.stops == OUTSIDE {
        return;
    }
    let middle = start_of_middle();
    let ray = Ray(middle, 0.0, path.origin + view.near * path.direction - middle, 1.0);
    var around = around_row(id.x);
    let around_middle = around.objects;
    var place = NO_PLACE;
    for (var i = 0u; i < MOST_WALLS; i++) {
        let hit = next_hit(ray, RAYS_CAMERA, &place);
        if hit.distance < 0.0 {
            break;
        }
        let surface = surface_at(ray, hit);
        go_through(&around, surface, behind(surface, ray));
        remember(id.x, around);
    }
    if any(around.objects != around_middle) {
        insides[id.x].reach = first_reach(id.x, path, dice_of(path.pixel));
    }
    tell_work();
}

// Where the line of sight through the middle of the picture begins.
fn start_of_middle() -> vec3f {
    let sight = sight_through(0.5 * vec2f(view.size), vec2f(0.0));
    return sight.origin + view.near * sight.direction;
}

// What light finds behind a wall.
fn behind(surface: Surface, ray: Ray) -> Inside {
    let look = look_at(surface);
    let viewer = -normalize(ray.direction);
    return inside_of(look, scattering_at(surface, look, surface.normal, viewer, vec3f(1.0)));
}
