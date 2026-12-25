//! UsdPreviewSurface, the material that every program with USD knows.

use glam::Vec4;
use n3_render::Binary;
use n3_render::Setting::*;

use super::Surface;
use super::standard::as_without_coat;
use crate::material::nodes::PLACES;
use crate::material::steps::Act;
use crate::material::value::{Kind, Value};
use crate::material::wiring::{Numbers, Wiring};

pub fn read(surface: &mut Surface) {
    let [none, all] = [0.0, 1.0].map(Numbers::one);
    let one = |surface: &mut Surface, name, otherwise: f32| {
        surface
            .call
            .numbers_or(name, Kind::Float, Numbers::one(otherwise))
    };
    let color = |surface: &mut Surface, name, otherwise: f32| {
        surface
            .call
            .numbers_or(name, Kind::Color3, Numbers::new(&[otherwise; 3]))
    };
    let albedo = color(surface, "diffuseColor", 0.18);
    surface.set(BaseColor, albedo);
    let roughness = one(surface, "roughness", 0.5);
    surface.set(SpecularRoughness, roughness);
    let refraction = one(surface, "ior", 1.5);

    // One coat of varnish that bends light as much as what is below it.
    let coat = one(surface, "clearcoat", 0.0);
    surface.set(CoatWeight, coat);
    if !coat.is(0.0) {
        let roughness = one(surface, "clearcoatRoughness", 0.01);
        surface.set(CoatRoughness, roughness);
        surface.set(CoatIor, refraction);
        surface.set(CoatDarkening, none);
    }

    let has_own_shine = !one(surface, "useSpecularWorkflow", 0.0).is(0.0);
    let (metallic, shine) = if has_own_shine {
        // How much light the surface reflects head-on, for each color.
        let color = color(surface, "specularColor", 0.0);
        (none, Some(color))
    } else {
        (one(surface, "metallic", 0.0), None)
    };
    surface.set(BaseMetalness, metallic);
    let below = shine.map_or(refraction, |_| Numbers::one(USUAL_REFRACTION));
    let below = as_without_coat(surface.call.wiring(), below, coat, refraction, none);
    surface.set(SpecularIor, below);
    if let Some(color) = shine {
        let w = surface.call.wiring();
        let [red, green, blue] = [0, 1, 2].map(|i| w.pick(color, &[i]));
        let most = w.binary(Binary::Maximum, red, green);
        let most = w.binary(Binary::Maximum, most, blue);
        let tint = w.divide(color, most);
        let weight = w.scale(most, Vec4::splat(1.0 / USUAL_SHINE), Vec4::ZERO);
        surface.set(SpecularColor, tint);
        surface.set(SpecularWeight, weight);
    } else if !metallic.is(0.0) {
        let tint = edge_of_metal(surface.call.wiring(), albedo, metallic);
        surface.set(SpecularColor, tint);
    } else if refraction.is(1.0) {
        // Nothing shines that bends light like air, except metal.
        surface.set(SpecularWeight, none);
    }

    let glow = color(surface, "emissiveColor", 0.0);
    if !glow.is(0.0) {
        surface.set(EmissionLuminance, all);
        surface.set(EmissionColor, glow);
    }
    let is_dull = shine.map_or(refraction.is(1.0), |color| color.is(0.0));
    let is_matte = is_dull && metallic.is(0.0) && coat.is(0.0) && glow.is(0.0);
    opacity(surface, !is_matte);
    normal(surface, coat);
}

/// Most plastics and glasses have this index of refraction, and reflect this share of the
/// light that comes head-on.
const USUAL_REFRACTION: f32 = 1.5;
const USUAL_SHINE: f32 = 0.04;

/// USD's metal reflects as much at its edge as in its middle. OpenPBR's gets white there, and
/// the color of its shine only says how much of that is left at 82 degrees.
///
/// This color makes the metal as bright as a whole as it has to be: averaged over all
/// directions, the white edge adds a 21st of what the middle lacks, and as much is taken away
/// at 82 degrees and around.
fn edge_of_metal(w: &mut Wiring, albedo: Numbers, metallic: Numbers) -> Numbers {
    let [left, usual] = [(0.8773, 0.1227), (0.5373, 0.4627)]
        .map(|(by, plus)| w.scale(albedo, Vec4::splat(by), Vec4::splat(plus)));
    let tint = w.divide(left, usual);
    w.mix(Numbers::new(&[1.0; 3]), tint, metallic)
}

fn opacity(surface: &mut Surface, shines_or_glows: bool) {
    let mut number = |name, otherwise| {
        surface
            .call
            .numbers_or(name, Kind::Float, Numbers::one(otherwise))
    };
    let (opacity, threshold) = (number("opacity", 1.0), number("opacityThreshold", 0.0));
    if threshold
        .as_number()
        .is_none_or(|threshold| threshold > 0.0)
    {
        // It is there, or it is not.
        let [none, all] = [0.0, 1.0].map(Numbers::one);
        let is_there = surface.call.wiring().choose(threshold, opacity, none, all);
        surface.set(GeometryOpacity, is_there);
        return;
    }
    surface.set(GeometryOpacity, opacity);
    let fades_whole = match surface.call.given("opacityMode", Kind::Integer) {
        Some(Value::Text(mode)) => &*mode == "presence",
        Some(Value::Numbers(mode)) => mode.is(1.0),
        _ => false,
    };
    if shines_or_glows && !fades_whole && !opacity.is(1.0) {
        surface
            .misses("Where it is see-through its shine and its glow fade as well. USD keeps them.");
    }
}

/// Already from -1 to 1, relative to the surface.
fn normal(surface: &mut Surface, coat: Numbers) {
    let upright = Numbers::new(&[0.0, 0.0, 1.0]);
    let way = surface.call.numbers_or("normal", Kind::Vector3, upright);
    if way == upright {
        return;
    }
    let w = surface.call.wiring();
    let places = w.places_behind(way).unwrap_or(PLACES.into());
    let tangent = w.read(Act::Tangent(places), &[], 4);
    let bent = w.read(Act::Bend, &[way, tangent], 3);
    surface.set(Normal, bent);
    if !coat.is(0.0) {
        surface.set(CoatNormal, bent);
    }
}
