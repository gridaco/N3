// Finds out what the camera is in, before any path begins there. Goes behind `insides.wgsl`.
//
// Whatever light can get out of, without having gone into it before, has been around it from the
// start. So one thread follows a ray from the camera past all surfaces that the camera sees.

// It does not matter which of several surfaces in the same place is in front.
const GOES_ON = true;
const HAS_ROLES = true;
const ORDERED = false;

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
    var around_eye: Around;
    around_eye.objects = vec4u(NOBODY);
    // What is around the ray, but not around the camera.
    var entered = around_eye;
    let sight = sight_through(0.5 * vec2f(view.size), vec2f(0.0));
    let ray = Ray(sight.origin + view.near * sight.direction, 0.0, AWAY, FARTHEST);
    var place = NO_PLACE;
    for (var i = 0u; i < MOST_WALLS; i++) {
        let hit = next_hit(ray, RAYS_CAMERA, &place);
        if hit.distance < 0.0 {
            break;
        }
        var surface = surface_at(ray, hit);
        let look = look_at(surface);
        let scattering = scattering_at(surface, look, surface.normal, -ray.direction, vec3f(1.0));
        let absorption = absorption_inside(look, scattering);
        if surface.side < 0.0 && !is_among(entered.objects, surface.object) {
            surface.side = 1.0;
            go_through(&around_eye, surface, absorption);
        } else {
            go_through(&entered, surface, absorption);
        }
    }
    let row = arrayLength(&insides) - 1u;
    insides[row].objects = around_eye.objects;
    insides[row].absorption = around_eye.absorption;
    tell_work();
}
