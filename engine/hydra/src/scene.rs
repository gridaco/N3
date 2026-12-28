//! What a scene is made of: plain data, with no trace of the file it came from.
//!
//! Lengths are meters, coordinates are right-handed with Y up, colors are linear with
//! Rec. 709 primaries. Places in the world have double precision, because single
//! precision is too coarse far from the origin. Every number is finite.

use std::sync::Arc;

use glam::{DAffine3, UVec2, Vec2, Vec3, Vec4};
use n3_render as render;

use crate::material::Look;
use crate::name::Name;
use crate::pictures::Pixels;

/// A scene at one moment.
#[derive(Debug, Clone, Default)]
pub struct Scene {
    /// Each shape once, however many objects have it.
    pub shapes: Vec<Shape>,
    pub objects: Vec<Object>,
    /// The materials that objects have. One is there several times when it shows values that
    /// copies bring along, such as a color for each.
    pub materials: Vec<Material>,
    pub lights: Vec<Light>,
    pub dome_lights: Vec<DomeLight>,
    pub cameras: Vec<Camera>,
    /// `None` when the scene names no render settings.
    pub settings: Option<Settings>,
    /// Everything that is in the scene but not in here.
    pub missing: Vec<Missing>,
    /// The names of the objects from one place in the list up to the next. They are worked
    /// out when somebody asks, because a million copies come from a handful of names.
    pub(crate) names: Vec<(usize, Name)>,
    /// For each object, which copy it is of those with the same name.
    pub(crate) copies: Vec<u32>,
    /// The pictures that materials and skies use.
    pub(crate) pictures: Vec<Pixels>,
}

impl Scene {
    /// The path a person would look for in the USD file.
    ///
    /// Copies have no path of their own there. For a native instance this is the path of
    /// the instance and then the path inside it, `/Room/TallBox/Mesh`. For a copy made by
    /// a point instancer it is the instancer, the number of the copy in its lists and the
    /// path inside the prototype, `/Shelf/Books[3]/Cover`.
    pub fn object_path(&self, object: usize) -> String {
        assert!(
            object < self.objects.len(),
            "there are only {} objects",
            self.objects.len()
        );
        let name = self.names.partition_point(|(first, _)| *first <= object) - 1;
        self.names[name].1.text(self.copies[object] as usize)
    }
}

/// A group of curves. Each centerline occupies consecutive points of its shape.
#[derive(Debug, Clone, PartialEq)]
pub struct Curves {
    /// Number of points on each centerline, after evaluating the basis.
    pub counts: Vec<u32>,
    /// Radius in the shape's own space at each of those points.
    pub radii: Vec<f32>,
}

/// A surface of triangles or round curves. Its points are in its own space and its own unit; an
/// object's transform takes them to the world.
///
/// It can be seen from both sides. USD's `doubleSided` is not handed over, because it only
/// allows renderers to skip the back to save time.
#[derive(Debug, Clone, PartialEq)]
pub struct Shape {
    pub points: Vec<Vec3>,
    /// Present on curves, which have no triangles.
    pub curves: Option<Curves>,
    /// Three points each, counter-clockwise when seen from outside.
    pub triangles: Vec<[u32; 3]>,
    /// Of length one and pointing outside. Without them the triangles are flat, and also
    /// where the file gives a normal without a direction, which is zero here.
    pub normals: Option<Values<Vec3>>,
    /// What its material asks for, by name: places on pictures, tangents, colors.
    ///
    /// Without a material these are only its colors, and only when they change along the
    /// surface. One color for all of it is [`Object::color`], so that things of other colors
    /// can share the shape.
    pub named: Vec<(Arc<str>, NamedValues)>,
}

/// Values on a surface, by how far each one reaches.
#[derive(Debug, Clone, PartialEq)]
pub enum Values<T> {
    /// The same everywhere.
    Everywhere(T),
    /// One for each triangle.
    Triangles(Vec<T>),
    /// One for each point, blended in between.
    Points(Vec<T>),
    /// One for each corner of each triangle, blended in between.
    Corners(Vec<[T; 3]>),
}

impl<T: Copy> Values<T> {
    /// Something for each of them, which reaches as far.
    pub(crate) fn map<Made>(&self, make: impl Fn(T) -> Made) -> Values<Made> {
        match self {
            Self::Everywhere(value) => Values::Everywhere(make(*value)),
            Self::Triangles(all) => Values::Triangles(all.iter().copied().map(make).collect()),
            Self::Points(all) => Values::Points(all.iter().copied().map(make).collect()),
            Self::Corners(all) => {
                Values::Corners(all.iter().map(|corners| corners.map(&make)).collect())
            }
        }
    }
}

/// Values with one to four numbers.
#[derive(Debug, Clone, PartialEq)]
pub enum NamedValues {
    One(Values<f32>),
    Two(Values<Vec2>),
    Three(Values<Vec3>),
    Four(Values<Vec4>),
}

impl Shape {
    /// Its values of this name.
    pub fn named(&self, name: &str) -> Option<&NamedValues> {
        let mut all = self.named.iter();
        all.find(|(known, _)| &**known == name)
            .map(|(_, values)| values)
    }
}

/// How things look.
#[derive(Debug, Clone, PartialEq)]
pub struct Material {
    /// Where it is in the USD file.
    pub path: String,
    /// With it are the places in the list of pictures of those that it uses.
    pub(crate) look: Option<(Look, Vec<usize>)>,
}

impl Material {
    /// USD identifier of the surface actually read, including a fallback to preview.
    pub fn surface_shader(&self) -> Option<&str> {
        self.look.as_ref().map(|(look, _)| look.shader.as_ref())
    }

    /// Without a surface that we know, a material leaves things their own colors.
    pub fn is_shown(&self) -> bool {
        self.look.is_some()
    }
}

/// A shape somewhere in the world. A mesh whose faces have different materials is several
/// objects.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Object {
    pub to_world: DAffine3,
    /// The transform turns left into right, so in the world the triangles run clockwise
    /// when seen from outside. The outside itself stays outside. Normals need no special
    /// care, as long as they are moved by the inverse transpose of the transform.
    pub mirrored: bool,
    /// Index into [`Scene::shapes`].
    pub shape: u32,
    /// Index into [`Scene::materials`].
    pub material: Option<u32>,
    /// The color of all of it, without a material that can be shown. Only a shape without
    /// colors can have one. When both have none, the scene says nothing about the color.
    pub color: Option<Vec3>,
    /// Its light is only for those who look at it, and lights nothing: a drawing.
    pub is_unlit: bool,
}

/// A light that has a place or a direction.
#[derive(Debug, Clone, PartialEq)]
pub struct Light {
    pub path: String,
    /// What the renderer gets, in meters and nits.
    pub light: render::Light,
}

/// Light that comes from everywhere around the scene.
#[derive(Debug, Clone, PartialEq)]
pub struct DomeLight {
    pub path: String,
    /// Which way its picture is turned. Its own space has Y up. Its place and size mean
    /// nothing.
    pub to_world: DAffine3,
    /// In nits. It multiplies the picture.
    pub radiance: Vec3,
    pub seen_by_camera: bool,
    /// The place of its picture in the list of all pictures. Without one, the same light
    /// comes from all sides.
    pub(crate) picture: Option<usize>,
}

impl DomeLight {
    pub fn has_picture(&self) -> bool {
        self.picture.is_some()
    }
}

/// A camera that looks along -Z of its own space, with Y up.
#[derive(Debug, Clone, PartialEq)]
pub struct Camera {
    pub path: String,
    /// Only turns and moves.
    pub to_world: DAffine3,
    pub projection: Projection,
    /// The lower left corner of what is in the picture. For a perspective camera on a
    /// plane at a distance of one, whatever the unit: this is where the focal length went.
    /// For an orthographic camera in meters.
    ///
    /// When the picture has other proportions, USD widens the side that is too short, so
    /// it shows more and never less.
    pub window_low: Vec2,
    /// The upper right corner. A camera that is mirrored has its corners swapped.
    pub window_high: Vec2,
    /// Nothing closer or farther than this is in the picture, measured along the view.
    pub near: f32,
    pub far: f32,
    /// The camera's exposure settings multiply the picture by this.
    pub exposure: f32,
    /// Without one, everything is sharp.
    pub lens: Option<Lens>,
    /// From when to when its shutter is open, in frames of the file and counted from the one that
    /// is shown. What moves meanwhile is blurred. Most files say nothing, and then both are zero.
    pub shutter: [f64; 2],
}

impl Camera {
    /// What [`Missing`] says of an open shutter, because a picture of a single moment does not
    /// show what it does. Whoever draws all moments can ignore it.
    pub const SHARP: &str =
        "Its shutter stays open, which blurs what moves. Everything is sharp instead.";
}

/// What is not at the distance `focus` gets blurred.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Lens {
    /// Half the width of its opening, in meters.
    pub radius: f32,
    /// How far away things are sharp, along the view and in meters.
    pub focus: f32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Projection {
    Perspective,
    Orthographic,
}

/// What the scene's render settings ask for.
#[derive(Debug, Clone, PartialEq)]
pub struct Settings {
    pub path: String,
    /// Index into [`Scene::cameras`].
    pub camera: Option<usize>,
    /// Width and height of the picture in pixels.
    pub picture: UVec2,
}

/// Something in the scene that is not shown, or not as the scene has it.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Missing {
    pub path: String,
    /// One plain sentence.
    pub what: String,
}
