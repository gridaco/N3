//! What there is to draw.

mod bounds;
mod chances;
mod common;
mod geometry;
mod glow;
mod light;
mod material;
mod names;
mod network;
mod past;
mod role;
mod shape;
mod slots;
mod table;
mod tables;
mod tangents;
mod texture;

use std::ops::Range;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use glam::{Affine3A, DAffine3, DVec3, Vec3};

use crate::gpu::{Changes, Gpu, GrowingBuffer, Pool};
use crate::range::is_usable;
use crate::trace::{Placement, Placements, Search, Tracer, rows};
use crate::{Error, SceneError};

pub use bounds::Bounds;
use chances::SkyTables;
pub(crate) use common::{Common, MOST_TEXTURES};
pub(crate) use geometry::{Geometry, Stored};
use light::MOST_LIGHTS;
pub(crate) use light::SHADER as LIGHT_SHADER;
#[cfg(test)]
pub(crate) use light::known;
use light::tree::{LightTree, Source};
pub use light::{Beam, Light, LightForm};
use material::WayThrough;
pub(crate) use material::{Demands, Kind, Kinds};
pub use material::{Encoding, Material, OpenPbr};
pub use network::{Beyond, Binary, Network, Setting, Space, Step, Unary, Wire};
pub(crate) use past::Moment;
pub use role::{Layer, Rays, Role};
use role::{Ranks, Roles};
pub use shape::{Curves, NamedValues, Shape, Values};
pub(crate) use slots::Key;
use slots::Slots;
use table::{Shared, Table};
use tables::{LightRow, MaterialRow, NO_BACKDROP, ObjectRow, Piece, ShapeRow, SurroundingsRow};
pub use tangents::Tangents;
pub use texture::Texture;

/// The scene's tables. Goes before everything that uses them.
pub(crate) const TABLES_SHADER: &str = concat!(
    include_str!("../shaders/octahedron.wgsl"),
    include_str!("../shaders/material.wgsl"),
    include_str!("../shaders/scene.wgsl"),
);

/// What a surface is like where a ray meets it, and how a network is run there. Goes behind
/// [`TABLES_SHADER`], in a module that starts with [`ENABLE_TEXTURES`]. It also needs
/// [`LOOK_SHADER`] or [`HOLES_SHADER`], which say what the network is asked for.
pub(crate) const SURFACE_SHADER: &str = concat!(
    include_str!("../shaders/surface.wgsl"),
    include_str!("../shaders/texture.wgsl"),
    include_str!("../shaders/noise.wgsl"),
    include_str!("../shaders/network.wgsl"),
);

/// How the surface looks there.
pub(crate) const LOOK_SHADER: &str = include_str!("../shaders/look.wgsl");

/// Whether the surface is there at all.
pub(crate) const HOLES_SHADER: &str = include_str!("../shaders/holes.wgsl");

pub(crate) const ENABLE_TEXTURES: &str = "enable wgpu_binding_array;";

/// Names a shape. Names stay valid until their thing is removed, and mean nothing to
/// other scenes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ShapeId(Key);

/// Names a material, like [`ShapeId`] names a shape.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct MaterialId(Key);

/// Names a texture, like [`ShapeId`] names a shape.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct TextureId(Key);

/// Names a placed object, like [`ShapeId`] names a shape.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ObjectId(pub(crate) Key);

/// Names a light, like [`ShapeId`] names a shape.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct LightId(pub(crate) Key);

/// A shape placed in the world. Placing one shape many times costs almost nothing.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Object {
    pub shape: ShapeId,
    pub material: MaterialId,
    /// It may turn, stretch and mirror the shape, but not squeeze it flat.
    pub to_world: DAffine3,
}

/// What there is where nothing else is. The same in every direction: [`LightForm::Dome`] is a
/// sky with a picture, and adds to this one. The default is black.
///
/// ```
/// use n3_render::{Sky, glam::Vec3};
///
/// // Gives light, and leaves the picture see-through where nothing else is.
/// let sky = Sky {
///     light: Vec3::splat(100.0),
///     backdrop: None,
/// };
/// ```
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Sky {
    /// What it gives to surfaces. Mirrors and windows show it as well.
    pub light: Vec3,
    /// What the camera sees there. With `None` there is nothing: a host can lay the picture over
    /// something of its own, see [`Picture::read_alpha`](crate::Picture::read_alpha).
    pub backdrop: Option<Vec3>,
}

impl Default for Sky {
    fn default() -> Self {
        Self::even(Vec3::ZERO)
    }
}

impl Sky {
    /// A sky that looks as bright as it is.
    pub fn even(radiance: Vec3) -> Self {
        Self {
            light: radiance,
            backdrop: Some(radiance),
        }
    }
}

/// Everything there is to draw, kept on the graphics card.
///
/// Lengths are meters, coordinates are right-handed and Y is up. Colors are linear with
/// Rec. 709 primaries, and light is measured in nits.
///
/// Everything can be changed at any time, and only what changed is prepared again. Moving
/// an object never touches its shape. Pictures start over when a change can be seen, not
/// when it only prepares something or sets what was already so.
///
/// Places in the world have double precision. The graphics card only has single
/// precision, which is too coarse far from zero: a kilometer away, light would slip
/// through the edges of a room. So the card counts from an origin near the camera.
/// Moving it updates every object. That is why drawing two pictures in turns takes extra
/// time, when their cameras are more than a hundred meters apart and there are many
/// thousand objects.
#[derive(Debug)]
pub struct Scene {
    gpu: Gpu,
    /// Where the card's coordinates start. Unknown until the first camera looks.
    origin: Option<DVec3>,
    tracer: Tracer,
    /// The objects whose latest places the tracer does not know.
    moved: Changes,
    geometry: Geometry,
    shapes: Table<Shared<Stored>, ShapeRow>,
    materials: Table<Shared<StoredMaterial>, MaterialRow>,
    /// The networks of all materials.
    steps: Pool<[u32; 4]>,
    textures: Slots<Shared<wgpu::TextureView>>,
    /// Unknown after a change.
    demands: Option<Demands>,
    /// What can be drawn as it is. Materials of other kinds look matte, and holes solid.
    ready: Demands,
    objects: Table<StoredObject, ObjectRow>,
    roles: Roles,
    /// Those that the tracer knows.
    ranks: Ranks,
    /// The objects that change light on its way through them. Unknown after a change.
    insides: Option<Vec<ObjectId>>,
    lights: Slots<StoredLight>,
    lights_changed: bool,
    sky: Sky,
    /// A [`SurroundingsRow`], and then a [`LightRow`] for each light, without gaps.
    surroundings: GrowingBuffer<Piece>,
    /// Where the tree of all lights is, and its first node that is infinitely far away.
    light_tree: (Range<usize>, u32),
    /// The objects that are in this tree because they glow, in the order of their table.
    glowing: Vec<Key>,
    /// Not all of them are in the list, or not only them.
    glowing_changed: bool,
    /// The kinds of all objects that glow and that surfaces can choose. Unknown after a change.
    glow_kinds: Option<Kinds>,
    common: Common,
    /// What the shaders read. Dropped when a change made it wrong.
    bound: Option<Bound>,
    version: u64,
    /// How often the card had lost something when we last looked.
    losses: u32,
}

/// A material, and where its network is.
#[derive(Debug)]
struct StoredMaterial {
    material: Material,
    steps: Range<usize>,
    /// How many of the last steps are for the opacity.
    hole_steps: usize,
}

#[derive(Debug, Clone, Copy)]
struct StoredObject {
    object: Object,
    role: Role,
}

#[derive(Debug)]
struct StoredLight {
    light: Light,
    /// Of a dome: the tables among the textures that say which directions to choose. They are
    /// made when somebody looks.
    sky_tables: Option<SkyTables<Key>>,
}

/// How far the camera may move away from the origin before the scene is moved to it.
/// Moving costs an update of every object. At this distance rays start a fifth of a
/// millimeter off the surface they leave, to be sure to be clear of it.
const FARTHEST_ORIGIN: f64 = 100.0;

/// The scene as the shaders see it.
#[derive(Debug, Clone)]
pub(crate) struct Bound {
    /// Where the shaders' coordinates start.
    pub origin: DVec3,
    pub search: wgpu::BindGroup,
    pub tables: wgpu::BindGroup,
    /// Two of the tables: where everything is, and where the points of the shapes are.
    pub objects: wgpu::Buffer,
    pub shapes: wgpu::Buffer,
    /// See [`Geometry::moment`].
    pub moment: Moment,
    /// The kinds of materials that paths can meet.
    pub kinds: Kinds,
    /// The boxes around everything that changes light on its way through it. If there is anything,
    /// paths remember what they are in.
    pub insides: Arc<[Bounds]>,
    /// Light goes below the skin of some things.
    pub skin: bool,
    /// Light gets to the other side of some things, and paths remember on what they start.
    pub touch: bool,
}

impl Bound {
    /// Whether paths can also turn in some of these things.
    pub fn has_clouds(&self) -> bool {
        !self.insides.is_empty() && self.kinds.contains(Kind::Cloud)
    }
}

impl Scene {
    pub(crate) fn new(gpu: &Gpu, search: &Search, common: &Common) -> Self {
        Self {
            gpu: gpu.clone(),
            origin: None,
            tracer: Tracer::new(gpu, search),
            moved: Changes::default(),
            geometry: Geometry::new(gpu),
            shapes: Table::new(gpu, "shapes"),
            materials: Table::new(gpu, "materials"),
            steps: Pool::new(gpu, "networks", wgpu::BufferUsages::empty()),
            textures: Slots::new(),
            demands: None,
            ready: Demands::default(),
            objects: Table::new(gpu, "objects"),
            roles: Roles::default(),
            ranks: Ranks::default(),
            insides: None,
            lights: Slots::new(),
            lights_changed: true,
            sky: Sky::default(),
            surroundings: GrowingBuffer::new(gpu, "lights", wgpu::BufferUsages::empty()),
            light_tree: (0..0, 0),
            glowing: Vec::new(),
            glowing_changed: false,
            glow_kinds: Some(Kinds::default()),
            common: common.clone(),
            bound: None,
            version: new_version(),
            losses: gpu.losses(),
        }
    }

    /// Takes a copy of the shape. When this fails, the scene stays as it was.
    pub fn add_shape(&mut self, shape: &Shape) -> Result<ShapeId, Error> {
        let stored = self.store(shape, self.shapes.things.next_index(), false)?;
        self.changed(false);
        Ok(ShapeId(self.shapes.add(Shared::new(stored))))
    }

    /// Adds a group of round curves. Like a triangle shape it can be placed many times.
    pub fn add_curves(&mut self, curves: &Curves) -> Result<ShapeId, Error> {
        let stored = self.store_curves(curves, self.shapes.things.next_index())?;
        self.changed(false);
        Ok(ShapeId(self.shapes.add(Shared::new(stored))))
    }

    /// Replaces a shape with round curves. If this fails all its objects keep their old shape.
    pub fn set_curves(&mut self, id: ShapeId, curves: &Curves) -> Result<(), Error> {
        self.shapes
            .things
            .get(id.0)
            .ok_or(SceneError::Unknown("shape"))?;
        let stored = self.store_curves(curves, id.0.index)?;
        self.replace_shape(id, stored);
        Ok(())
    }

    fn store_curves(&mut self, curves: &Curves, index: u32) -> Result<Stored, Error> {
        curves.check()?;
        let gpu = &self.gpu;
        let stored = self.geometry.add_curves(gpu, curves)?;
        if let Err(error) = self.tracer.set_curves(gpu, index, &stored, curves) {
            self.geometry.remove(stored);
            return Err(error);
        }
        Ok(stored)
    }

    /// Changes the shape of every object that has it. When this fails, the scene stays as
    /// it was.
    ///
    /// With as many points as before, it has only bent: each of its points is the same one in another
    /// place. So [`Guide::Motion`](crate::Guide::Motion) knows where everything on it was. With
    /// another number of points nobody knows that, and only the motion of the objects counts.
    pub fn set_shape(&mut self, id: ShapeId, shape: &Shape) -> Result<(), Error> {
        let before = self.shapes.things.get(id.0);
        let before = before.ok_or(SceneError::Unknown("shape"))?;
        let glows = before.thing.glow.is_some();
        let stored = self.store(shape, id.0.index, glows)?;
        self.replace_shape(id, stored);
        Ok(())
    }

    fn replace_shape(&mut self, id: ShapeId, stored: Stored) {
        let shared = self.shapes.change(id.0).expect("it was just there");
        let before = std::mem::replace(&mut shared.thing, stored);
        let used = shared.users > 0;
        self.lights_changed |= used && before.glow.is_some();
        if used && before.triangles.is_empty() != shared.thing.triangles.is_empty() {
            self.glowing_changed = true;
            self.glow_kinds = None;
            self.lights_changed = true;
        }
        self.changed(used);
        self.geometry.remove(before);
    }

    pub fn remove_shape(&mut self, id: ShapeId) -> Result<(), SceneError> {
        let shape = self.shapes.things.remove_unused(id.0, "shape")?;
        self.changed(false);
        self.geometry.remove(shape);
        self.tracer.remove_shape(id.0.index);
        Ok(())
    }

    /// Puts a shape on the card, for the place `index` in the table. `glows`: something with this
    /// shape gives off light.
    fn store(&mut self, shape: &Shape, index: u32, glows: bool) -> Result<Stored, Error> {
        shape.check()?;
        let gpu = &self.gpu;
        let mut stored = self.geometry.add(gpu, shape)?;
        let Shape {
            points, triangles, ..
        } = shape;
        let known = if glows {
            (self.geometry).grow_light_tree(gpu, &mut stored, points, triangles)
        } else {
            Ok(())
        };
        // The search comes last. It forgets the shape that was there before, and nothing may fail
        // after that.
        let known =
            known.and_then(|()| (self.tracer).set_shape(gpu, index, &stored, points, triangles));
        if let Err(error) = known {
            self.geometry.remove(stored);
            return Err(error);
        }
        Ok(stored)
    }

    /// Whether textures can have this format. It depends on the device: compressed formats need a
    /// feature that not every card has. [`Needs`](crate::Needs) asks for those that begin with `Bc`.
    pub fn takes(&self, format: wgpu::TextureFormat) -> bool {
        texture::takes(&self.gpu, format)
    }

    /// Takes a copy of the texture, for materials to use. When this fails, the scene stays
    /// as it was.
    pub fn add_texture(&mut self, texture: &Texture) -> Result<TextureId, Error> {
        check_room(&self.textures, 1)?;
        let view = texture.upload(&self.gpu)?;
        self.changed(false);
        Ok(TextureId(self.textures.add(Shared::new(view))))
    }

    /// Like [`Self::add_texture`], for one that the caller has made on the same device and may draw
    /// into, such as the artwork of a 2D program. Nothing is copied: the scene shows what is in it.
    ///
    /// It has to be flat, with one layer, one sample for each pixel, a format whose numbers shaders
    /// can read as fractions, and [`wgpu::TextureUsages::TEXTURE_BINDING`]. Only the first of its
    /// levels counts. After drawing into it, tell the scene with [`Self::texture_has_changed`].
    ///
    /// The scene keeps it, so the caller may let go of it at any time. But if somebody
    /// [destroys](wgpu::Texture::destroy) it, nothing can be drawn until the scene gets another one
    /// with [`Self::set_texture_of`], and until then drawing ends with [`Error::Device`].
    pub fn add_texture_of(&mut self, texture: &wgpu::Texture) -> Result<TextureId, Error> {
        check_room(&self.textures, 1)?;
        let view = texture::view_of(&self.gpu, texture)?;
        self.changed(false);
        Ok(TextureId(self.textures.add(Shared::new(view))))
    }

    /// Changes the texture for everything that uses it. When this fails, the scene stays as
    /// it was.
    pub fn set_texture(&mut self, id: TextureId, texture: &Texture) -> Result<(), Error> {
        self.check_texture(id)?;
        let view = texture.upload(&self.gpu)?;
        self.replace_texture(id, view);
        Ok(())
    }

    /// Like [`Self::set_texture`], for one that the caller has made, see [`Self::add_texture_of`].
    /// For example after its window has got another size.
    pub fn set_texture_of(&mut self, id: TextureId, texture: &wgpu::Texture) -> Result<(), Error> {
        self.check_texture(id)?;
        let view = texture::view_of(&self.gpu, texture)?;
        self.replace_texture(id, view);
        Ok(())
    }

    fn check_texture(&self, id: TextureId) -> Result<(), SceneError> {
        let texture = self.textures.get(id.0);
        texture.map(drop).ok_or(SceneError::Unknown("texture"))
    }

    fn replace_texture(&mut self, id: TextureId, view: wgpu::TextureView) {
        let shared = self.textures.get_mut(id.0).expect("it was just there");
        shared.thing = view;
        self.changed(false);
        self.content_changed(id);
    }

    /// Somebody has drawn into a texture that the scene got with [`Self::add_texture_of`]. Pictures
    /// that show it start over, and a sky with it finds out again where it is bright.
    ///
    /// The commands that draw into it have to be handed in before the scene is drawn the next time.
    pub fn texture_has_changed(&mut self, id: TextureId) -> Result<(), SceneError> {
        self.check_texture(id)?;
        self.content_changed(id);
        Ok(())
    }

    fn content_changed(&mut self, id: TextureId) {
        let used = self.materials.things.iter().any(|(_, shared)| {
            let network = &shared.thing.material.network;
            shared.users > 0 && network.textures().any(|texture| texture == id)
        });
        if used {
            // The card reads it where it is, so there is nothing to prepare.
            self.version = new_version();
        }
        let mut is_in_the_sky = false;
        for (_, stored) in self.lights.iter_mut() {
            if stored.light.picture() == Some(id) {
                stored.forget_sky_tables(&mut self.textures);
                is_in_the_sky = true;
            }
        }
        if is_in_the_sky {
            self.lights_changed = true;
            self.changed(true);
        }
    }

    pub fn remove_texture(&mut self, id: TextureId) -> Result<(), SceneError> {
        self.textures.remove_unused(id.0, "texture")?;
        self.changed(false);
        Ok(())
    }

    /// When this fails, the scene stays as it was.
    pub fn add_material(&mut self, material: Material) -> Result<MaterialId, Error> {
        let stored = self.store_material(material)?;
        self.changed(false);
        Ok(MaterialId(self.materials.add(Shared::new(stored))))
    }

    /// Changes the material of every object that has it. When this fails, the scene stays as
    /// it was.
    pub fn set_material(&mut self, id: MaterialId, material: Material) -> Result<(), Error> {
        let before = self.material(id).ok_or(SceneError::Unknown("material"))?;
        if *before == material {
            return Ok(());
        }
        let [glowed, glows] = [before, &material].map(Material::glow_kind);
        let [was, is] = [before, &material].map(Material::way_through);
        let [had_inside, has_inside] = [before, &material].map(Material::has_inside);
        let stored = self.store_material(material)?;
        let shared = self.materials.change(id.0).expect("it was just there");
        let before = std::mem::replace(&mut shared.thing, stored);
        let used = shared.users > 0;
        if used {
            self.glow_changed(glowed, glows);
            self.insides_changed(had_inside, has_inside);
            if was != is {
                self.moved.add_all();
            }
        }
        self.forget_material(before);
        self.changed(used);
        Ok(())
    }

    pub fn material(&self, id: MaterialId) -> Option<&Material> {
        let shared = self.materials.things.get(id.0)?;
        Some(&shared.thing.material)
    }

    pub fn remove_material(&mut self, id: MaterialId) -> Result<(), SceneError> {
        let material = self.materials.things.remove_unused(id.0, "material")?;
        self.forget_material(material);
        self.changed(false);
        Ok(())
    }

    /// Puts the network of a material on the card.
    fn store_material(&mut self, material: Material) -> Result<StoredMaterial, Error> {
        material.check()?;
        let is_gone = |texture: TextureId| self.textures.get(texture.0).is_none();
        if material.network.textures().any(is_gone) {
            return Err(SceneError::Unknown("texture").into());
        }
        let names = &mut self.geometry.names;
        let rows = material.network.rows(|name| names.number_of(name))?;
        let hole_steps = rows.holes.len();
        let rows = [rows.look, rows.holes].concat();
        let steps = self.steps.add(&self.gpu, &rows)?;
        for texture in material.network.textures() {
            self.textures.count_users(texture.0, 1);
        }
        Ok(StoredMaterial {
            material,
            steps,
            hole_steps,
        })
    }

    fn forget_material(&mut self, stored: StoredMaterial) {
        self.steps.remove(stored.steps);
        for texture in stored.material.network.textures() {
            self.textures.count_users(texture.0, -1);
        }
    }

    pub fn add_object(&mut self, object: Object) -> Result<ObjectId, SceneError> {
        self.check(&object)?;
        self.count_users(&object, 1);
        let role = Role::default();
        self.roles.add(&role);
        let stored = StoredObject { object, role };
        self.glow_changed(None, self.glow_kind(&stored));
        self.insides_changed(false, self.has_inside(&object));
        self.changed(true);
        let key = self.objects.add(stored);
        self.moved.add(key.index);
        Ok(ObjectId(key))
    }

    /// Moves an object, or gives it another shape or material. It keeps its name and its role.
    pub fn set_object(&mut self, id: ObjectId, object: Object) -> Result<(), SceneError> {
        let before = *self.stored(id)?;
        self.check(&object)?;
        if before.object != object {
            self.count_users(&object, 1);
            self.count_users(&before.object, -1);
            let [was, is] = [before.object.material, object.material]
                .map(|material| way_through(&self.materials, material));
            if (before.object.shape, before.object.to_world, was)
                != (object.shape, object.to_world, is)
            {
                self.moved.add(id.0.index);
            }
            let now = StoredObject { object, ..before };
            self.glow_changed(self.glow_kind(&before), self.glow_kind(&now));
            self.insides_changed(self.has_inside(&before.object), self.has_inside(&object));
            *self.objects.change(id.0).expect("it was just there") = now;
            self.changed(true);
        }
        Ok(())
    }

    fn stored(&self, id: ObjectId) -> Result<&StoredObject, SceneError> {
        self.objects
            .things
            .get(id.0)
            .ok_or(SceneError::Unknown("object"))
    }

    pub fn object(&self, id: ObjectId) -> Option<&Object> {
        Some(&self.objects.things.get(id.0)?.object)
    }

    /// Placed render objects. Each placement counts, including separate
    /// pieces of one mesh that use different materials. Lights do not.
    pub fn object_count(&self) -> usize {
        self.objects.things.len()
    }

    /// Triangles actually placed for one object, after any upstream processing.
    /// Round curves have none.
    pub fn triangle_count(&self, id: ObjectId) -> Option<usize> {
        let shape = self.object(id)?.shape;
        Some(self.shapes.things.get(shape.0)?.thing.triangles.len())
    }

    /// Says who sees an object, and what it is in front of. It has the default until then.
    pub fn set_role(&mut self, id: ObjectId, role: Role) -> Result<(), SceneError> {
        let before = *self.stored(id)?;
        if before.role != role {
            self.roles.add(&role);
            self.roles.remove(&before.role);
            self.moved.add(id.0.index);
            let now = StoredObject { role, ..before };
            self.glow_changed(self.glow_kind(&before), self.glow_kind(&now));
            *self.objects.change(id.0).expect("it was just there") = now;
            self.changed(true);
        }
        Ok(())
    }

    pub fn role(&self, id: ObjectId) -> Option<&Role> {
        Some(&self.objects.things.get(id.0)?.role)
    }

    pub fn remove_object(&mut self, id: ObjectId) -> Result<(), SceneError> {
        let gone = self.objects.things.remove(id.0);
        let stored = gone.ok_or(SceneError::Unknown("object"))?;
        self.count_users(&stored.object, -1);
        self.roles.remove(&stored.role);
        self.moved.add(id.0.index);
        self.glow_changed(self.glow_kind(&stored), None);
        self.insides_changed(self.has_inside(&stored.object), false);
        self.changed(true);
        Ok(())
    }

    fn check(&self, object: &Object) -> Result<(), SceneError> {
        if self.shapes.things.get(object.shape.0).is_none() {
            return Err(SceneError::Unknown("shape"));
        }
        if self.materials.things.get(object.material.0).is_none() {
            return Err(SceneError::Unknown("material"));
        }
        if !is_usable(&object.to_world) {
            return Err(SceneError::Flattened);
        }
        Ok(())
    }

    fn count_users(&mut self, object: &Object, by: isize) {
        self.shapes.things.count_users(object.shape.0, by);
        self.materials.things.count_users(object.material.0, by);
    }

    pub fn add_light(&mut self, light: Light) -> Result<LightId, SceneError> {
        if self.lights.len() == MOST_LIGHTS {
            return Err(SceneError::TooMany("16,384 lights"));
        }
        self.check_light(&light)?;
        self.count_light(&light, 1);
        let stored = StoredLight {
            light,
            sky_tables: None,
        };
        self.lights_changed = true;
        self.changed(true);
        Ok(LightId(self.lights.add(stored)))
    }

    pub fn set_light(&mut self, id: LightId, light: Light) -> Result<(), SceneError> {
        let before = *self.light(id).ok_or(SceneError::Unknown("light"))?;
        self.check_light(&light)?;
        if before != light {
            self.count_light(&light, 1);
            self.count_light(&before, -1);
            let stored = self.lights.get_mut(id.0).expect("it was just there");
            stored.light = light;
            if before.picture() != light.picture() {
                stored.forget_sky_tables(&mut self.textures);
            }
            self.lights_changed = true;
            self.changed(true);
        }
        Ok(())
    }

    pub fn light(&self, id: LightId) -> Option<&Light> {
        Some(&self.lights.get(id.0)?.light)
    }

    pub fn remove_light(&mut self, id: LightId) -> Result<(), SceneError> {
        let gone = self.lights.remove(id.0);
        let mut stored = gone.ok_or(SceneError::Unknown("light"))?;
        stored.forget_sky_tables(&mut self.textures);
        self.count_light(&stored.light, -1);
        self.lights_changed = true;
        self.changed(true);
        Ok(())
    }

    fn check_light(&self, light: &Light) -> Result<(), SceneError> {
        light.check()?;
        match light.picture() {
            Some(picture) if self.textures.get(picture.0).is_none() => {
                Err(SceneError::Unknown("texture"))
            }
            _ => Ok(()),
        }
    }

    fn count_light(&mut self, light: &Light, by: isize) {
        if let Some(picture) = light.picture() {
            self.textures.count_users(picture.0, by);
        }
    }

    /// Tells every dome which of its directions to choose.
    fn weigh_domes(&mut self) -> Result<(), Error> {
        for (_, stored) in self.lights.iter_mut() {
            let Some(picture) = stored.light.picture() else {
                continue;
            };
            if stored.sky_tables.is_none() {
                check_room(&self.textures, 2)?;
                let picture = self.textures.get(picture.0);
                let picture = picture.expect("what a light uses stays in the scene");
                let tables = self.common.sky_tables(&self.gpu, &picture.thing)?;
                stored.sky_tables = Some(SkyTables {
                    chances: self.textures.add(Shared::new(tables.chances)),
                    facings: self.textures.add(Shared::new(tables.facings)),
                });
            }
        }
        Ok(())
    }

    /// Without one it is black.
    pub fn set_sky(&mut self, sky: Sky) -> Result<(), SceneError> {
        if !sky.light.is_finite() || !sky.backdrop.is_none_or(Vec3::is_finite) {
            return Err(SceneError::NotFinite {
                what: "the colors of the sky".into(),
            });
        }
        if self.sky != sky {
            self.sky = sky;
            self.changed(true);
        }
        Ok(())
    }

    /// Whether something in it lights other things: a light, the sky, or an object that may glow.
    /// Without any of them, all but artwork is black.
    pub fn has_light(&self) -> bool {
        let mut objects = self.objects.things.iter();
        self.lights.len() > 0
            || self.sky.light != Vec3::ZERO
            || objects.any(|(_, object)| self.emission(object).is_some())
    }

    /// How many places the tables of objects and of lights have, the empty ones included.
    pub(crate) fn places(&self) -> [usize; 2] {
        [self.objects.things.places(), self.lights.places()]
    }

    /// Different after every change that can be seen, and in every scene. So pictures
    /// know when to start over, and a host knows when there is something to draw.
    pub fn version(&self) -> u64 {
        self.version
    }

    /// Things can be prepared unseen, as long as no object uses them.
    fn changed(&mut self, seen: bool) {
        if seen {
            self.version = new_version();
        }
        self.bound = None;
        self.demands = None;
    }

    /// What the materials of all objects need to be drawn as they are.
    pub(crate) fn demands(&mut self) -> Demands {
        let glow = self.glow_kinds();
        *self.demands.get_or_insert_with(|| {
            let mut demands = Demands {
                roles: self.roles.hide_something(),
                orders: self.roles.have_orders(),
                glow,
                ..Default::default()
            };
            for (_, shared) in self.materials.things.iter() {
                if shared.users > 0 {
                    let material = &shared.thing.material;
                    demands.kinds.insert(Kind::of(material));
                    demands.holes |= material.has_holes();
                    demands.touch |= material.way_through() != WayThrough::Closed;
                    demands.insides |= material.has_inside();
                    if material.is_cloudy() {
                        demands.kinds.insert(Kind::Cloud);
                    }
                    if material.has_skin() {
                        demands.skin = true;
                        demands.kinds.insert(Kind::Exit);
                    }
                }
            }
            demands
        })
    }

    /// Whether a renderer that uses `gpu` has made it.
    pub(crate) fn is_from(&self, gpu: &Gpu) -> bool {
        self.gpu.is_same(gpu)
    }

    /// Brings the graphics card's copy up to date, for a camera at `eye`. What is not `ready`
    /// looks simpler than it is.
    pub(crate) fn bind(&mut self, eye: DVec3, ready: Demands) -> Result<Bound, Error> {
        let losses = self.gpu.losses();
        if self.losses != losses {
            // It is on its way again. But shapes may have been prepared for the search and
            // pictures drawn without it.
            self.losses = losses;
            self.tracer.prepare_again();
            self.moved.add_all();
            self.changed(true);
        }
        let demands = self.demands();
        if self.ready != ready {
            let seen = demands.and(self.ready) != demands.and(ready);
            self.changed(seen);
            if self.ready.glow != ready.glow {
                self.glowing_changed = true;
                self.lights_changed = true;
            }
            self.ready = ready;
            self.materials.all_changed();
        }
        let origin = match self.origin {
            Some(origin) if origin.distance(eye) <= FARTHEST_ORIGIN => origin,
            _ => {
                self.origin = Some(eye);
                self.objects.all_changed();
                self.moved.add_all();
                self.lights_changed = true;
                self.bound = None;
                eye
            }
        };
        if let Some(bound) = &self.bound {
            return Ok(bound.clone());
        }
        self.weigh_domes()?;
        let to_world = |object: &Object| {
            let mut moved = object.to_world;
            moved.translation -= origin;
            Affine3A::from(moved.as_affine3())
        };
        let glowing = if self.lights_changed {
            self.all_that_glows(to_world)?
        } else {
            Vec::new()
        };
        let gpu = &self.gpu;
        let ranks = self.roles.ranks();
        if self.ranks != ranks {
            self.ranks = ranks;
            self.moved.add_all();
        }
        let placements = Placements {
            end: self.objects.things.places() as u32,
            at: &|number| {
                let (_, stored) = self.objects.things.at(number as usize)?;
                let way = way_through(&self.materials, stored.object.material);
                Some(Placement {
                    shape: stored.object.shape.0.index,
                    to_world: to_world(&stored.object),
                    role: self.ranks.word(&stored.role, way),
                })
            },
        };
        let moved = self.moved.take();
        self.tracer
            .place(gpu, &self.geometry, &placements, moved.as_deref())?;
        self.shapes.upload(gpu, |_, shape| shape.thing.row)?;
        self.materials.upload(gpu, |_, shared| {
            let StoredMaterial {
                material,
                steps,
                hole_steps,
            } = &shared.thing;
            let kind = ready.kinds.or_matte(Kind::of(material));
            MaterialRow::new(&material.settings, steps, *hole_steps, kind)
        })?;
        self.objects.upload(gpu, |key, stored| {
            let StoredObject { object, role } = stored;
            let glow = self
                .glowing
                .binary_search_by_key(&key.index, |key| key.index);
            let glow = glow.map_or(0, |number| number as u32 + 1);
            ObjectRow {
                to_world: rows(&to_world(object)),
                shape: object.shape.0.index,
                material: object.material.0.index,
                serial: key.serial,
                role_and_glow: role.word_with(glow),
            }
        })?;
        if self.lights_changed {
            let first_lamp = glowing.len();
            let mut sources = glowing;
            let lamps = (0..).zip(self.lights.iter());
            sources.extend(lamps.map(|(row, (_, stored))| Source::of(&stored.light, row, origin)));
            let tree = LightTree::over(sources);
            let nodes = &mut self.geometry.light_nodes;
            nodes.remove(std::mem::take(&mut self.light_tree.0));
            let room = nodes.make_room(gpu, tree.nodes.len())?;
            let tree = tree.after(room.start);
            nodes.write(gpu, room.start, &tree.nodes);
            self.light_tree = (room, tree.first_far);
            let rows: Vec<_> = (self.lights.iter().zip(&tree.leaves[first_lamp..]))
                .map(|((key, stored), &leaf)| {
                    LightRow::new(key, &stored.light, stored.sky_tables, origin).with_leaf(leaf)
                })
                .collect();
            let rows: &[Piece] = bytemuck::cast_slice(&rows);
            const FIRST: usize = size_of::<SurroundingsRow>() / size_of::<Piece>();
            self.surroundings.resize(gpu, FIRST + rows.len())?;
            self.surroundings.write(gpu, FIRST, rows);
            self.lights_changed = false;
        }
        let kinds = demands.kinds.iter();
        let mut kinds: Kinds = kinds.map(|kind| ready.kinds.or_matte(kind)).collect();
        // One of the programs that run anyway.
        let kind_of_nothing = kinds.iter().next().unwrap_or(Kind::Matte);
        kinds.insert(kind_of_nothing);
        let surroundings = SurroundingsRow {
            sky: self.sky.light.into(),
            kind_of_nothing: kind_of_nothing as u32,
            backdrop: self.sky.backdrop.unwrap_or(NO_BACKDROP).into(),
            first_light_node: self.light_tree.0.start as u32,
            zero: (-origin).as_vec3().into(),
            light_nodes_end: self.light_tree.0.end as u32,
            first_far: self.light_tree.1,
            padding: [0; 3],
        };
        self.surroundings
            .write(gpu, 0, bytemuck::cast_slice(&[surroundings]));
        let buffers = [
            self.geometry.points.buffer(),
            self.geometry.triangles.buffer(),
            self.geometry.words.buffer(),
            self.shapes.rows.buffer(),
            self.objects.rows.buffer(),
            self.materials.rows.buffer(),
            self.steps.buffer(),
            self.surroundings.buffer(),
            self.geometry.light_nodes.buffer(),
        ];
        let textures = (0..self.textures.places())
            .map(|index| self.textures.at(index).map(|(_, shared)| &shared.thing));
        // The host may have destroyed a texture of its own.
        let tables = gpu.checked("the scene", || self.common.bind(gpu, buffers, textures))?;
        let bound = Bound {
            origin,
            search: self.tracer.bind_group(gpu),
            tables,
            objects: self.objects.rows.buffer().clone(),
            shapes: self.shapes.rows.buffer().clone(),
            moment: self.geometry.moment(),
            kinds,
            insides: if demands.and(ready).insides {
                self.boxes_of_insides()
            } else {
                Arc::default()
            },
            skin: demands.and(ready).skin,
            touch: demands.and(ready).touch,
        };
        self.bound = Some(bound.clone());
        Ok(bound)
    }

    fn has_inside(&self, object: &Object) -> bool {
        let material = self.materials.things.get(object.material.0);
        let material = material.expect("what an object uses stays in the scene");
        material.thing.material.has_inside()
    }

    /// Takes whether something had one before a change, and after it.
    fn insides_changed(&mut self, before: bool, now: bool) {
        if before != now {
            self.insides = None;
        }
    }

    fn boxes_of_insides(&mut self) -> Arc<[Bounds]> {
        let insides = self.insides.take().unwrap_or_else(|| {
            let objects = self.objects.things.iter();
            let insides = objects.filter(|(_, stored)| self.has_inside(&stored.object));
            insides.map(|(key, _)| ObjectId(key)).collect()
        });
        let bounds = insides.iter().map(|id| self.bounds_of(*id));
        let bounds =
            bounds.map(|bounds| bounds.expect("without it, the list would be another one"));
        let boxes = bounds.collect();
        self.insides = Some(insides);
        boxes
    }

    /// Finishes [`Self::bind`]. The next pass in `encoder` has to be one that searches.
    pub(crate) fn record_changes(&mut self, encoder: &mut wgpu::CommandEncoder) {
        self.tracer.record_changes(encoder);
    }

    /// The card may have lost what [`Self::record_changes`] recorded.
    pub(crate) fn record_again(&mut self) {
        self.moved.add_all();
        self.bound = None;
    }
}

/// The search has to know this of every object.
fn way_through(
    materials: &Table<Shared<StoredMaterial>, MaterialRow>,
    id: MaterialId,
) -> WayThrough {
    let material = materials.things.get(id.0);
    let material = material.expect("what an object uses stays in the scene");
    material.thing.material.way_through()
}

impl StoredLight {
    fn forget_sky_tables(&mut self, textures: &mut Slots<Shared<wgpu::TextureView>>) {
        if let Some(SkyTables { chances, facings }) = self.sky_tables.take() {
            textures.remove(chances);
            textures.remove(facings);
        }
    }
}

/// Whether there is room for so many more textures.
fn check_room(textures: &Slots<Shared<wgpu::TextureView>>, more: usize) -> Result<(), SceneError> {
    if textures.len() + more > MOST_TEXTURES as usize {
        return Err(SceneError::TooMany("16,384 textures"));
    }
    Ok(())
}

/// A number no scene had before.
fn new_version() -> u64 {
    static LAST: AtomicU64 = AtomicU64::new(0);
    LAST.fetch_add(1, Ordering::Relaxed)
}

#[cfg(test)]
mod tests;
