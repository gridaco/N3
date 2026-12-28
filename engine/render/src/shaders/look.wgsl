// Chiang scattering, in the units of the MaterialX PBR specification.
struct Fiber {
    absorption: vec3f,
    tint_r: vec3f,
    tint_tt: vec3f,
    tint_trt: vec3f,
    roughness_r: vec2f,
    roughness_tt: vec2f,
    roughness_trt: vec2f,
    ior: f32,
    cuticle: f32,
}

fn fiber_defaults() -> Fiber {
    return Fiber(vec3f(0.0), vec3f(1.0), vec3f(1.0), vec3f(1.0),
        vec2f(0.1), vec2f(0.05), vec2f(0.2), 1.55, 0.5);
}

// Independent of the OpenPBR stack. The colors already include their weights.
struct DiffuseMix {
    weight: f32,
    reflection: vec3f,
    transmission: vec3f,
}

fn no_mix() -> DiffuseMix {
    return DiffuseMix(1.0, vec3f(0.0), vec3f(0.0));
}

// How a surface looks at one place.
struct Look {
    settings: OpenPbr,
    // Unit directions in the world. The normals point to where the ray came from.
    normal: vec3f,
    coat_normal: vec3f,
    // Along the surface, or zero when nobody says where it should point.
    tangent: vec3f,
    fiber: Fiber,
    diffuse: DiffuseMix,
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
        // The opacity, 35, is not among them. `holes.wgsl` needs it earlier.
        // Networks have normals that point outside.
        case 36u: { (*look).normal = side * value.xyz; }
        case 37u: { (*look).coat_normal = side * value.xyz; }
        case 38u: { (*look).tangent = value.xyz; }
        case 39u: { (*look).fiber.absorption = value.xyz; }
        case 40u: { (*look).fiber.tint_r = value.xyz; }
        case 41u: { (*look).fiber.tint_tt = value.xyz; }
        case 42u: { (*look).fiber.tint_trt = value.xyz; }
        case 43u: { (*look).fiber.roughness_r = value.xy; }
        case 44u: { (*look).fiber.roughness_tt = value.xy; }
        case 45u: { (*look).fiber.roughness_trt = value.xy; }
        case 46u: { (*look).fiber.ior = value.x; }
        case 47u: { (*look).fiber.cuticle = value.x; }
        case 48u: { (*look).diffuse.weight = saturate(value.x); }
        case 49u: { (*look).diffuse.reflection = max(value.xyz, vec3f(0.0)); }
        case 50u: { (*look).diffuse.transmission = max(value.xyz, vec3f(0.0)); }
        default: {}
    }
}

// How the material looks at this place.
fn look_at(surface: Surface) -> Look {
    let material = materials[objects[surface.object].material];
    var look = Look(material.settings, surface.normal, surface.normal, vec3f(0.0), fiber_defaults(), no_mix());
    if material.step_count > 0u {
        run_network(material.first_step, material.step_count, surface, &look);
        look.normal = usable(look.normal, surface.normal);
        look.coat_normal = usable(look.coat_normal, surface.normal);
    }
    return look;
}

// Networks can come up with anything.
fn usable(normal: vec3f, otherwise: vec3f) -> vec3f {
    let size = length(normal);
    return select(otherwise, normal / size, size > 0.0 && size < 1e18);
}
