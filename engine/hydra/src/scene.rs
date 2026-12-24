//! What a scene is made of: plain data, with no trace of the file it came from.
//!
//! Lengths are meters, coordinates are right-handed with Y up, colors are linear with
//! Rec. 709 primaries. Places in the world have double precision, because single
//! precision is too coarse far from the origin. Every number is finite.

use glam::{DAffine3, DVec3, UVec2, Vec2, Vec3};

use crate::copies::Name;

/// A scene at one moment.
#[derive(Debug, Clone, Default)]
pub struct Scene {
    /// Each shape once, however many objects have it.
    pub shapes: Vec<Shape>,
    pub objects: Vec<Object>,
    /// The materials that objects name, as paths in the USD file.
    pub materials: Vec<String>,
    pub rect_lights: Vec<RectLight>,
    pub dome_lights: Vec<DomeLight>,
    pub cameras: Vec<Camera>,
    /// `None` when the scene names no render settings.
    pub settings: Option<Settings>,
    /// Everything that is in the scene but not in here.
    pub missing: Vec<Missing>,
    /// The names of the objects from one place in the list up to the next. They are worked
    /// out when somebody asks, because a million copies come from a handful of names.
    pub(crate) names: Vec<(usize, Name)>,
}

impl Scene {
    /// The path a person would look for in the USD file.
    ///
    /// Copies have no path of their own there. For a native instance this is the path of
    /// the instance and then the path inside it, `/Room/TallBox/Mesh`. For a copy made by
    /// a point instancer it is the instancer, the copy's place in its lists and the path
    /// inside the prototype, `/Shelf/Books[3]/Cover`.
    pub fn object_path(&self, object: usize) -> String {
        assert!(
            object < self.objects.len(),
            "there are only {} objects",
            self.objects.len()
        );
        let group = self.names.partition_point(|(first, _)| *first <= object) - 1;
        let (first, name) = &self.names[group];
        name.text(object - first)
    }
}

/// A surface made of triangles. Its points are in its own space and its own unit; an
/// object's transform takes them to the world.
///
/// It can be seen from both sides. USD's `doubleSided` is not handed over, because it only
/// allows renderers to skip the back to save time.
#[derive(Debug, Clone, PartialEq)]
pub struct Shape {
    pub points: Vec<Vec3>,
    /// Three points each, counter-clockwise when seen from outside.
    pub triangles: Vec<[u32; 3]>,
    /// Of length one and pointing outside. Without them the triangles are flat, and also
    /// where the file gives a normal without a direction, which is zero here.
    pub normals: Option<Values>,
    pub colors: Option<Values>,
}

/// Values on a surface, by how far each one reaches.
#[derive(Debug, Clone, PartialEq)]
pub enum Values {
    /// The same everywhere.
    Everywhere(Vec3),
    /// One for each triangle.
    Triangles(Vec<Vec3>),
    /// One for each point, blended in between.
    Points(Vec<Vec3>),
    /// One for each corner of each triangle, blended in between.
    Corners(Vec<[Vec3; 3]>),
}

/// A shape somewhere in the world.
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
    /// A color for this object alone, which only a shape without colors can have. When
    /// both have none, the scene says nothing about the color.
    pub color: Option<Vec3>,
}

/// A flat rectangle that shines to one side.
#[derive(Debug, Clone, PartialEq)]
pub struct RectLight {
    pub path: String,
    pub center: DVec3,
    /// From the left edge to the right one.
    pub right: Vec3,
    /// From the bottom edge to the top one, at a right angle to `right`. The light shines
    /// to the side of `up.cross(right)`.
    pub up: Vec3,
    /// In nits, the same in all directions.
    pub radiance: Vec3,
    pub seen_by_camera: bool,
}

/// Light that comes evenly from everywhere around the scene.
#[derive(Debug, Clone, PartialEq)]
pub struct DomeLight {
    pub path: String,
    /// Which way it is turned, which matters once it shows a picture. Its own space has
    /// Y up. Its place and size mean nothing.
    pub to_world: DAffine3,
    /// In nits.
    pub radiance: Vec3,
    pub seen_by_camera: bool,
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
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Missing {
    pub path: String,
    /// One plain sentence.
    pub what: String,
}
