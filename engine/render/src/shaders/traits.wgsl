// What `matte.wgsl` and `layers.wgsl` say about a surface.

// Where light goes on after a surface.
struct Scattered {
    direction: vec3f,
    // What it still carries of the light, given that it was chosen by chance.
    share: vec3f,
    // How likely that was. Zero: it does not go on.
    density: f32,
    // Which rays it goes on with, as in `roles.wgsl`.
    rays: u32,
    // It goes below the skin of the surface.
    is_below: bool,
}

// How it looks without any light.
struct Traits {
    // Which part of the light it sends on evenly, or nearly so, and which like a mirror.
    even: vec3f,
    sharp: vec3f,
    normal: vec3f,
    // 0 is a mirror, and 1 is matte.
    roughness: f32,
}

// Adds a layer that sends on so much of the light. `alpha` is the roughness of its microfacets.
fn add_layer(traits: ptr<function, Traits>, color: vec3f, alpha: f32, normal: vec3f) {
    let evenly = smoothstep(0.0, 0.15, alpha);
    let weight = average(color);
    (*traits).even += evenly * color;
    (*traits).sharp += (1.0 - evenly) * color;
    (*traits).normal += weight * normal;
    (*traits).roughness += weight * sqrt(alpha);
}

// `normal` is that of something black.
fn mean_of_layers(traits: Traits, normal: vec3f) -> Traits {
    let weight = average(traits.even + traits.sharp);
    if weight <= 0.0 {
        return Traits(vec3f(0.0), vec3f(0.0), normal, 1.0);
    }
    return Traits(traits.even, traits.sharp, traits.normal / weight, traits.roughness / weight);
}

fn average(color: vec3f) -> f32 {
    return (color.x + color.y + color.z) / 3.0;
}
