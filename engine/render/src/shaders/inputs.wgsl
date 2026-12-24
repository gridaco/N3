// The settings in the form Adobe's code wants them. Networks can come up with anything, so
// everything is brought back to where it means something.
fn openpbr_inputs(settings: OpenPbr, axes: OpenPBR_Basis, coat_axes: OpenPBR_Basis) -> OpenPBR_ResolvedInputs {
    let along_the_tangent = vec2f(1.0, 0.0);
    return OpenPBR_ResolvedInputs(
        saturate(settings.base_weight),
        saturate(settings.base_color),
        saturate(settings.base_diffuse_roughness),
        saturate(settings.base_metalness),
        saturate(settings.subsurface_weight),
        saturate(settings.subsurface_color),
        max(settings.subsurface_radius, 0.0),
        saturate(settings.subsurface_radius_scale),
        clamp(settings.subsurface_scatter_anisotropy, -1.0, 1.0),
        max(settings.specular_weight, 0.0),
        saturate(settings.specular_color),
        saturate(settings.specular_roughness),
        saturate(settings.specular_roughness_anisotropy),
        max(settings.specular_ior, LEAST_IOR),
        along_the_tangent,
        saturate(settings.coat_weight),
        saturate(settings.coat_color),
        saturate(settings.coat_roughness),
        saturate(settings.coat_roughness_anisotropy),
        max(settings.coat_ior, LEAST_IOR),
        saturate(settings.coat_darkening),
        along_the_tangent,
        saturate(settings.fuzz_weight),
        saturate(settings.fuzz_color),
        saturate(settings.fuzz_roughness),
        saturate(settings.transmission_weight),
        saturate(settings.transmission_color),
        max(settings.transmission_depth, 0.0),
        saturate(settings.transmission_scatter),
        clamp(settings.transmission_scatter_anisotropy, -1.0, 1.0),
        saturate(settings.transmission_dispersion_scale),
        max(settings.transmission_dispersion_abbe_number, 1.0),
        saturate(settings.thin_film_weight),
        max(settings.thin_film_thickness, 0.0),
        max(settings.thin_film_ior, LEAST_IOR),
        max(settings.emission_luminance, 0.0),
        max(settings.emission_color, vec3f(0.0)),
        saturate(settings.geometry_opacity),
        settings.geometry_thin_walled == 1.0,
        axes,
        coat_axes,
    );
}

// Below 1, light bends as in a bubble under water. Zero would make no sense.
const LEAST_IOR = 1e-3;
