// What light does on surfaces that only send it back evenly in all directions. Very many
// are like that, and this is a small program. `layers.wgsl` has the same functions for
// everything else.

struct Scattering {
    // Light that the surface gives off by itself.
    glow: vec3f,
    normal: vec3f,
    color: vec3f,
}

// Prepares the questions below, for one place and one direction of view.
fn scattering_at(surface: Surface, look: Look, matte_normal: vec3f, view: vec3f, carries: vec3f) -> Scattering {
    let settings = look.settings;
    let color = saturate(settings.base_weight) * saturate(settings.base_color);
    let glow = max(settings.emission_luminance, 0.0) * max(settings.emission_color, vec3f(0.0));
    return Scattering(glow, matte_normal, color);
}

// Whether light from behind can come through.
fn is_open(look: Look) -> bool {
    return false;
}

// What is left of light that has come this far through the inside of something.
fn left_after(surface: Surface, look: Look, scattering: Scattering, distance: f32) -> vec3f {
    return vec3f(1.0);
}

// How the surface looks without any light.
fn traits_of(scattering: Scattering, viewer: vec3f) -> Traits {
    return Traits(scattering.color, vec3f(0.0), scattering.normal, 1.0);
}

// Which part of the light from a direction goes on to the viewer. The cosine is in it.
fn share_from(scattering: Scattering, direction: vec3f) -> vec3f {
    return scattering.color * matte_density(scattering, direction);
}

// The same, and which rays would have found this light. All that this surface does is matte.
fn share_and_rays_from(scattering: Scattering, direction: vec3f, u: f32, rays: ptr<function, u32>) -> vec3f {
    *rays = RAYS_FROM_MATTE;
    return share_from(scattering, direction);
}

// How likely `scatter` chooses a direction.
fn scatter_density(scattering: Scattering, direction: vec3f) -> f32 {
    return matte_density(scattering, direction);
}

fn matte_density(scattering: Scattering, direction: vec3f) -> f32 {
    return max(dot(direction, scattering.normal), 0.0) / PI;
}

// A direction for a path to go on, by chance. No light comes back from what is black, so the path
// ends there. Drawings that only glow are like that.
fn scatter(scattering: Scattering, u: vec3f) -> Scattered {
    let direction = on_matte_hemisphere(u.xy, scattering.normal);
    let is_black = all(scattering.color == vec3f(0.0));
    let density = select(matte_density(scattering, direction), 0.0, is_black);
    return Scattered(direction, scattering.color, density, RAYS_FROM_MATTE);
}
