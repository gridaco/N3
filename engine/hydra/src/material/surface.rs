//! Turns the surface of a material into renderer settings and networks.

mod constructor;
mod open_pbr;
mod preview;
mod standard;
#[cfg(test)]
mod tests;
mod unlit;

use std::collections::BTreeSet;
use std::sync::Arc;

use glam::Vec4;
use n3_render::{OpenPbr, Setting};

use super::library::Library;
use super::network::Network;
use super::pictures::Pictures;
use super::steps::{Act, Step, Wire};
use super::value::Kind;
use super::walk::{Axes, Call, Walk};
use super::wiring::Numbers;

/// How a surface looks.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Look {
    /// The USD shader that supplied this surface, after trying the networks in order.
    pub shader: Arc<str>,
    pub settings: OpenPbr,
    /// These work out what some of the settings are at each place on the surface.
    pub steps: Vec<Step>,
    /// Which settings those are, and the step that has each of them.
    pub made: Vec<(Setting, Wire)>,
    /// It is a drawing: who looks at it, also in a mirror or through glass, sees its light, but
    /// that lights nothing else.
    pub is_unlit: bool,
}

/// What a look asks of the things that have it.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Wants {
    /// The names of values.
    pub values: BTreeSet<Arc<str>>,
    /// Those of them that say where pictures and patterns are. They have two numbers.
    pub places: BTreeSet<Arc<str>>,
    /// The names of places on pictures that tangents are needed for.
    pub tangents: BTreeSet<Arc<str>>,
    /// A subsurface walk must be able to find the outside of the same piece.
    pub needs_closed_surface: bool,
    /// To light nothing, like [`Look::is_unlit`].
    pub is_unlit: bool,
}

impl Look {
    pub fn wants(&self) -> Wants {
        // A network can enable subsurface scattering on just one patch.
        let positive = |value, setting| value > 0. || self.made.iter().any(|(s, _)| *s == setting);
        let mut wants = Wants {
            is_unlit: self.is_unlit,
            needs_closed_surface: !self.settings.geometry_thin_walled
                && positive(self.settings.subsurface_weight, Setting::SubsurfaceWeight)
                && positive(self.settings.subsurface_radius, Setting::SubsurfaceRadius)
                && positive(
                    self.settings.subsurface_radius_scale.max_element(),
                    Setting::SubsurfaceRadiusScale,
                ),
            ..Default::default()
        };
        for step in &self.steps {
            match &step.act {
                Act::Named { name, count, .. } => {
                    wants.values.insert(name.clone());
                    if *count == 2 {
                        wants.places.insert(name.clone());
                    }
                }
                Act::Tangent(places) => {
                    wants.tangents.insert(places.clone());
                }
                _ => {}
            }
        }
        wants
    }

    /// The same for a copy that brings some of the values that its shape does not have.
    pub fn with(&self, brought: &[(Arc<str>, Vec4)]) -> Self {
        let mut look = self.clone();
        for step in &mut look.steps {
            if let Act::Named {
                name, otherwise, ..
            } = &mut step.act
                && let Some((_, value)) = brought.iter().find(|(known, _)| known == name)
            {
                *otherwise = *value;
            }
        }
        look
    }

    /// Without what changes along the surface, for when that is too much for the renderer.
    pub fn without_steps(&self) -> Self {
        Self {
            shader: self.shader.clone(),
            settings: self.settings,
            is_unlit: self.is_unlit,
            ..Default::default()
        }
    }
}

/// What is known of the file that a material comes from.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Surroundings {
    pub axes: Axes,
    /// How long one unit of the file is, in meters.
    pub meters: f32,
}

/// Reads what a material looks like, and lists in plain sentences what cannot be shown. There
/// is no look when the material has no surface that is known.
pub fn look(
    network: &Network,
    library: &Library,
    pictures: &mut dyn Pictures,
    surroundings: &Surroundings,
) -> (Option<Look>, Vec<String>) {
    let mut walk = Walk::new(network, library, pictures, surroundings.axes);
    let Some(link) = &network.surface else {
        return (None, vec!["It has no surface.".into()]);
    };
    let mut surface = Surface {
        call: walk.call(link.node),
        settings: OpenPbr::default(),
        made: Vec::new(),
        is_unlit: false,
        meters: surroundings.meters,
    };
    match surface.call.node() {
        "UsdPreviewSurface" => preview::read(&mut surface),
        "open_pbr_surface" => open_pbr::read(&mut surface),
        "standard_surface" => standard::read(&mut surface),
        "surface_unlit" => unlit::read(&mut surface),
        "surface" if constructor::read(&mut surface, network, link.node) => {}
        _ => {
            let node = &network.nodes[link.node];
            let inputs: Vec<_> = ["bsdf", "edf"]
                .into_iter()
                .filter_map(|name| {
                    let super::network::Given::Link(link) = node.given(name)? else {
                        return None;
                    };
                    Some(format!("`{}`", network.nodes.get(link.node)?.identifier))
                })
                .collect();
            let what = if node.identifier == "ND_surface" && !inputs.is_empty() {
                surface.call.complaint(&format!(
                    "cannot show this arrangement of {}.",
                    inputs.join(" and ")
                ))
            } else {
                surface
                    .call
                    .complaint("is not a surface that can be shown.")
            };
            return (None, vec![what]);
        }
    }
    let Surface {
        settings,
        made,
        is_unlit,
        ..
    } = surface;
    report_the_rest(&mut walk, network);

    let wires: Vec<Wire> = made
        .iter()
        .map(|(_, numbers)| walk.wiring.wire(*numbers))
        .collect();
    let (steps, wires) = walk.wiring.finish(&wires);
    let made = made
        .iter()
        .map(|(setting, _)| *setting)
        .zip(wires)
        .collect();
    let look = Look {
        shader: network.nodes[link.node].identifier.as_str().into(),
        settings,
        steps,
        made,
        is_unlit,
    };
    (Some(look), walk.missing)
}

/// Lists what a material has besides its surface.
fn report_the_rest(walk: &mut Walk, network: &Network) {
    if let Some(link) = &network.displacement {
        let mut call = walk.call(link.node);
        // Many files connect it without giving it any height. Of other nodes, nobody knows how
        // high they are.
        let height = match call.node() {
            "displacement" => call.numbers("displacement"),
            "UsdPreviewSurface" => call.numbers_or("displacement", Kind::Float, Numbers::one(0.0)),
            _ => Numbers::one(1.0),
        };
        if !height.is(0.0) {
            walk.misses("Its bumps that move the surface itself are left out.");
        }
    }
    if network.volume.is_some() {
        walk.misses("What fills the inside of its shapes, such as fog, is left out.");
    }
}

/// A surface that is being read.
struct Surface<'c, 'a> {
    call: Call<'c, 'c, 'a>,
    settings: OpenPbr,
    made: Vec<(Setting, Numbers)>,
    is_unlit: bool,
    meters: f32,
}

impl Surface<'_, '_> {
    /// Gives a setting its value: at once if it is known, or with steps that work it out.
    fn set(&mut self, setting: Setting, value: Numbers) {
        let known = value.as_known();
        if !known.is_some_and(|known| put(&mut self.settings, setting, known)) {
            self.made.push((setting, value));
        }
    }

    /// Takes over what the file has under a name.
    fn copy(&mut self, setting: Setting, name: &str) {
        let value = self.call.numbers(name);
        self.set(setting, value);
    }

    fn copy_all(&mut self, pairs: &[(Setting, &str)]) {
        for (setting, name) in pairs {
            self.copy(*setting, name);
        }
    }

    /// Takes over how much there is of something. If there is nothing of it nowhere, what
    /// else the file says about it does not matter.
    fn has(&mut self, setting: Setting, name: &str) -> bool {
        let amount = self.call.numbers(name);
        self.set(setting, amount);
        !amount.is(0.0)
    }

    /// Takes over a length, which files have in their own unit.
    fn copy_length(&mut self, setting: Setting, name: &str) {
        let length = self.call.numbers(name);
        let meters = Numbers::one(self.meters);
        let length = self.call.wiring().multiply(length, meters);
        self.set(setting, length);
    }

    /// Takes over a direction in the file's world, if the file has it.
    fn copy_direction(&mut self, setting: Setting, name: &str) {
        if self.call.is_given(name) {
            let direction = self.call.numbers(name);
            self.set_direction(setting, direction);
        }
    }

    fn set_direction(&mut self, setting: Setting, direction: Numbers) {
        let back = self.call.walk.axes.direction_back;
        let direction = self.call.wiring().transform(direction, back);
        self.set(setting, direction);
    }

    /// Whether there is an inside, which cannot change from place to place.
    fn copy_thin_walled(&mut self, name: &str) {
        let value = self.call.numbers(name);
        match value.as_number() {
            Some(number) => self.settings.geometry_thin_walled = number != 0.0,
            None => self.misses(&format!(
                "Its `{name}` changes from place to place, which is left out."
            )),
        }
    }

    fn misses(&mut self, what: &str) {
        self.call.walk.misses(what);
    }
}

/// Whether there is a setting for this. Directions always need steps.
fn put(settings: &mut OpenPbr, setting: Setting, value: glam::Vec4) -> bool {
    let (color, number) = (value.truncate(), value.x);
    match setting {
        Setting::BaseColor => settings.base_color = color,
        Setting::BaseWeight => settings.base_weight = number,
        Setting::SpecularColor => settings.specular_color = color,
        Setting::SpecularWeight => settings.specular_weight = number,
        Setting::CoatColor => settings.coat_color = color,
        Setting::CoatWeight => settings.coat_weight = number,
        Setting::FuzzColor => settings.fuzz_color = color,
        Setting::FuzzWeight => settings.fuzz_weight = number,
        Setting::TransmissionColor => settings.transmission_color = color,
        Setting::TransmissionWeight => settings.transmission_weight = number,
        Setting::TransmissionScatter => settings.transmission_scatter = color,
        Setting::TransmissionDepth => settings.transmission_depth = number,
        Setting::SubsurfaceColor => settings.subsurface_color = color,
        Setting::SubsurfaceWeight => settings.subsurface_weight = number,
        Setting::SubsurfaceRadiusScale => settings.subsurface_radius_scale = color,
        Setting::SubsurfaceRadius => settings.subsurface_radius = number,
        Setting::EmissionColor => settings.emission_color = color,
        Setting::EmissionLuminance => settings.emission_luminance = number,
        Setting::BaseDiffuseRoughness => settings.base_diffuse_roughness = number,
        Setting::BaseMetalness => settings.base_metalness = number,
        Setting::SpecularRoughness => settings.specular_roughness = number,
        Setting::SpecularRoughnessAnisotropy => settings.specular_roughness_anisotropy = number,
        Setting::SpecularIor => settings.specular_ior = number,
        Setting::CoatRoughness => settings.coat_roughness = number,
        Setting::CoatRoughnessAnisotropy => settings.coat_roughness_anisotropy = number,
        Setting::CoatIor => settings.coat_ior = number,
        Setting::CoatDarkening => settings.coat_darkening = number,
        Setting::FuzzRoughness => settings.fuzz_roughness = number,
        Setting::SubsurfaceScatterAnisotropy => settings.subsurface_scatter_anisotropy = number,
        Setting::TransmissionScatterAnisotropy => settings.transmission_scatter_anisotropy = number,
        Setting::TransmissionDispersionScale => settings.transmission_dispersion_scale = number,
        Setting::TransmissionDispersionAbbeNumber => {
            settings.transmission_dispersion_abbe_number = number
        }
        Setting::ThinFilmWeight => settings.thin_film_weight = number,
        Setting::ThinFilmThickness => settings.thin_film_thickness = number,
        Setting::ThinFilmIor => settings.thin_film_ior = number,
        Setting::GeometryOpacity => settings.geometry_opacity = number,
        Setting::Normal
        | Setting::CoatNormal
        | Setting::Tangent
        | Setting::HairAbsorption
        | Setting::HairTintR
        | Setting::HairTintTt
        | Setting::HairTintTrt
        | Setting::HairRoughnessR
        | Setting::HairRoughnessTt
        | Setting::HairRoughnessTrt
        | Setting::HairIor
        | Setting::HairCuticleAngle
        | Setting::ScatteringWeight
        | Setting::DiffuseReflection
        | Setting::DiffuseTransmission => return false,
    }
    true
}
