//! MaterialX's surface constructor. A single diffuse lobe at zero roughness is
//! Lambertian. A uniform emitter contributes its own radiance independently.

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
    let diffuse = match node.given("bsdf") {
        None => None,
        Some(Given::Link(link)) if link.output == "out" => {
            let Some(bsdf) = network.nodes.get(link.node) else {
                return false;
            };
            if bsdf.identifier != "ND_oren_nayar_diffuse_bsdf"
                || (bsdf.given("roughness").is_some() && !zero(bsdf.given("roughness")))
            {
                return false;
            }
            Some(link.node)
        }
        _ => return false,
    };
    let emission = match node.given("edf") {
        None => None,
        Some(Given::Link(link))
            if link.output == "out"
                && network
                    .nodes
                    .get(link.node)
                    .is_some_and(|n| n.identifier == "ND_uniform_edf") =>
        {
            Some(link.node)
        }
        _ => return false,
    };
    if diffuse.is_none() && emission.is_none() {
        return false;
    }
    surface.copy(GeometryOpacity, "opacity");
    surface.copy_thin_walled("thin_walled");
    surface.settings.specular_weight = 0.0;
    if let Some(id) = diffuse {
        let mut call = surface.call.walk.call(id);
        let weight = call.numbers("weight");
        let color = call.numbers("color");
        let normal = call.is_given("normal").then(|| call.numbers("normal"));
        surface.set(BaseWeight, weight);
        surface.set(BaseColor, color);
        if let Some(normal) = normal {
            surface.set_direction(Normal, normal);
        }
    } else {
        surface.settings.base_weight = 0.0;
    }
    if let Some(id) = emission {
        let color = surface.call.walk.call(id).numbers("color");
        surface.set(EmissionLuminance, Numbers::one(1.0));
        surface.set(EmissionColor, color);
    }
    true
}
