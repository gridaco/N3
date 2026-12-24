// What a surface is made of, in the terms of OpenPBR 1.1.1. Matches `OpenPbr` in
// `scene/material.rs`.
struct OpenPbr {
    base_color: vec3f,
    base_weight: f32,
    specular_color: vec3f,
    specular_weight: f32,
    coat_color: vec3f,
    coat_weight: f32,
    fuzz_color: vec3f,
    fuzz_weight: f32,
    transmission_color: vec3f,
    transmission_weight: f32,
    transmission_scatter: vec3f,
    transmission_depth: f32,
    subsurface_color: vec3f,
    subsurface_weight: f32,
    subsurface_radius_scale: vec3f,
    subsurface_radius: f32,
    emission_color: vec3f,
    emission_luminance: f32,
    base_diffuse_roughness: f32,
    base_metalness: f32,
    specular_roughness: f32,
    specular_roughness_anisotropy: f32,
    specular_ior: f32,
    coat_roughness: f32,
    coat_roughness_anisotropy: f32,
    coat_ior: f32,
    coat_darkening: f32,
    fuzz_roughness: f32,
    subsurface_scatter_anisotropy: f32,
    transmission_scatter_anisotropy: f32,
    transmission_dispersion_scale: f32,
    transmission_dispersion_abbe_number: f32,
    thin_film_weight: f32,
    thin_film_thickness: f32,
    thin_film_ior: f32,
    geometry_opacity: f32,
    // 1: a sheet without an inside.
    geometry_thin_walled: f32,
    padding: f32,
}

// How a surface looks at one place.
struct Look {
    settings: OpenPbr,
    // Unit directions in the world. The normals point to where the ray came from.
    normal: vec3f,
    coat_normal: vec3f,
    // Along the surface, or zero when nobody says where it should point.
    tangent: vec3f,
}

// Gives a setting of a look a new value, on this side of the surface. The numbers are those
// of `Setting` in `scene/network.rs`.
fn put(look: ptr<function, Look>, side: f32, setting: u32, value: vec4f) {
    switch setting {
        case 0u: { (*look).settings.base_color = value.xyz; }
        case 1u: { (*look).settings.base_weight = value.x; }
        case 2u: { (*look).settings.specular_color = value.xyz; }
        case 3u: { (*look).settings.specular_weight = value.x; }
        case 4u: { (*look).settings.coat_color = value.xyz; }
        case 5u: { (*look).settings.coat_weight = value.x; }
        case 6u: { (*look).settings.fuzz_color = value.xyz; }
        case 7u: { (*look).settings.fuzz_weight = value.x; }
        case 8u: { (*look).settings.transmission_color = value.xyz; }
        case 9u: { (*look).settings.transmission_weight = value.x; }
        case 10u: { (*look).settings.transmission_scatter = value.xyz; }
        case 11u: { (*look).settings.transmission_depth = value.x; }
        case 12u: { (*look).settings.subsurface_color = value.xyz; }
        case 13u: { (*look).settings.subsurface_weight = value.x; }
        case 14u: { (*look).settings.subsurface_radius_scale = value.xyz; }
        case 15u: { (*look).settings.subsurface_radius = value.x; }
        case 16u: { (*look).settings.emission_color = value.xyz; }
        case 17u: { (*look).settings.emission_luminance = value.x; }
        case 18u: { (*look).settings.base_diffuse_roughness = value.x; }
        case 19u: { (*look).settings.base_metalness = value.x; }
        case 20u: { (*look).settings.specular_roughness = value.x; }
        case 21u: { (*look).settings.specular_roughness_anisotropy = value.x; }
        case 22u: { (*look).settings.specular_ior = value.x; }
        case 23u: { (*look).settings.coat_roughness = value.x; }
        case 24u: { (*look).settings.coat_roughness_anisotropy = value.x; }
        case 25u: { (*look).settings.coat_ior = value.x; }
        case 26u: { (*look).settings.coat_darkening = value.x; }
        case 27u: { (*look).settings.fuzz_roughness = value.x; }
        case 28u: { (*look).settings.subsurface_scatter_anisotropy = value.x; }
        case 29u: { (*look).settings.transmission_scatter_anisotropy = value.x; }
        case 30u: { (*look).settings.transmission_dispersion_scale = value.x; }
        case 31u: { (*look).settings.transmission_dispersion_abbe_number = value.x; }
        case 32u: { (*look).settings.thin_film_weight = value.x; }
        case 33u: { (*look).settings.thin_film_thickness = value.x; }
        case 34u: { (*look).settings.thin_film_ior = value.x; }
        case 35u: { (*look).settings.geometry_opacity = value.x; }
        // Networks have normals that point outside.
        case 36u: { (*look).normal = side * value.xyz; }
        case 37u: { (*look).coat_normal = side * value.xyz; }
        case 38u: { (*look).tangent = value.xyz; }
        default: {}
    }
}
