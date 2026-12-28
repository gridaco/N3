use glam::{Vec3, Vec4};

use super::TextureId;
use super::network::{Beyond, Binary, Network, Setting, Step, Wire};
use crate::SceneError;
use crate::range::all_fit;

/// How a surface takes light in and gives it back.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Material {
    pub settings: OpenPbr,
    /// Works out what some of the settings are at each place on the surface. The others stay
    /// as `settings` says.
    pub network: Network,
}

impl Material {
    /// Sends this share of the light back, evenly in all directions.
    pub fn matte(color: Vec3) -> Self {
        Self {
            settings: OpenPbr {
                base_color: color,
                specular_weight: 0.0,
                ..Default::default()
            },
            network: Network::default(),
        }
    }

    /// Round fibers with Chiang scattering. `absorption` is the RGB extinction
    /// over one radius. For example, [`Vec3::ZERO`] gives white hair. The curve
    /// direction goes from root to tip. [`Setting::Tangent`] can override it.
    ///
    /// The other `Hair` settings select the tints, roughness, refractive index
    /// and cuticle tilt. Only opacity, emission and directions are shared with
    /// [`OpenPbr`]. Light crossing the fiber is accounted for at a single hit.
    pub fn hair(absorption: Vec3) -> Self {
        let mut material = Self::matte(Vec3::ONE);
        material.settings.geometry_thin_walled = true;
        let value = material.network.add(Step::color(absorption));
        material.network.set(Setting::HairAbsorption, value);
        material
    }

    /// Shows its own color and nothing else, however bright or dark it is around it: what falls on
    /// it goes nowhere, and it gives off so many nits of red, green and blue. For drawings, titles
    /// and screens. A [`Network`] can take [the color](Setting::EmissionColor) from a texture.
    ///
    /// It lights what is around it, like everything that glows. [`Role`](crate::Role) shows how to
    /// keep it from that.
    pub fn unlit(color: Vec3) -> Self {
        Self {
            settings: OpenPbr {
                base_weight: 0.0,
                specular_weight: 0.0,
                emission_luminance: 1.0,
                emission_color: color,
                ..Default::default()
            },
            network: Network::default(),
        }
    }

    /// Shows a drawing from a texture as it is, like [`Self::unlit`], and lets everything shine
    /// through where it has little or no alpha. White is one nit bright, and
    /// [`OpenPbr::emission_luminance`] can make it more.
    ///
    /// The shape has to say under the name `places` where its corners are on the texture: two
    /// numbers for each, with (0, 0) for the lower left corner and (1, 1) for the upper right one.
    ///
    /// The colors in the texture have to be premultiplied with alpha. This divides by alpha only
    /// after it has blended the pixels, so what is next to nothing does not get dark edges. Where
    /// alpha is zero there is nothing, whatever the color says. So light that a 2D program has added
    /// without covering anything needs an object of its own.
    ///
    /// ```no_run
    /// # use n3_render::{Encoding, Error, Material, Scene, wgpu};
    /// # fn show(scene: &mut Scene, title: &wgpu::Texture) -> Result<(), Error> {
    /// // A title that a 2D program has drawn on the same device.
    /// let title = scene.add_texture_of(title)?;
    /// let material = scene.add_material(Material::artwork(title, "st", Encoding::Srgb))?;
    /// # Ok(())
    /// # }
    /// ```
    pub fn artwork(texture: TextureId, places: &str, encoding: Encoding) -> Self {
        let mut material = Self::unlit(Vec3::ONE);
        let network = &mut material.network;
        let place = network.add(Step::Named {
            name: places.into(),
            otherwise: Vec4::ZERO,
        });
        let drawn = network.add(Step::Texture {
            texture,
            place,
            beyond: [Beyond::Clamp; 2],
            otherwise: Vec4::ZERO,
        });
        let alpha = network.add(Step::Pick(drawn, [3; 4]));
        let mut color = network.add(Step::Binary(Binary::Divide, drawn, alpha));
        if encoding == Encoding::Srgb {
            color = decoded(network, color);
        }
        network.set(Setting::EmissionColor, color);
        network.set(Setting::GeometryOpacity, alpha);
        material
    }

    /// Matte, in the color that the shape has under this name, or white.
    #[cfg(test)]
    pub(crate) fn of_shape(name: &str) -> Self {
        let mut material = Self::matte(Vec3::ONE);
        let color = material.network.add(Step::Named {
            name: name.into(),
            otherwise: Vec4::ONE,
        });
        material.network.set(Setting::BaseColor, color);
        material
    }

    /// Whether rays may go through it as if it was not there.
    pub(super) fn has_holes(&self) -> bool {
        self.settings.geometry_opacity < 1.0 || self.network.sets(Setting::GeometryOpacity)
    }

    /// How light may get to the other side of the surface.
    pub(super) fn way_through(&self) -> WayThrough {
        let settings = &self.settings;
        let lets_in = |weight: f32, setting| weight > 0.0 || self.network.sets(setting);
        if settings.geometry_thin_walled {
            WayThrough::Sheet
        } else if lets_in(settings.transmission_weight, Setting::TransmissionWeight)
            || self.has_skin()
        {
            WayThrough::Body
        } else if self.network.sets(Setting::DiffuseTransmission)
            || self.network.sets(Setting::HairAbsorption)
        {
            WayThrough::Sheet
        } else {
            WayThrough::Closed
        }
    }

    /// Whether some light may change on its way through what is below the surface.
    pub(super) fn has_inside(&self) -> bool {
        let settings = &self.settings;
        let sets = |setting| self.network.sets(setting);
        let is_more = |most: f32, setting| most > 0.0 || sets(setting);
        let gets_in = is_more(settings.transmission_weight, Setting::TransmissionWeight)
            && !settings.geometry_thin_walled;
        // Without a depth, the color is that of the surface.
        let is_deep = is_more(settings.transmission_depth, Setting::TransmissionDepth);
        let has_color = settings.transmission_color.min_element() < 1.0
            || sets(Setting::TransmissionColor)
            || is_more(
                settings.transmission_scatter.max_element(),
                Setting::TransmissionScatter,
            );
        gets_in && is_deep && has_color
    }

    /// Whether light may also turn in there.
    pub(super) fn is_cloudy(&self) -> bool {
        let scatters = self.settings.transmission_scatter.max_element() > 0.0
            || self.network.sets(Setting::TransmissionScatter);
        self.has_inside() && scatters
    }

    /// Whether light may go below its skin and come out again at another place.
    pub(super) fn has_skin(&self) -> bool {
        let settings = &self.settings;
        let is_more = |most: f32, setting| most > 0.0 || self.network.sets(setting);
        is_more(settings.subsurface_weight, Setting::SubsurfaceWeight)
            && is_more(settings.subsurface_radius, Setting::SubsurfaceRadius)
            && is_more(
                settings.subsurface_radius_scale.max_element(),
                Setting::SubsurfaceRadiusScale,
            )
            && !settings.geometry_thin_walled
    }

    /// Its kind, if some of its surface may give off light by itself.
    pub(super) fn glow_kind(&self) -> Option<Kind> {
        let OpenPbr {
            emission_luminance: luminance,
            emission_color: color,
            geometry_opacity: opacity,
            ..
        } = self.settings;
        let is_more = |most: f32, setting| most > 0.0 || self.network.sets(setting);
        let glows = is_more(luminance, Setting::EmissionLuminance)
            && is_more(color.max_element(), Setting::EmissionColor)
            && is_more(opacity, Setting::GeometryOpacity);
        glows.then(|| Kind::of(self))
    }

    /// About how bright it glows, as the mean of its colors. `None`: nobody knows.
    pub(super) fn brightness(&self) -> Option<f64> {
        let sets = |setting| self.network.sets(setting);
        if sets(Setting::EmissionLuminance) {
            return None;
        }
        let OpenPbr {
            emission_luminance: luminance,
            emission_color: color,
            geometry_opacity: opacity,
            ..
        } = self.settings;
        let color = if sets(Setting::EmissionColor) {
            // Most pictures are neither black nor white.
            0.5
        } else {
            color.max(Vec3::ZERO).as_dvec3().element_sum() / 3.0
        };
        let there = if sets(Setting::GeometryOpacity) {
            1.0
        } else {
            opacity.min(1.0)
        };
        Some(f64::from(luminance) * color * f64::from(there))
    }

    pub(super) fn check(&self) -> Result<(), SceneError> {
        let numbers = self.settings.numbers();
        if !all_fit(numbers.map(f64::from)) {
            let what = "the settings of the material".into();
            return Err(SceneError::NotFinite { what });
        }
        self.network.check()
    }
}

/// How light gets to the other side of a surface. The numbers are those in `roles.wgsl`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u32)]
pub(super) enum WayThrough {
    /// Not at all.
    Closed,
    /// Into a body, like glass, a drink or skin.
    Body,
    /// Through a sheet, like a pane or a leaf. Behind it, light is outside again.
    Sheet,
}

/// What the numbers in a texture with a drawing mean, for [`Material::artwork`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Encoding {
    /// Light. That is what shaders find in textures whose format has `Srgb` in its name, because
    /// the card decodes them, and mostly in those with floating point numbers.
    Linear,
    /// Colors as a screen wants them. Most 2D programs multiply such ones with alpha, so nobody may
    /// decode them before they are divided by it. The format is `Rgba8Unorm` or `Bgra8Unorm` then,
    /// without `Srgb`.
    Srgb,
}

/// From sRGB to linear light, by the rule of IEC 61966-2-1.
fn decoded(network: &mut Network, color: Wire) -> Wire {
    let mut value = |number| network.add(Step::value(number));
    let [dark, slope, power] = [value(0.04045), value(1.0 / 12.92), value(2.4)];
    let scaled = |axis: Vec3| (axis / 1.055).extend(0.055 / 1.055);
    let rows = Vec3::AXES.map(scaled);
    let shifted = network.add(Step::Transform(color, rows));
    let bright = network.add(Step::Binary(Binary::Power, shifted, power));
    let low = network.add(Step::Binary(Binary::Multiply, color, slope));
    network.add(Step::Choose {
        this: color,
        that: dark,
        then: bright,
        otherwise: low,
    })
}

/// The settings of OpenPBR 1.1.1. Its
/// [specification](https://academysoftwarefoundation.github.io/OpenPBR/) shows what each of
/// them does.
///
/// Weights, colors and roughness go from 0 to 1. Lengths are in meters, except for the
/// thickness of the thin film, which is in micrometers. Numbers beyond what a setting can be
/// count as the closest one that it can be.
///
/// Light has only three wavelengths here: 620, 540 and 450 nanometers for red, green and blue.
/// So glass with dispersion splits it into these three and not into a whole rainbow, and a film
/// of more than about a micrometer has stronger colors than a real one.
///
/// The default is the one of the specification, a light gray plastic.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct OpenPbr {
    pub base_weight: f32,
    pub base_color: Vec3,
    pub base_diffuse_roughness: f32,
    pub base_metalness: f32,
    pub specular_weight: f32,
    pub specular_color: Vec3,
    pub specular_roughness: f32,
    pub specular_roughness_anisotropy: f32,
    pub specular_ior: f32,
    pub transmission_weight: f32,
    pub transmission_color: Vec3,
    pub transmission_depth: f32,
    pub transmission_scatter: Vec3,
    pub transmission_scatter_anisotropy: f32,
    pub transmission_dispersion_scale: f32,
    pub transmission_dispersion_abbe_number: f32,
    pub subsurface_weight: f32,
    pub subsurface_color: Vec3,
    pub subsurface_radius: f32,
    pub subsurface_radius_scale: Vec3,
    pub subsurface_scatter_anisotropy: f32,
    pub fuzz_weight: f32,
    pub fuzz_color: Vec3,
    pub fuzz_roughness: f32,
    pub coat_weight: f32,
    pub coat_color: Vec3,
    pub coat_roughness: f32,
    pub coat_roughness_anisotropy: f32,
    pub coat_ior: f32,
    pub coat_darkening: f32,
    pub thin_film_weight: f32,
    pub thin_film_thickness: f32,
    pub thin_film_ior: f32,
    /// In nits.
    pub emission_luminance: f32,
    pub emission_color: Vec3,
    /// How much of the surface is there. Light goes through the rest as if there was nothing,
    /// but not through more than 64 surfaces in a row. Of surfaces that are all in the same place,
    /// only about 60 can have holes, and 40 if each has thousands of triangles. With more, samples
    /// [go wrong](crate::Picture::broken_samples).
    pub geometry_opacity: f32,
    pub geometry_thin_walled: bool,
}

impl Default for OpenPbr {
    fn default() -> Self {
        Self {
            base_weight: 1.0,
            base_color: Vec3::splat(0.8),
            base_diffuse_roughness: 0.0,
            base_metalness: 0.0,
            specular_weight: 1.0,
            specular_color: Vec3::ONE,
            specular_roughness: 0.3,
            specular_roughness_anisotropy: 0.0,
            specular_ior: 1.5,
            transmission_weight: 0.0,
            transmission_color: Vec3::ONE,
            transmission_depth: 0.0,
            transmission_scatter: Vec3::ZERO,
            transmission_scatter_anisotropy: 0.0,
            transmission_dispersion_scale: 0.0,
            transmission_dispersion_abbe_number: 20.0,
            subsurface_weight: 0.0,
            subsurface_color: Vec3::splat(0.8),
            subsurface_radius: 1.0,
            subsurface_radius_scale: Vec3::new(1.0, 0.5, 0.25),
            subsurface_scatter_anisotropy: 0.0,
            fuzz_weight: 0.0,
            fuzz_color: Vec3::ONE,
            fuzz_roughness: 0.5,
            coat_weight: 0.0,
            coat_color: Vec3::ONE,
            coat_roughness: 0.0,
            coat_roughness_anisotropy: 0.0,
            coat_ior: 1.6,
            coat_darkening: 1.0,
            thin_film_weight: 0.0,
            thin_film_thickness: 0.5,
            thin_film_ior: 1.4,
            emission_luminance: 0.0,
            emission_color: Vec3::ONE,
            geometry_opacity: 1.0,
            geometry_thin_walled: false,
        }
    }
}

impl OpenPbr {
    /// In the order of `material.wgsl`.
    pub(crate) fn numbers(&self) -> [f32; 56] {
        let mut numbers = [0.0; 56];
        let pairs = [
            (self.base_color, self.base_weight),
            (self.specular_color, self.specular_weight),
            (self.coat_color, self.coat_weight),
            (self.fuzz_color, self.fuzz_weight),
            (self.transmission_color, self.transmission_weight),
            (self.transmission_scatter, self.transmission_depth),
            (self.subsurface_color, self.subsurface_weight),
            (self.subsurface_radius_scale, self.subsurface_radius),
            (self.emission_color, self.emission_luminance),
        ];
        let single = [
            self.base_diffuse_roughness,
            self.base_metalness,
            self.specular_roughness,
            self.specular_roughness_anisotropy,
            self.specular_ior,
            self.coat_roughness,
            self.coat_roughness_anisotropy,
            self.coat_ior,
            self.coat_darkening,
            self.fuzz_roughness,
            self.subsurface_scatter_anisotropy,
            self.transmission_scatter_anisotropy,
            self.transmission_dispersion_scale,
            self.transmission_dispersion_abbe_number,
            self.thin_film_weight,
            self.thin_film_thickness,
            self.thin_film_ior,
            self.geometry_opacity,
            f32::from(self.geometry_thin_walled),
            0.0,
        ];
        let (first, last) = numbers.split_at_mut(4 * pairs.len());
        for (four, (color, weight)) in first.as_chunks_mut::<4>().0.iter_mut().zip(pairs) {
            *four = color.extend(weight).into();
        }
        last.copy_from_slice(&single);
        numbers
    }
}

/// What a material needs from the program that shades it. Each kind has a program that knows
/// this and no more, because that takes much less time: a room of matte or plain things is
/// drawn fifteen times as fast as one of things that can be everything.
///
/// The numbers are used in the shaders, and there are `KINDS` in `paths.wgsl`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u32)]
pub(crate) enum Kind {
    /// Nothing but light that goes back evenly in all directions.
    Matte,
    /// Metal, plastic, and everything in between.
    Plain,
    /// Like plain ones, with a coat or fuzz on top.
    Layered,
    /// Like plain ones, but light can go through.
    Glass,
    /// Like glass, with a coat or fuzz on top.
    LayeredGlass,
    /// Also those with colors from a thin film, or from glass that splits light like a prism.
    Everything,
    /// Light scattered by fibers.
    Hair,
    /// Not a surface, but what light turns at inside of cloudy things.
    Cloud,
    /// Where light comes out from below the skin of things.
    Exit,
}

impl Kind {
    pub const ALL: [Self; 9] = [
        Self::Matte,
        Self::Plain,
        Self::Layered,
        Self::Glass,
        Self::LayeredGlass,
        Self::Everything,
        Self::Hair,
        Self::Cloud,
        Self::Exit,
    ];

    /// Programs for OpenPBR surfaces.
    #[cfg(test)]
    pub const OPEN_PBR: [Self; 6] = {
        let [surfaces @ .., _, _, _] = Self::ALL;
        surfaces
    };

    /// The kind of a surface.
    pub fn of(material: &Material) -> Self {
        let Material { settings, network } = material;
        if network.sets(Setting::HairAbsorption) {
            return Self::Hair;
        }
        let uses = |weight: f32, setting| weight > 0.0 || network.sets(setting);
        let shines = uses(settings.specular_weight, Setting::SpecularWeight);
        let is_metal = uses(settings.base_metalness, Setting::BaseMetalness);
        let is_rough = uses(
            settings.base_diffuse_roughness,
            Setting::BaseDiffuseRoughness,
        );
        let has_layers = uses(settings.coat_weight, Setting::CoatWeight)
            || uses(settings.fuzz_weight, Setting::FuzzWeight);
        let has_skin = uses(settings.subsurface_weight, Setting::SubsurfaceWeight);
        let has_mix = [
            Setting::ScatteringWeight,
            Setting::DiffuseReflection,
            Setting::DiffuseTransmission,
        ]
        .into_iter()
        .any(|s| network.sets(s));
        let lets_light_in = uses(settings.transmission_weight, Setting::TransmissionWeight)
            || settings.geometry_thin_walled
            || has_mix;
        let has_film = uses(settings.thin_film_weight, Setting::ThinFilmWeight);
        let scale = Setting::TransmissionDispersionScale;
        let is_prism = uses(settings.transmission_dispersion_scale, scale) && lets_light_in;
        match (lets_light_in, has_layers) {
            _ if has_film || is_prism => Self::Everything,
            (true, true) => Self::LayeredGlass,
            (true, false) => Self::Glass,
            (false, true) => Self::Layered,
            (false, false) if shines || is_metal || is_rough || has_skin => Self::Plain,
            (false, false) => Self::Matte,
        }
    }
}

/// Some of the kinds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) struct Kinds(u32);

impl Kinds {
    pub fn insert(&mut self, kind: Kind) {
        self.0 |= 1 << kind as u32;
    }

    pub fn is_empty(self) -> bool {
        self.0 == 0
    }

    pub fn contains(self, kind: Kind) -> bool {
        self.0 & 1 << kind as u32 != 0
    }

    pub fn iter(self) -> impl Iterator<Item = Kind> {
        let all = Kind::ALL.into_iter();
        all.filter(move |kind| self.contains(*kind))
    }

    /// Those that are in both.
    pub fn and(self, other: Self) -> Self {
        Self(self.0 & other.0)
    }

    /// What to use for `kind` when only these can be used.
    pub fn or_matte(self, kind: Kind) -> Kind {
        if self.contains(kind) {
            kind
        } else {
            Kind::Matte
        }
    }
}

/// What a scene asks of the programs that draw it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) struct Demands {
    /// The kinds of materials that objects have.
    pub kinds: Kinds,
    /// Some surfaces have holes, or are only partly there.
    pub holes: bool,
    /// Some rays do not meet everything.
    pub roles: bool,
    /// Some surfaces are in front of others in the same place.
    pub orders: bool,
    /// Light gets to the other side of some surfaces, so it matters what touches them.
    pub touch: bool,
    /// The kinds of those things that glow and that surfaces can choose like lamps.
    pub glow: Kinds,
    /// Light changes on its way through some of them, and paths remember what they are in.
    pub insides: bool,
    /// Light goes below the skin of some of them.
    pub skin: bool,
}

impl Demands {
    /// What is in both.
    pub fn and(self, other: Self) -> Self {
        Self {
            kinds: self.kinds.and(other.kinds),
            holes: self.holes && other.holes,
            roles: self.roles && other.roles,
            orders: self.orders && other.orders,
            touch: self.touch && other.touch,
            glow: self.glow.and(other.glow),
            insides: self.insides && other.insides,
            skin: self.skin && other.skin,
        }
    }
}

impl FromIterator<Kind> for Kinds {
    fn from_iter<I: IntoIterator<Item = Kind>>(kinds: I) -> Self {
        let mut some = Self::default();
        kinds.into_iter().for_each(|kind| some.insert(kind));
        some
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_smallest_program_is_chosen() {
        let changed = |change: fn(&mut OpenPbr)| {
            let mut material = Material::matte(Vec3::ONE);
            change(&mut material.settings);
            Kind::of(&material)
        };
        assert_eq!(Kind::of(&Material::default()), Kind::Plain);
        assert_eq!(changed(|_| {}), Kind::Matte);
        assert_eq!(changed(|m| m.emission_luminance = 5.0), Kind::Matte);
        assert_eq!(changed(|m| m.base_metalness = 0.1), Kind::Plain);
        assert_eq!(changed(|m| m.base_diffuse_roughness = 0.1), Kind::Plain);
        assert_eq!(changed(|m| m.subsurface_weight = 0.1), Kind::Plain);
        assert_eq!(changed(|m| m.fuzz_weight = 0.1), Kind::Layered);
        assert_eq!(changed(|m| m.transmission_weight = 0.1), Kind::Glass);
        assert_eq!(changed(|m| m.geometry_thin_walled = true), Kind::Glass);
        assert_eq!(changed(|m| m.thin_film_weight = 0.1), Kind::Everything);
        let coated_glass = |m: &mut OpenPbr| (m.coat_weight, m.transmission_weight) = (0.1, 0.1);
        assert_eq!(changed(coated_glass), Kind::LayeredGlass);
        // Without glass, there is nothing that could split light.
        assert_eq!(
            changed(|m| m.transmission_dispersion_scale = 1.0),
            Kind::Matte
        );
        let prism = |m: &mut OpenPbr| {
            (m.transmission_dispersion_scale, m.transmission_weight) = (0.1, 0.1);
        };
        assert_eq!(changed(prism), Kind::Everything);

        // Nobody knows what comes out of a network.
        let mut material = Material::matte(Vec3::ONE);
        let nothing = material.network.add(Step::value(0.0));
        material.network.set(Setting::CoatWeight, nothing);
        assert_eq!(Kind::of(&material), Kind::Layered);
    }

    #[test]
    fn whatever_is_painted_may_be_colored_or_cloudy() {
        let clear = OpenPbr {
            transmission_weight: 1.0,
            transmission_depth: 1.0,
            ..Default::default()
        };
        let painted = |settings, setting| {
            let mut material = Material {
                settings,
                ..Default::default()
            };
            let nothing = material.network.add(Step::value(0.0));
            material.network.set(setting, nothing);
            (material.has_inside(), material.is_cloudy())
        };
        assert_eq!(painted(clear, Setting::CoatWeight), (false, false));
        assert_eq!(painted(clear, Setting::TransmissionColor), (true, false));
        assert_eq!(painted(clear, Setting::TransmissionScatter), (true, true));
        // The color is that of the surface then.
        let shallow = OpenPbr {
            transmission_depth: 0.0,
            ..clear
        };
        assert_eq!(
            painted(shallow, Setting::TransmissionScatter),
            (false, false)
        );
    }
}
