//! A diffuse or subsurface base, a dielectric reflection over it, and
//! independent diffuse transmission. A mix scales both branches. An add
//! leaves both at full strength. Match inputs and links, never node names.

use n3_render::{Setting::*, Unary};

use super::{Given, Network, Numbers, Surface, diffuse, zero};
use crate::material::network::Node;

#[derive(Clone, Copy)]
struct Part<'a> {
    id: usize,
    node: &'a Node,
}

impl<'a> Part<'a> {
    fn at(net: &'a Network, id: usize) -> Option<Self> {
        Some(Self {
            id,
            node: net.nodes.get(id)?,
        })
    }

    fn kind(self) -> &'a str {
        &self.node.identifier
    }

    fn child(self, net: &'a Network, name: &str) -> Option<Self> {
        let Given::Link(link) = self.node.given(name)? else {
            return None;
        };
        if link.output != "out" {
            return None;
        }
        Self::at(net, link.node)
    }

    fn number(self, surface: &mut Surface, name: &str) -> Numbers {
        surface.call.walk.call(self.id).numbers(name)
    }

    fn zero_or_absent(self, name: &str) -> bool {
        self.node.given(name).is_none() || zero(self.node.given(name))
    }

    fn is_matte(self) -> bool {
        self.kind() == "ND_oren_nayar_diffuse_bsdf" && self.zero_or_absent("roughness")
    }

    fn color(self, surface: &mut Surface, amount: Numbers) -> Numbers {
        let color = self.number(surface, "color");
        let weight = self.number(surface, "weight");
        let w = surface.call.wiring();
        let scale = w.multiply(amount, weight);
        w.multiply(scale, color)
    }

    // Strip identities, including lobes whose contribution is provably
    // zero. At most one visit per node on an acyclic path.
    fn active(mut self, net: &'a Network) -> Option<Self> {
        for _ in 0..net.nodes.len() {
            let port = match self.kind() {
                "ND_mix_bsdf" if self.zero_or_absent("mix") => "bg",
                "ND_mix_bsdf" if matches!(self.node.given("mix"),Some(Given::Numbers(v)) if v==&[1.]) => {
                    "fg"
                }
                "ND_multiply_bsdfC" if matches!(self.node.given("in2"),Some(Given::Numbers(v)) if v==&[1.;3]) => {
                    "in1"
                }
                "ND_layer_bsdf" => {
                    if self.node.given("top").is_some() {
                        let top = self.child(net, "top")?;
                        if !matches!(top.kind(), "ND_dielectric_bsdf" | "ND_sheen_bsdf")
                            || !zero(top.node.given("weight"))
                        {
                            return Some(self);
                        }
                    }
                    "base"
                }
                _ => return Some(self),
            };
            self = self.child(net, port)?;
        }
        None
    }
}

pub(super) fn read(surface: &mut Surface, net: &Network, id: usize) -> bool {
    layers(surface, net, id).is_some()
}

fn layers(surface: &mut Surface, net: &Network, id: usize) -> Option<()> {
    let root = Part::at(net, id)?.active(net)?;
    let one = Numbers::one(1.);
    let (mut stack, back, front, through) = match root.kind() {
        "ND_translucent_bsdf" => {
            let color = root.color(surface, one);
            surface.set(DiffuseTransmission, color);
            surface.set(ScatteringWeight, Numbers::one(0.));
            if root.node.given("normal").is_some() {
                let normal = root.number(surface, "normal");
                surface.set_direction(Normal, normal);
            }
            return Some(());
        }
        "ND_mix_bsdf" => {
            let amount = root.number(surface, "mix");
            let rest = surface.call.wiring().rest(amount);
            let bg = root.child(net, "bg")?.active(net)?;
            let fg = root.child(net, "fg")?.active(net)?;
            match fg.kind() {
                "ND_translucent_bsdf" => (bg, Some(fg), rest, amount),
                "ND_add_bsdf" if bg.is_matte() && bg.node.given("normal").is_none() => {
                    // Even a node called "Transparent" may be a white diffuse
                    // BSDF. The coverage is the surface's separate opacity.
                    let color = bg.color(surface, rest);
                    surface.set(DiffuseReflection, color);
                    let (base, back) = sum(net, fg)?;
                    (base, Some(back), amount, amount)
                }
                _ => return None,
            }
        }
        "ND_add_bsdf" => {
            let (base, back) = sum(net, root)?;
            (base, Some(back), one, one)
        }
        _ => (root, None, one, one),
    };
    if stack.kind() == "ND_layer_bsdf" {
        let shine = stack.child(net, "top")?;
        stack = stack.child(net, "base")?.active(net)?;
        if shine.node.given("normal") != stack.node.given("normal") {
            return None;
        }
        dielectric(surface, net, shine)?;
    }
    if stack.is_matte() {
        diffuse(surface, stack.id);
    } else if stack.kind() == "ND_subsurface_bsdf" && !surface.settings.geometry_thin_walled {
        let weight = stack.number(surface, "weight");
        let color = stack.number(surface, "color");
        let color = surface.call.wiring().multiply(color, weight);
        let radius = stack.number(surface, "radius");
        let anisotropy = stack.number(surface, "anisotropy");
        surface.set(SubsurfaceWeight, one);
        surface.set(SubsurfaceColor, color);
        surface.set(SubsurfaceRadius, Numbers::one(surface.meters));
        surface.set(SubsurfaceRadiusScale, radius);
        surface.set(SubsurfaceScatterAnisotropy, anisotropy);
        if stack.node.given("normal").is_some() {
            let normal = stack.number(surface, "normal");
            surface.set_direction(Normal, normal);
        }
    } else {
        return None;
    }
    if let Some(back) = back {
        if back.node.given("normal") != stack.node.given("normal") {
            return None;
        }
        let color = back.color(surface, through);
        surface.set(DiffuseTransmission, color);
        if !front.is(1.) {
            surface.set(ScatteringWeight, front);
        }
    }
    Some(())
}

fn sum<'a>(net: &'a Network, root: Part<'a>) -> Option<(Part<'a>, Part<'a>)> {
    let first = root.child(net, "in1")?.active(net)?;
    let second = root.child(net, "in2")?.active(net)?;
    match (first.kind(), second.kind()) {
        (_, "ND_translucent_bsdf") => Some((first, second)),
        ("ND_translucent_bsdf", _) => Some((second, first)),
        _ => None,
    }
}

// For isotropic GGX MaterialX's roughness_anisotropy squares the scalar
// roughness. OpenPBR takes the scalar and does the squaring itself.
fn dielectric(surface: &mut Surface, net: &Network, shine: Part) -> Option<()> {
    let is = |name: &str, default: &str| match shine.node.given(name) {
        None => true,
        Some(Given::Text(text)) => text.as_ref() == default,
        _ => false,
    };
    if shine.kind() != "ND_dielectric_bsdf"
        || !is("scatter_mode", "R")
        || !is("distribution", "ggx")
        || !shine.zero_or_absent("thinfilm_thickness")
        || !shine.zero_or_absent("retroreflective")
    {
        return None;
    }
    let roughness = if let Some(pair) = shine.child(net, "roughness") {
        if pair.kind() != "ND_roughness_anisotropy" || !pair.zero_or_absent("anisotropy") {
            return None;
        }
        pair.number(surface, "roughness")
    } else {
        let pair = shine.number(surface, "roughness");
        let known = pair.as_known()?;
        if known.x != known.y {
            return None;
        }
        surface
            .call
            .wiring()
            .unary(Unary::SquareRoot, Numbers::one(known.x))
    };
    surface.set(SpecularRoughness, roughness);
    for (key, name) in [
        (SpecularWeight, "weight"),
        (SpecularIor, "ior"),
        (SpecularColor, "tint"),
    ] {
        let value = shine.number(surface, name);
        surface.set(key, value);
    }
    Some(())
}
