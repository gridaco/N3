//! Autodesk's Standard Surface, which has almost the same layers as OpenPBR.
//!
//! MaterialX comes with a translation from one to the other. Most of it is here, but not
//! where it goes against MaterialX' own definition of Standard Surface:
//!
//! - A coat colors what is below it once. The translation does so twice, and it takes the
//!   coats of metals away.
//! - A black `specular_color` takes the shine away. The translation makes it white.
//! - `transmission_dispersion` is an Abbe number, not a share.
//! - `coat_affect_color` makes the colors below a coat deeper, and nothing else makes them
//!   darker. The translation darkens them by `coat_affect_roughness`.
//! - `opacity` counts by its luminance, not by its red alone.

use glam::{Vec4, vec3};
use n3_render::Binary;
use n3_render::Setting::*;

use super::Surface;
use crate::material::nodes::rotate_3d;
use crate::material::wiring::Numbers;

pub fn read(surface: &mut Surface) {
    let [none, all] = [0.0, 1.0].map(Numbers::one);
    surface.copy_all(&[
        (BaseWeight, "base"),
        (BaseDiffuseRoughness, "diffuse_roughness"),
        (SpecularColor, "specular_color"),
    ]);
    let [metalness, coat, transmission] =
        ["metalness", "coat", "transmission"].map(|name| surface.call.numbers(name));
    surface.set(BaseMetalness, metalness);
    surface.set(CoatWeight, coat);
    surface.set(TransmissionWeight, transmission);

    // The shine of metals does not depend on this one, but it does in OpenPBR.
    let specular = surface.call.numbers("specular");
    let specular = surface.call.wiring().mix(specular, all, metalness);
    surface.set(SpecularWeight, specular);

    // Colors below a coat can be deeper, but not those of metals.
    let deeper = surface.call.numbers("coat_affect_color");
    let w = surface.call.wiring();
    let deeper = w.multiply(deeper, coat);
    let of_skin = w.add(all, deeper);
    let of_metal = w.mix(of_skin, all, metalness);
    let color = below_coat(surface, "base_color", of_metal);
    surface.set(BaseColor, color);

    shine_below_coat(surface, coat, transmission);
    if !transmission.is(0.0) {
        glass(surface);
    }
    if surface.has(SubsurfaceWeight, "subsurface") {
        let color = below_coat(surface, "subsurface_color", of_skin);
        surface.set(SubsurfaceColor, color);
        surface.copy_length(SubsurfaceRadius, "subsurface_scale");
        surface.copy_all(&[
            (SubsurfaceRadiusScale, "subsurface_radius"),
            (SubsurfaceScatterAnisotropy, "subsurface_anisotropy"),
        ]);
    }
    if surface.has(FuzzWeight, "sheen") {
        surface.copy(FuzzColor, "sheen_color");
        // Both kinds of fuzz look most alike with this, say those who made the translation.
        let roughness = surface.call.numbers("sheen_roughness");
        let w = surface.call.wiring();
        let roughness = w.binary(Binary::Power, roughness, Numbers::one(0.4));
        surface.set(FuzzRoughness, roughness);
    }
    if !coat.is(0.0) {
        surface.copy_all(&[
            (CoatColor, "coat_color"),
            (CoatRoughness, "coat_roughness"),
            (CoatIor, "coat_IOR"),
        ]);
        surface.set(CoatDarkening, none);
        surface.copy_direction(CoatNormal, "coat_normal");
    }
    // This one is in nanometers.
    let thickness = surface.call.numbers("thin_film_thickness");
    if !thickness.is(0.0) {
        let w = surface.call.wiring();
        let is_there = w.choose(thickness, none, all, none);
        let micrometers = w.multiply(thickness, Numbers::one(1e-3));
        surface.set(ThinFilmWeight, is_there);
        surface.set(ThinFilmThickness, micrometers);
        surface.copy(ThinFilmIor, "thin_film_IOR");
    }
    if surface.has(EmissionLuminance, "emission") {
        surface.copy(EmissionColor, "emission_color");
    }
    let opacity = surface.call.numbers("opacity");
    // What the library's `luminance` takes when nobody says anything else.
    let shares = Numbers::three(vec3(0.272_228_7, 0.674_081_8, 0.053_689_5));
    let opacity = surface.call.wiring().dot(opacity, shares);
    surface.set(GeometryOpacity, opacity);
    surface.copy_direction(Normal, "normal");
    brush(surface, coat);
    surface.copy_thin_walled("thin_walled");
}

fn below_coat(surface: &mut Surface, name: &str, deeper: Numbers) -> Numbers {
    let color = surface.call.numbers(name);
    if deeper.is(1.0) {
        return color;
    }
    let w = surface.call.wiring();
    let color = w.binary(Binary::Maximum, color, Numbers::one(0.0));
    w.binary(Binary::Power, color, deeper)
}

fn shine_below_coat(surface: &mut Surface, coat: Numbers, transmission: Numbers) {
    let [roughness, refraction] =
        ["specular_roughness", "specular_IOR"].map(|name| surface.call.numbers(name));
    if coat.is(0.0) {
        surface.set(SpecularRoughness, roughness);
        surface.set(SpecularIor, refraction);
        return;
    }
    let coat_roughness = surface.call.numbers("coat_roughness");
    let rougher = surface.call.numbers("coat_affect_roughness");
    let coat_refraction = surface.call.numbers("coat_IOR");
    let w = surface.call.wiring();
    let rougher = w.multiply(rougher, coat);
    let rougher = w.multiply(rougher, coat_roughness);
    let roughness = w.mix(roughness, Numbers::one(1.0), rougher);
    let refraction = as_without_coat(w, refraction, coat, coat_refraction, transmission);
    surface.set(SpecularRoughness, roughness);
    surface.set(SpecularIor, refraction);
}

/// The index of refraction with which something shines below a coat as it does without one.
/// In OpenPBR light comes to it out of the coat, and hardly anything shines in a coat that
/// bends light as much as itself. Other definitions do not know that.
///
/// Light that goes through is bent by all layers together, so glass stays as it is.
pub fn as_without_coat(
    w: &mut crate::material::wiring::Wiring,
    refraction: Numbers,
    coat: Numbers,
    coat_refraction: Numbers,
    transmission: Numbers,
) -> Numbers {
    let above_air = w.scale(coat_refraction, Vec4::ONE, Vec4::NEG_ONE);
    let above_air = w.multiply(above_air, coat);
    let opaque = w.rest(transmission);
    let above_air = w.multiply(above_air, opaque);
    let around = w.scale(above_air, Vec4::ONE, Vec4::ONE);
    w.multiply(refraction, around)
}

fn glass(surface: &mut Surface) {
    surface.copy_length(TransmissionDepth, "transmission_depth");
    surface.copy_all(&[
        (TransmissionColor, "transmission_color"),
        (TransmissionScatter, "transmission_scatter"),
        (
            TransmissionScatterAnisotropy,
            "transmission_scatter_anisotropy",
        ),
    ]);
    let abbe_number = surface.call.numbers("transmission_dispersion");
    if !abbe_number.is(0.0) {
        let [none, all] = [0.0, 1.0].map(Numbers::one);
        let is_prism = surface.call.wiring().choose(abbe_number, none, all, none);
        surface.set(TransmissionDispersionScale, is_prism);
        surface.set(TransmissionDispersionAbbeNumber, abbe_number);
    }
    if !surface.call.numbers("transmission_extra_roughness").is(0.0) {
        surface.misses("Light that goes through it is as rough as its shine, and not rougher.");
    }
}

/// Which way the surface is brushed.
fn brush(surface: &mut Surface, coat: Numbers) {
    let mut is_brushed = surface.has(SpecularRoughnessAnisotropy, "specular_anisotropy");
    let mut rotation = "specular_rotation";
    if !coat.is(0.0) && surface.has(CoatRoughnessAnisotropy, "coat_anisotropy") {
        if !is_brushed {
            rotation = "coat_rotation";
        } else if surface.call.numbers(rotation) != surface.call.numbers("coat_rotation") {
            surface.misses("Its coat is brushed the same way as what is below it.");
        }
        is_brushed = true;
    }
    if is_brushed {
        // Whole turns.
        let [tangent, normal, turns] =
            ["tangent", "normal", rotation].map(|name| surface.call.numbers(name));
        let w = surface.call.wiring();
        let degrees = w.multiply(turns, Numbers::one(360.0));
        let tangent = if degrees.is(0.0) {
            tangent
        } else {
            rotate_3d(w, tangent, degrees, normal)
        };
        surface.set_direction(Tangent, tangent);
    }
}
