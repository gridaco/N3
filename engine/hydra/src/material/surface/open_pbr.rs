//! MaterialX' OpenPBR surface has the same settings, by the same names.

use n3_render::Setting::*;

use super::Surface;

pub fn read(surface: &mut Surface) {
    surface.copy_all(&[
        (BaseWeight, "base_weight"),
        (BaseColor, "base_color"),
        (BaseDiffuseRoughness, "base_diffuse_roughness"),
        (BaseMetalness, "base_metalness"),
        (SpecularWeight, "specular_weight"),
        (SpecularColor, "specular_color"),
        (SpecularRoughness, "specular_roughness"),
        (SpecularIor, "specular_ior"),
        (GeometryOpacity, "geometry_opacity"),
    ]);
    if surface.has(TransmissionWeight, "transmission_weight") {
        surface.copy_length(TransmissionDepth, "transmission_depth");
        surface.copy_all(&[
            (TransmissionColor, "transmission_color"),
            (TransmissionScatter, "transmission_scatter"),
            (
                TransmissionScatterAnisotropy,
                "transmission_scatter_anisotropy",
            ),
            (TransmissionDispersionScale, "transmission_dispersion_scale"),
            (
                TransmissionDispersionAbbeNumber,
                "transmission_dispersion_abbe_number",
            ),
        ]);
    }
    if surface.has(SubsurfaceWeight, "subsurface_weight") {
        surface.copy_length(SubsurfaceRadius, "subsurface_radius");
        surface.copy_all(&[
            (SubsurfaceColor, "subsurface_color"),
            (SubsurfaceRadiusScale, "subsurface_radius_scale"),
            (SubsurfaceScatterAnisotropy, "subsurface_scatter_anisotropy"),
        ]);
    }
    if surface.has(FuzzWeight, "fuzz_weight") {
        surface.copy_all(&[(FuzzColor, "fuzz_color"), (FuzzRoughness, "fuzz_roughness")]);
    }
    let mut is_brushed = surface.has(SpecularRoughnessAnisotropy, "specular_roughness_anisotropy");
    if surface.has(CoatWeight, "coat_weight") {
        surface.copy_all(&[
            (CoatColor, "coat_color"),
            (CoatRoughness, "coat_roughness"),
            (CoatIor, "coat_ior"),
            (CoatDarkening, "coat_darkening"),
        ]);
        surface.copy_direction(CoatNormal, "geometry_coat_normal");
        if surface.has(CoatRoughnessAnisotropy, "coat_roughness_anisotropy") {
            is_brushed = true;
            if surface.call.is_given("geometry_coat_tangent") {
                surface.misses("Its coat is brushed the same way as what is below it.");
            }
        }
    }
    if surface.has(ThinFilmWeight, "thin_film_weight") {
        surface.copy_all(&[
            (ThinFilmThickness, "thin_film_thickness"),
            (ThinFilmIor, "thin_film_ior"),
        ]);
    }
    if surface.has(EmissionLuminance, "emission_luminance") {
        surface.copy(EmissionColor, "emission_color");
    }
    surface.copy_direction(Normal, "geometry_normal");
    if is_brushed {
        let tangent = surface.call.numbers("geometry_tangent");
        surface.set_direction(Tangent, tangent);
    }
    surface.copy_thin_walled("geometry_thin_walled");
}
