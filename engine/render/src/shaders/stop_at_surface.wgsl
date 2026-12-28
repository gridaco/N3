// Where a path stops at a surface. `cloud.wgsl` has the same functions for one that turns in a
// cloud.

const IN_CLOUD = false;
const COMES_OUT = false;

// What a ray meets, and what light does there.
struct Stop {
    surface: Surface,
    look: Look,
    // Back along the ray.
    viewer: vec3f,
    scattering: Scattering,
}

fn stop_at(ray: Ray, rays: u32, hit: Hit, around: Around, carries: vec3f) -> Stop {
    let surface = surface_at(ray, hit);
    // Never quite along the surface, where rounding would decide what is in front of it.
    let back = -normalize(ray.direction);
    let viewer = normalize(back + max(1e-3 - dot(back, surface.facing), 0.0) * surface.facing);
    var look = look_at(surface);
    // See `is_time_to_leave`.
    if around.is_leaving && surface.side < 0.0 && is_open(look) {
        look.settings.specular_ior = 1.0;
    }
    let matte_normal = look.normal;
    // Matte things, the first kind, mirror nothing.
    if KIND != 0u {
        look.normal = lifted(look.normal, viewer, surface.facing);
        look.coat_normal = lifted(look.coat_normal, viewer, surface.facing);
    }
    return Stop(surface, look, viewer, scattering_at(surface, look, matte_normal, viewer, carries));
}

// What the camera sees there.
fn object_at(stop: Stop) -> u32 {
    return stop.surface.object;
}

// What a path has to remember of the surface to know later which lights it could have asked.
fn asks_from(stop: Stop) -> u32 {
    return packed_receiver(stop.surface.facing, is_open(stop.look));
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
    if KIND == HAIR { return true; }
    var above = dot(direction, look.normal);
    if look.settings.coat_weight > 0.0 {
        above = max(above, dot(direction, look.coat_normal));
    }
    return above * dot(direction, surface.facing) > 0.0;
}
