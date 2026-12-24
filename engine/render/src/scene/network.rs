use std::sync::Arc;

use glam::{Vec3, Vec4};

use super::TextureId;
use crate::SceneError;
use crate::range::all_fit;

/// Works out what settings of a material are at each place on a surface, in small steps.
/// Each step makes four numbers out of what earlier steps made.
///
/// The card runs the steps one by one, so a change shows at once.
///
/// ```
/// use n3_render::{Binary, Material, Network, Setting, Step, glam::Vec4};
///
/// // The shape's own color, half as bright.
/// let mut network = Network::default();
/// let color = network.add(Step::Named {
///     name: "color".into(),
///     otherwise: Vec4::ONE,
/// });
/// let half = network.add(Step::value(0.5));
/// let darker = network.add(Step::Binary(Binary::Multiply, color, half));
/// network.set(Setting::BaseColor, darker);
/// let material = Material {
///     network,
///     ..Default::default()
/// };
/// ```
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Network {
    steps: Vec<Step>,
    settings: Vec<(Setting, Wire)>,
}

/// What comes out of a step: four numbers. A single number is the same in all four, a color
/// or a direction has a 1 at the end, and a place on a texture is in the first two.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Wire(u32);

/// One step of a [`Network`].
#[derive(Debug, Clone, PartialEq)]
pub enum Step {
    /// The same everywhere.
    Value(Vec4),
    /// What the shape says under this name, or `otherwise` when it does not know the name.
    Named {
        name: Arc<str>,
        otherwise: Vec4,
    },
    Position(Space),
    /// The smooth normal. It points outside and has length one.
    Normal(Space),
    /// A texture, blended between its pixels. The lower left corner is at (0, 0) and the
    /// upper right one at (1, 1).
    Texture {
        texture: TextureId,
        place: Wire,
        /// What comes after its edges, to the sides and up and down.
        beyond: [Beyond; 2],
        /// For [`Beyond::Nothing`].
        otherwise: Vec4,
    },
    /// Turns a normal that is given relative to the surface into one in the world: x runs
    /// along the tangent, y across it, and z stands upright. The tangent is one of the
    /// shape, and its fourth number is 1 or -1 for the side that y goes to. [`tangents`]
    /// makes them.
    ///
    /// [`tangents`]: crate::tangents
    Bend {
        normal: Wire,
        tangent: Wire,
    },
    /// Takes a direction along the surface from the shape's own space to the world, turned and
    /// stretched like the object: a tangent of the shape, for [`Setting::Tangent`]. MaterialX
    /// calls this `transformvector`.
    ToWorld(Wire),
    /// `from` where `share` is 0, and `to` where it is 1.
    Mix {
        from: Wire,
        to: Wire,
        share: Wire,
    },
    /// `then` where `this` is larger than `that`, and `otherwise` where it is not, for each
    /// of the four numbers.
    Choose {
        this: Wire,
        that: Wire,
        then: Wire,
        otherwise: Wire,
    },
    /// Takes the numbers from these places: `[2, 1, 0, 3]` turns red into blue.
    Pick(Wire, [u8; 4]),
    /// Takes the first number of each.
    Combine([Wire; 4]),
    /// Each row, multiplied with the first three numbers and a 1. The fourth stays.
    Transform(Wire, [Vec4; 3]),
    /// Perlin's noise on top of itself: every octave is `lacunarity` times as fine as the
    /// one before and counts `diminish` times as much. The same as in MaterialX.
    Noise {
        place: Wire,
        octaves: u32,
        lacunarity: Wire,
        diminish: Wire,
    },
    Unary(Unary, Wire),
    Binary(Binary, Wire, Wire),
}

/// Where coordinates count from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u32)]
pub enum Space {
    Shape,
    World,
}

/// What to find beyond the edges of a texture.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u32)]
pub enum Beyond {
    /// The same again.
    Repeat,
    /// The same again, turned around every other time.
    Mirror,
    /// The edge goes on.
    Clamp,
    /// The value that the step has for this.
    Nothing,
}

/// Steps with one input. They work on each of the four numbers, if not said otherwise.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u32)]
pub enum Unary {
    Absolute,
    /// 1 above zero, -1 below, and 0 at zero.
    Sign,
    Floor,
    Ceiling,
    /// Halves go up.
    Round,
    /// What is above the next lower whole number.
    Fraction,
    /// Zero for everything below zero.
    SquareRoot,
    /// A power of e.
    Exponential,
    /// To the base e. Zero for everything that is not above zero.
    Logarithm,
    /// Angles are in radians.
    Sine,
    Cosine,
    Tangent,
    ArcSine,
    ArcCosine,
    /// Of the first three numbers.
    Length,
    /// Gives the first three numbers a length of one.
    Normalize,
    /// From red, green and blue to hue, saturation and value, each from 0 to 1.
    ToHsv,
    FromHsv,
}

/// Steps with two inputs. They work on each of the four numbers, if not said otherwise.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u32)]
pub enum Binary {
    Add,
    Subtract,
    Multiply,
    /// Zero where something is divided by zero.
    Divide,
    /// What is above the next lower multiple.
    Modulo,
    /// Zero where there is no answer, as for the square root of -1.
    Power,
    Minimum,
    Maximum,
    /// The angle of a point, with y first and x second. Zero for the point (0, 0).
    ArcTangent,
    /// Of the first three numbers.
    Dot,
    Cross,
}

/// A setting that a [`Network`] can work out. All but the last three are those of
/// [`OpenPbr`](crate::OpenPbr).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u32)]
pub enum Setting {
    // The numbers are those of `put` in `look.wgsl`.
    BaseColor,
    BaseWeight,
    SpecularColor,
    SpecularWeight,
    CoatColor,
    CoatWeight,
    FuzzColor,
    FuzzWeight,
    TransmissionColor,
    TransmissionWeight,
    TransmissionScatter,
    TransmissionDepth,
    SubsurfaceColor,
    SubsurfaceWeight,
    SubsurfaceRadiusScale,
    SubsurfaceRadius,
    EmissionColor,
    EmissionLuminance,
    BaseDiffuseRoughness,
    BaseMetalness,
    SpecularRoughness,
    SpecularRoughnessAnisotropy,
    SpecularIor,
    CoatRoughness,
    CoatRoughnessAnisotropy,
    CoatIor,
    CoatDarkening,
    FuzzRoughness,
    SubsurfaceScatterAnisotropy,
    TransmissionScatterAnisotropy,
    TransmissionDispersionScale,
    TransmissionDispersionAbbeNumber,
    ThinFilmWeight,
    ThinFilmThickness,
    ThinFilmIor,
    GeometryOpacity,
    /// The normal of everything below the coat, in the world, pointing outside.
    Normal,
    CoatNormal,
    /// The direction in which a brushed surface was brushed, in the world. [`Step::ToWorld`]
    /// takes it there from the shape.
    Tangent,
}

/// As many results are kept at a time, and it fits into the card's rows.
const PLACES: u32 = 32;

/// More rows would keep the card busy for too long at once.
const MOST_ROWS: usize = 512;
const MOST_OCTAVES: u32 = 16;

impl Step {
    /// The same number everywhere.
    pub fn value(number: f32) -> Self {
        Self::Value(Vec4::splat(number))
    }

    /// The same color or direction everywhere.
    pub fn color(color: Vec3) -> Self {
        Self::Value(color.extend(1.0))
    }

    fn inputs(&self) -> Vec<Wire> {
        match *self {
            Self::Value(_) | Self::Named { .. } | Self::Position(_) | Self::Normal(_) => vec![],
            Self::Texture { place, .. } => vec![place],
            Self::Bend { normal, tangent } => vec![normal, tangent],
            Self::Mix { from, to, share } => vec![from, to, share],
            Self::Choose {
                this,
                that,
                then,
                otherwise,
            } => vec![this, that, then, otherwise],
            Self::Combine(four) => four.to_vec(),
            Self::Noise {
                place,
                lacunarity,
                diminish,
                ..
            } => vec![place, lacunarity, diminish],
            Self::ToWorld(a) | Self::Pick(a, _) | Self::Transform(a, _) | Self::Unary(_, a) => {
                vec![a]
            }
            Self::Binary(_, a, b) => vec![a, b],
        }
    }

    /// Numbers that are part of the step itself.
    fn numbers(&self) -> &[Vec4] {
        match self {
            Self::Value(value) => std::slice::from_ref(value),
            Self::Named { otherwise, .. } | Self::Texture { otherwise, .. } => {
                std::slice::from_ref(otherwise)
            }
            Self::Transform(_, rows) => rows,
            _ => &[],
        }
    }

    /// What the card has to do: the number of the step in `network.wgsl`, a small number in
    /// 16 bits and a larger one.
    fn order(&self, number_of: impl FnOnce(&str) -> u32) -> [u32; 3] {
        match self {
            Self::Value(_) => [1, 0, 0],
            Self::Named { name, .. } => [2, 0, number_of(name)],
            Self::Position(space) => [3, *space as u32, 0],
            Self::Normal(space) => [4, *space as u32, 0],
            Self::Texture {
                texture, beyond, ..
            } => {
                let [sides, ends] = beyond.map(|beyond| beyond as u32);
                [5, sides | ends << 8, texture.0.index]
            }
            Self::Bend { .. } => [6, 0, 0],
            Self::Mix { .. } => [7, 0, 0],
            Self::Choose { .. } => [8, 0, 0],
            Self::Pick(_, places) => {
                let place = |i: usize| u32::from(places[i]) << (2 * i);
                [9, place(0) | place(1) | place(2) | place(3), 0]
            }
            Self::Combine(_) => [10, 0, 0],
            Self::Transform(..) => [11, 0, 0],
            Self::Noise { octaves, .. } => [12, *octaves, 0],
            Self::ToWorld(_) => [13, 0, 0],
            Self::Unary(unary, _) => [32 + *unary as u32, 0, 0],
            Self::Binary(binary, ..) => [64 + *binary as u32, 0, 0],
        }
    }
}

/// The rows that `network.wgsl` runs.
#[derive(Debug)]
pub(super) struct Rows {
    /// For all settings but the opacity.
    pub look: Vec<[u32; 4]>,
    /// For the opacity alone. Whoever asks whether something is in the way needs no more.
    pub holes: Vec<[u32; 4]>,
}

impl Network {
    /// Adds a step that uses what earlier ones made, and returns what it makes.
    pub fn add(&mut self, step: Step) -> Wire {
        self.steps.push(step);
        Wire(self.steps.len() as u32 - 1)
    }

    /// Takes a setting from what a step makes.
    pub fn set(&mut self, setting: Setting, value: Wire) {
        self.settings.retain(|(known, _)| *known != setting);
        self.settings.push((setting, value));
    }

    pub(super) fn sets(&self, setting: Setting) -> bool {
        self.settings.iter().any(|(known, _)| *known == setting)
    }

    /// The textures it reads, some of them more than once.
    pub(super) fn textures(&self) -> impl Iterator<Item = TextureId> {
        self.steps.iter().filter_map(|step| match step {
            Step::Texture { texture, .. } => Some(*texture),
            _ => None,
        })
    }

    pub(super) fn check(&self) -> Result<(), SceneError> {
        let outside = |wire: &Wire, end| wire.0 as usize >= end;
        for (i, step) in self.steps.iter().enumerate() {
            if step.inputs().iter().any(|wire| outside(wire, i)) {
                return Err(SceneError::NoSuchStep);
            }
            if !all_fit(step.numbers().iter().flat_map(|v| v.as_dvec4().to_array())) {
                let what = "the numbers of the network".into();
                return Err(SceneError::NotFinite { what });
            }
            let (what, allowed) = match step {
                Step::Pick(_, places) if places.iter().any(|&place| place > 3) => {
                    ("a place to pick from", "from 0 to 3")
                }
                Step::Noise { octaves, .. } if *octaves > MOST_OCTAVES => {
                    ("the number of octaves", "at most 16")
                }
                _ => continue,
            };
            return Err(SceneError::OutOfRange { what, allowed });
        }
        let end = self.steps.len();
        if self.settings.iter().any(|(_, wire)| outside(wire, end)) {
            return Err(SceneError::NoSuchStep);
        }
        self.rows(|_| 0).map(drop)
    }

    /// For a network without mistakes. `number_of` knows the numbers of names.
    pub(super) fn rows(&self, mut number_of: impl FnMut(&str) -> u32) -> Result<Rows, SceneError> {
        let is_opacity = |(setting, _): &&(Setting, Wire)| *setting == Setting::GeometryOpacity;
        let (holes, look): (Vec<_>, Vec<_>) = self.settings.iter().partition(is_opacity);
        Ok(Rows {
            look: self.rows_for(&look, &mut number_of)?,
            holes: self.rows_for(&holes, &mut number_of)?,
        })
    }

    /// The rows for some of the settings, without the steps that these do not need.
    fn rows_for(
        &self,
        settings: &[(Setting, Wire)],
        number_of: &mut impl FnMut(&str) -> u32,
    ) -> Result<Vec<[u32; 4]>, SceneError> {
        // The last step that needs what each one makes. None: nobody does.
        let mut last_use: Vec<Option<usize>> = vec![None; self.steps.len()];
        for (_, wire) in settings {
            let i = wire.0 as usize;
            last_use[i] = Some(i);
        }
        for i in (0..self.steps.len()).rev() {
            if last_use[i].is_some() {
                for wire in self.steps[i].inputs() {
                    let use_so_far = &mut last_use[wire.0 as usize];
                    *use_so_far = Some(use_so_far.map_or(i, |known| known.max(i)));
                }
            }
        }

        let mut rows = Vec::new();
        let mut free = u32::MAX;
        let mut place_of = vec![0; self.steps.len()];
        for (i, step) in self.steps.iter().enumerate() {
            let Some(last) = last_use[i] else { continue };
            let inputs = step.inputs();
            let mut places = [0; 4];
            for (place, wire) in places.iter_mut().zip(&inputs) {
                *place = place_of[wire.0 as usize];
            }
            // The card reads all inputs before it writes the result, which can go to the
            // place of an input that nobody needs any more.
            for wire in inputs {
                if last_use[wire.0 as usize] == Some(i) {
                    free |= 1 << place_of[wire.0 as usize];
                }
            }
            if free == 0 {
                return Err(SceneError::NetworkTooLarge);
            }
            let place = free.trailing_zeros();
            free &= !(1 << place);
            place_of[i] = place;

            let [order, small, large] = step.order(&mut *number_of);
            let [a, b, c, d] = places;
            rows.push([
                order | place << 8 | a << 16 | b << 24,
                c | d << 8 | small << 16,
                large,
                0,
            ]);
            rows.extend(
                step.numbers()
                    .iter()
                    .map(|v| v.to_array().map(f32::to_bits)),
            );
            for (setting, _) in settings.iter().filter(|(_, wire)| wire.0 as usize == i) {
                rows.push([place << 16, 0, *setting as u32, 0]);
            }
            if last == i {
                free |= 1 << place;
            }
        }
        if rows.len() > MOST_ROWS {
            return Err(SceneError::NetworkTooLarge);
        }
        Ok(rows)
    }
}

const _: () = assert!(PLACES == u32::BITS, "`free` has a bit for each place");
