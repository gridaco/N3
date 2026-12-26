// Where rays stop in a scene in which some surfaces have holes: leaves cut out with a
// picture, nets, veils. A veil that is there to a third has holes as well, only too fine to
// see. Rays go through holes as if there was nothing, so that is no bounce.

const GOES_ON = true;
const HAS_HOLES = true;

// Whether some rays do not meet everything.
override HAS_ROLES = false;
// Whether some surfaces are in front of others in the same place.
override ORDERED = false;
// Whether something lets light through. Then it matters what touches what.
override TOUCHES = false;

// All that matters here about how a surface looks.
struct Look {
    opacity: f32,
}

// The steps that are run here set nothing but the opacity.
fn put(look: ptr<function, Look>, side: f32, setting: u32, value: vec4f) {
    (*look).opacity = value.x;
}

// How much of the surface is there, where the ray meets it.
fn opacity_at(ray: Ray, hit: Hit) -> f32 {
    let material = materials[objects[hit.object].material];
    var look = Look(material.settings.geometry_opacity);
    if material.hole_step_count > 0u {
        let first = material.first_step + material.step_count;
        run_network(first, material.hole_step_count, surface_at(ray, hit), &look);
    }
    return clamp(look.opacity, 0.0, 1.0);
}

// Whether a walk has to ask what is there when it meets this object.
fn may_have_hole(object: u32) -> bool {
    let material = objects[object].material;
    return materials[material].hole_step_count > 0u || materials[material].settings.geometry_opacity < 1.0;
}

// Whether the ray has met nothing but a hole in it.
fn has_hole(ray: Ray, hit: Hit) -> bool {
    return opacity_at(ray, hit) == 0.0;
}

// So many surfaces a ray can go through that are there in part. The next one stops it, whatever it
// is. The same as what we allow Cycles, but that also counts holes.
const MOST_VEILS = 64u;

// Whether a ray goes on behind the surface that it met.
fn goes_through(passage: ptr<function, Passage>, ray: Ray, hit: Hit) -> bool {
    let opacity = opacity_at(ray, hit);
    (*passage).left *= 1.0 - opacity;
    (*passage).surfaces += u32(opacity > 0.0);
    return (*passage).left > (*passage).chance && (*passage).surfaces <= MOST_VEILS;
}

// Light from a lamp gets through until nothing is left of it.
fn chance_of(path: u32) -> f32 {
    if TO_LAMPS {
        return 0.0;
    }
    let purpose = ROLLS_PER_STOP * stops_of(paths[path]) + ROLL_WAY_THROUGH;
    return roll(dice_of(paths[path].pixel), purpose).y;
}

// What is only partly there gives off that part of its light. The last thing that a ray can meet
// stops it, so it counts as all there.
fn arrive(passage: ptr<function, Passage>, ray: Ray, goal: Hit) {
    if (*passage).surfaces < MOST_VEILS {
        (*passage).left *= opacity_at(ray, goal);
    }
}
