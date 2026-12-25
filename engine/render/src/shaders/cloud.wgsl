// What light does where it turns in a cloud: in milk, in cloudy glass, in fog. It has met something
// tiny there, and goes on in another direction. This has the functions of `matte.wgsl` and of
// `stop_at_surface.wgsl`, only that there is no surface.

const IN_CLOUD = true;
const COMES_OUT = false;

struct Scattering {
    // Nothing in a cloud gives off light by itself.
    glow: vec3f,
    // Where the light was going.
    along: vec3f,
    // How much of it each of the things that are around turns, for every color, how likely chance
    // takes this one, and which way it turns light.
    shares: array<vec3f, 4>,
    chances: vec4f,
    anisotropies: vec4f,
    // Which part of the light that meets something is not lost.
    color: vec3f,
    // Which rays it goes on with, as in `roles.wgsl`.
    rays: u32,
}

struct Stop {
    surface: Surface,
    look: Look,
    viewer: vec3f,
    scattering: Scattering,
    // The thing that turns most of the light.
    object: u32,
}

fn stop_at(ray: Ray, rays: u32, hit: Hit, around: Around, carries: vec3f) -> Stop {
    var stop: Stop;
    stop.surface.position = ray.origin + hit.distance * ray.direction;
    stop.surface.side = 1.0;
    stop.surface.object = NOBODY;
    stop.scattering.along = normalize(ray.direction);
    stop.viewer = -stop.scattering.along;
    // Light that has turned comes from all sides, like light on matte things, and the same rays ask
    // for it. But if those do not see what it is in, they would get out without noticing. Then it
    // stays what it was.
    let is_seen = all(seen_around(around, RAYS_MATTE).objects == around.objects);
    stop.scattering.rays = select(rays, RAYS_FROM_MATTE, is_seen);
    var medium: Medium;
    var chances = vec4f(0.0);
    var most = 0.0;
    for (var i = 0u; i < 4u; i++) {
        if around.objects[i] != NOBODY {
            let thing = thing_in(around, i);
            medium.extinction += thing.extinction;
            medium.scattering += thing.scattering;
            stop.scattering.shares[i] = thing.scattering;
            stop.scattering.anisotropies[i] = thing.anisotropy;
            chances[i] = dot(carries, thing.scattering);
            if chances[i] > most {
                most = chances[i];
                stop.object = around.objects[i];
            }
        }
    }
    for (var i = 0u; i < 4u; i++) {
        stop.scattering.shares[i] /= max(medium.scattering, vec3f(1e-20));
    }
    stop.scattering.chances = chances / max(dot(chances, vec4f(1.0)), 1e-20);
    stop.scattering.color = medium.scattering / max(medium.extinction, vec3f(1e-20));
    return stop;
}

fn object_at(stop: Stop) -> u32 {
    return stop.object;
}

fn asks_from(stop: Stop) -> u32 {
    return FROM_ALL_SIDES;
}

fn can_go(surface: Surface, look: Look, direction: vec3f) -> bool {
    return true;
}

// There is no other side.
fn is_open(look: Look) -> bool {
    return false;
}

fn inside_of(look: Look, scattering: Scattering) -> Inside {
    return Inside();
}

fn traits_of(scattering: Scattering, viewer: vec3f) -> Traits {
    return Traits(scattering.color, vec3f(0.0), viewer, 1.0);
}

// Which part of the light from a direction goes on to the viewer.
fn share_from(scattering: Scattering, direction: vec3f) -> vec3f {
    let cosine = dot(scattering.along, direction);
    var share = vec3f(0.0);
    for (var i = 0u; i < 4u; i++) {
        share += scattering.shares[i] * turning_density(scattering.anisotropies[i], cosine);
    }
    return share;
}

fn share_and_rays_from(scattering: Scattering, direction: vec3f, u: f32, rays: ptr<function, u32>) -> vec3f {
    *rays = scattering.rays;
    return share_from(scattering, direction);
}

fn scatter_density(scattering: Scattering, direction: vec3f) -> f32 {
    let cosine = dot(scattering.along, direction);
    var density = 0.0;
    for (var i = 0u; i < 4u; i++) {
        density += scattering.chances[i] * turning_density(scattering.anisotropies[i], cosine);
    }
    return density;
}

fn scatter(scattering: Scattering, u: vec3f) -> Scattered {
    var which = 0u;
    var rest = u.z;
    while which < 3u && rest >= scattering.chances[which] {
        rest -= scattering.chances[which];
        which += 1u;
    }
    let cosine = turn_by_chance(scattering.anisotropies[which], u.x);
    let across = sqrt(max(1.0 - cosine * cosine, 0.0));
    let around = 2.0 * PI * u.y;
    let local = vec3f(across * cos(around), across * sin(around), cosine);
    let direction = normalize(basis_around(scattering.along) * local);
    let density = scatter_density(scattering, direction);
    return Scattered(direction, share_from(scattering, direction) / density, density, scattering.rays, false);
}
