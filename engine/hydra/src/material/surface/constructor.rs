//! MaterialX's surface constructor. Emission and cutout opacity are
//! independent of the scattering model.

mod layers;

use n3_render::Setting::*;

use super::Surface;
use crate::material::network::{Given, Network};
use crate::material::wiring::Numbers;

fn zero(input: Option<&Given>) -> bool {
    matches!(input, Some(Given::Numbers(v)) if v.as_slice() == [0.0])
}

/// If a visible lobe needs a different model, decline the whole network so
/// that the next render context can still supply the material.
pub(super) fn read(surface: &mut Surface, network: &Network, root: usize) -> bool {
    let node = &network.nodes[root];
    if node.identifier != "ND_surface" {
        return false;
    }
    // Cutout opacity applies to both scattering and emission. A literal zero
    // is a hole even when an unevaluated branch uses an unsupported shader.
    if zero(node.given("opacity")) {
        surface.settings.geometry_opacity = 0.0;
        return true;
    }
    let scattering = match node.given("bsdf") {
        None => None,
        Some(Given::Link(link)) if link.output == "out" => Some(link.node),
        _ => return false,
    };
    let emission = match node.given("edf") {
        None => None,
        Some(Given::Link(link)) if link.output == "out" => Some(link.node),
        _ => return false,
    };
    if scattering.is_none() && emission.is_none() {
        return false;
    }
    surface.copy(GeometryOpacity, "opacity");
    surface.copy_thin_walled("thin_walled");
    surface.settings.specular_weight = 0.0;
    if let Some(id) = scattering {
        let Some(bsdf) = network.nodes.get(id) else {
            return false;
        };
        match bsdf.identifier.as_str() {
            "ND_chiang_hair_bsdf" => hair(surface, id),
            "ND_oren_nayar_diffuse_bsdf"
                if bsdf.given("roughness").is_none() || zero(bsdf.given("roughness")) =>
            {
                diffuse(surface, id)
            }
            _ => {
                if !layers::read(surface, network, id) {
                    return false;
                }
            }
        }
    } else {
        surface.settings.base_weight = 0.0;
    }
    if let Some(id) = emission {
        let Some(edf) = network.nodes.get(id) else {
            return false;
        };
        let (source, factor) = match edf.identifier.as_str() {
            "ND_uniform_edf" => (id, Numbers::one(1.0)),
            "ND_multiply_edfF" => {
                let Some(Given::Link(source)) = edf.given("in1") else {
                    return false;
                };
                if source.output != "out"
                    || !network
                        .nodes
                        .get(source.node)
                        .is_some_and(|node| node.identifier == "ND_uniform_edf")
                {
                    return false;
                }
                (source.node, surface.call.walk.call(id).numbers("in2"))
            }
            _ => return false,
        };
        let color = surface.call.walk.call(source).numbers("color");
        let color = surface.call.wiring().multiply(color, factor);
        surface.set(EmissionLuminance, Numbers::one(1.0));
        surface.set(EmissionColor, color);
    }
    true
}

fn diffuse(surface: &mut Surface, id: usize) {
    let mut call = surface.call.walk.call(id);
    let weight = call.numbers("weight");
    let color = call.numbers("color");
    let normal = call.is_given("normal").then(|| call.numbers("normal"));
    surface.set(BaseWeight, weight);
    surface.set(BaseColor, color);
    if let Some(normal) = normal {
        surface.set_direction(Normal, normal);
    }
}

// Extinction is per fiber radius, independent of the file's units. Without
// overrides the renderer gets both axes from the actual hit on the curve.
fn hair(surface: &mut Surface, id: usize) {
    surface.settings.geometry_thin_walled = true;
    for (setting, name) in [
        (HairAbsorption, "absorption_coefficient"),
        (HairTintR, "tint_R"),
        (HairTintTt, "tint_TT"),
        (HairTintTrt, "tint_TRT"),
        (HairRoughnessR, "roughness_R"),
        (HairRoughnessTt, "roughness_TT"),
        (HairRoughnessTrt, "roughness_TRT"),
        (HairIor, "ior"),
        (HairCuticleAngle, "cuticle_angle"),
    ] {
        let mut call = surface.call.walk.call(id);
        if setting == HairAbsorption || call.is_given(name) {
            let value = call.numbers(name);
            surface.set(setting, value);
        }
    }
    for (setting, name) in [(Normal, "normal"), (Tangent, "curve_direction")] {
        let mut call = surface.call.walk.call(id);
        if call.is_given(name) {
            let direction = call.numbers(name);
            surface.set_direction(setting, direction);
        }
    }
}
