//! The border to C++, where OpenUSD lives.
//!
//! C++ only asks Hydra and copies the answers. Everything here is still as the file has
//! it: its units, its axes, its words. What an answer means is decided in Rust, where it
//! can be tested without OpenUSD.

pub(crate) use ffi::*;
pub use ffi::{Hydra, Inspection, PrimInfo, Property};

#[cxx::bridge(namespace = "n3::hydra")]
mod ffi {
    /// What is different in a Hydra scene since the last time somebody asked.
    #[derive(Debug, Clone, Default)]
    struct Changes {
        /// These are gone, with everything below them. Something new can be there by now.
        gone: Vec<String>,
        /// What is new or different. The first time everything there is, in the order of the
        /// scene.
        changed: Vec<Change>,
        /// What OpenUSD said was wrong with the scene while it went through it. Empty when
        /// all went well.
        complaints: String,
    }

    /// Something that is new or different.
    #[derive(Debug, Clone, Default)]
    struct Change {
        path: String,
        /// It was not there before, or not in this way.
        is_new: bool,
        about: Topics,
    }

    /// Which questions about a thing have to be asked again.
    #[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
    struct Topics {
        /// [`Hydra::prim`].
        prim: bool,
        /// [`Hydra::mesh`], [`Hydra::curves`] or [`Hydra::solid`].
        shape: bool,
        /// [`Hydra::primvars`].
        primvars: bool,
        /// [`Hydra::topology`].
        topology: bool,
        /// [`Hydra::shown`].
        shown: bool,
        /// [`Hydra::steps`].
        steps: bool,
        /// [`Hydra::light`].
        light: bool,
        /// [`Hydra::camera`].
        camera: bool,
        /// [`Hydra::render_settings`].
        settings: bool,
        /// [`Hydra::networks`].
        material: bool,
        /// [`Hydra::faces`].
        faces: bool,
        /// [`Hydra::bones`].
        bones: bool,
    }

    /// One entry of the Hydra scene: a shape, a light, a camera, a group.
    #[derive(Debug, Clone, Default, PartialEq)]
    struct Prim {
        /// Where Hydra keeps it. Parts of things that are copied have invented paths here.
        path: String,
        /// Hydra's word for what it is, such as `mesh` or `rectLight`. Empty for a group.
        kind: String,
        /// Where it is in the USD file. For a part of a native instance this is only the
        /// path inside the instance. Empty for things Hydra made up.
        source: String,
        /// Row by row and meant for row vectors, as USD writes matrices. Leads to the
        /// world, or to the prototype when this is part of one.
        matrix: [f64; 16],
        visible: bool,
        purpose: String,
        /// Where Hydra keeps the material that is bound to it. Empty without one.
        material: String,
        /// It is a light, or a shape that is one as well.
        gives_light: bool,
        /// Who makes copies of it. Hydra allows several; USD files give one at most.
        instancers: Vec<String>,
        /// For each of them, the prototype this is part of.
        prototypes: Vec<String>,
        /// What OpenUSD complains about when it is asked for all this. What it then answers
        /// is wrong. Empty when all is well.
        problem: String,
    }

    /// Numbers that belong to a shape or to copies, and how they are spread.
    #[derive(Debug, Clone, Default)]
    struct Values {
        numbers: Vec<f32>,
        /// How many numbers make one value, from one to four.
        width: usize,
        /// USD's word: `constant`, `uniform`, `varying`, `vertex` or `faceVarying`. For
        /// values that belong to copies, `instance`. Empty when there are no values.
        spread: String,
        /// The name USD has for the space of colors. Empty when nothing is said.
        color_space: String,
    }

    #[derive(Debug, Clone, Default)]
    struct Curves {
        counts: Vec<i32>,
        indices: Vec<i32>,
        kind: String,
        basis: String,
        wrap: String,
    }

    #[derive(Debug, Clone, Default)]
    struct Mesh {
        /// Corners of each face.
        counts: Vec<i32>,
        /// The point at each corner, face after face.
        corners: Vec<i32>,
        /// Faces that are left out.
        holes: Vec<i32>,
        left_handed: bool,
        /// How the faces are smoothed: `none`, `catmullClark`, `loop` or `bilinear`.
        smoothing: String,
        rules: Rules,
        /// Somebody wants to see the cage, and not the smooth surface it stands for.
        shows_cage: bool,
    }

    /// The finer points of smoothing, for meshes that are smoothed.
    #[derive(Debug, Clone, Default)]
    struct Rules {
        /// What happens at the outline of an open mesh: `none`, `edgeOnly` or
        /// `edgeAndCorner`.
        boundary: String,
        /// Where `faceVarying` values are not smoothed: `none`, `cornersOnly`,
        /// `cornersPlus1`, `cornersPlus2`, `boundaries` or `all`.
        face_varying: String,
        /// How triangles become smooth among other faces: `catmullClark` or `smooth`.
        triangles: String,
        /// Points that stay sharp, and how much. Ten is sharp for good.
        corners: Vec<i32>,
        corner_sharpness: Vec<f32>,
        /// Edges that stay sharp, as chains of points, one after the other.
        creases: Vec<i32>,
        /// How many points each chain has.
        crease_lengths: Vec<i32>,
        /// One number for each chain, or one for each edge.
        crease_sharpness: Vec<f32>,
    }

    /// A mesh that is only the cage of a smooth surface. OpenSubdiv trusts it, so all lists
    /// have to fit each other.
    struct Cage<'a> {
        /// Three or more for every face.
        counts: &'a [i32],
        corners: &'a [i32],
        holes: &'a [i32],
        left_handed: bool,
        /// USD's words, from [`Mesh::smoothing`] and [`Rules`].
        scheme: &'a str,
        boundary: &'a str,
        face_varying: &'a str,
        triangles: &'a str,
        sharp_points: &'a [i32],
        point_sharpness: &'a [f32],
        /// Two points each.
        sharp_edges: &'a [i32],
        edge_sharpness: &'a [f32],
        /// For each point of the cage, `smooth_width` numbers that become a smooth surface.
        /// The first three are its place.
        smooth: &'a [f32],
        smooth_width: usize,
        /// The same for numbers that stay linear on each face.
        linear: &'a [f32],
        linear_width: usize,
        by_corner: Vec<ByCorner>,
        /// How far the triangles may be from the surface, in the unit of the points.
        off: f64,
        /// How far the normals on them may be from those of the surface, as an angle. Pieces of
        /// an edge shorter than `seen` may be off by more.
        turned: f64,
        seen: f64,
        /// How often each edge is cut at least.
        least: i32,
        /// How many triangles it may become, unless the least is more already.
        most: usize,
    }

    /// Numbers that belong to the corners of faces.
    #[derive(Debug, Clone, Default)]
    struct ByCorner {
        /// How many numbers make one value.
        width: usize,
        /// For each corner of the cage, which value it has. Neighbors that share a value are
        /// smooth across their edge. Empty when there is one value for each corner.
        places: Vec<i32>,
        numbers: Vec<f32>,
    }

    /// Triangles on a smooth surface.
    #[derive(Debug, Clone, Default)]
    struct Finer {
        /// The point at each corner, three for each triangle.
        corners: Vec<i32>,
        /// For each triangle the face of the cage that it is a part of.
        faces: Vec<u32>,
        /// Like [`Cage::smooth`] and [`Cage::linear`], for the new points. Where the surface
        /// is sharp there is one point for each side.
        smooth: Vec<f32>,
        linear: Vec<f32>,
        /// Three numbers for each point: a direction of length one, or zero where there is
        /// none.
        normals: Vec<f32>,
        by_corner: Vec<ByCorner>,
        /// So many of [`Cage::sharp_edges`] are not edges of a face.
        lost_edges: usize,
    }

    /// The bones and blend shapes that move a mesh or a solid.
    #[derive(Debug, Clone, Default)]
    struct Bones {
        /// What does not fit together about them, or cannot be shown yet.
        wrong: Vec<String>,
        /// Where the animation is that moves them. Empty when there is none.
        animation: String,
    }

    /// The numbers of a sphere, cube, cylinder, cone, capsule or plane. Those that the
    /// kind does not have are zero.
    #[derive(Debug, Clone, Default)]
    struct Solid {
        /// Edge length of a cube.
        size: f64,
        height: f64,
        /// At the end the axis points to.
        radius_top: f64,
        radius_bottom: f64,
        width: f64,
        length: f64,
        /// `X`, `Y` or `Z`.
        axis: String,
    }

    /// What an instancer makes copies of.
    #[derive(Debug, Clone, Default)]
    struct Topology {
        prototypes: Vec<Prototype>,
        /// For native instances, where Hydra keeps each one. Empty for a point instancer.
        instances: Vec<String>,
    }

    #[derive(Debug, Clone, Default)]
    struct Prototype {
        /// Where Hydra keeps it, or would keep it.
        path: String,
        /// The places of its copies in the lists of the instancer, shown or not.
        entries: Vec<u32>,
    }

    #[derive(Debug, Clone, Default)]
    struct Light {
        color: [f32; 3],
        /// Like [`Values::color_space`].
        color_space: String,
        intensity: f32,
        exposure: f32,
        use_temperature: bool,
        /// In kelvin.
        temperature: f32,
        normalize: bool,
        /// Of a rectangle.
        width: f32,
        height: f32,
        /// Of a sphere, disk or cylinder.
        radius: f32,
        /// Of a cylinder.
        length: f32,
        /// How wide a distant light looks, in degrees.
        angle: f32,
        /// From the axis to the edge, in degrees. 180 when the light has no cone.
        cone_angle: f32,
        cone_softness: f32,
        focus: f32,
        focus_tint: [f32; 3],
        /// Like [`Values::color_space`].
        focus_tint_space: String,
        seen_by_camera: bool,
        /// For a dome, turned before its own matrix.
        dome_matrix: [f64; 16],
        /// The picture that it shines with: where it was found, or what the scene says about it
        /// when it was not found. Empty without one.
        picture: String,
        picture_is_found: bool,
        /// Like [`Values::color_space`].
        picture_space: String,
        /// USD's word for how the picture of a dome is laid out.
        picture_format: String,
        /// The rest is only read to say what is not shown.
        ies_profile: String,
        diffuse: f32,
        specular: f32,
        casts_shadows: bool,
        /// Its shadows have a color, or end somewhere.
        changes_shadows: bool,
        /// It lights or shades only some objects.
        links_objects: bool,
        filters: usize,
        portals: usize,
    }

    /// Lengths are in scene units, the lens numbers too.
    #[derive(Debug, Clone, Default)]
    struct Camera {
        orthographic: bool,
        horizontal_aperture: f32,
        vertical_aperture: f32,
        horizontal_offset: f32,
        vertical_offset: f32,
        focal_length: f32,
        near: f32,
        far: f32,
        /// What the exposure settings multiply the picture by.
        exposure: f32,
        /// How often the opening of the lens fits into the focal length.
        f_stop: f32,
        focus_distance: f32,
        /// In frames, counted from the one that is shown.
        shutter_open: f64,
        shutter_close: f64,
        /// The rest is only read to say what is not shown.
        clipping_planes: usize,
        lens_distortion: String,
    }

    #[derive(Debug, Clone, Default)]
    struct RenderSettings {
        /// Empty when the scene names no render settings.
        path: String,
        /// The path in the USD file, not in Hydra.
        camera: String,
        width: i32,
        height: i32,
        /// The rest is only read to say what is not shown.
        ///
        /// USD's word for what to do when the camera and the picture have other proportions.
        conform: String,
        pixel_aspect_ratio: f32,
        data_window: [f32; 4],
        products: usize,
        purposes: Vec<String>,
        /// Which materials to prefer. The empty word stands for those without a purpose.
        material_purposes: Vec<String>,
        color_space: String,
    }

    /// What a material does, as nodes that hand their results on to others.
    #[derive(Debug, Clone, Default)]
    struct Network {
        /// Which renderers understand it: `mtlx` for those that know MaterialX. Empty when
        /// all of them do.
        renderers: String,
        nodes: Vec<Node>,
        /// `surface`, `displacement` and `volume`, each connected to a node.
        results: Vec<Input>,
    }

    #[derive(Debug, Clone, Default)]
    struct Node {
        /// Its path from the material on.
        name: String,
        /// What it does, such as `UsdPreviewSurface`.
        identifier: String,
        /// Those that the file says something about.
        inputs: Vec<Input>,
    }

    /// What goes into a node: something from another node, numbers, a word or a file.
    #[derive(Debug, Clone, Default)]
    struct Input {
        name: String,
        /// The name of the other node, and of its result. Both are empty without a connection.
        node: String,
        result: String,
        /// How many more nodes it is connected to.
        others: usize,
        /// Row by row for a matrix, meant for row vectors.
        numbers: Vec<f32>,
        word: String,
        /// Where a file was found, or what the scene says about it when it was not found.
        file: String,
        is_found: bool,
        /// Like [`Values::color_space`], for colors and files.
        color_space: String,
        /// OpenUSD's word for something that is none of these. Empty otherwise.
        unknown: String,
    }

    /// One of the files that make up a picture of several tiles.
    #[derive(Debug, Clone, Default)]
    struct Tile {
        path: String,
        /// Four digits, counted from 1001 at the lower left.
        number: String,
    }

    /// One prim in the composed USD namespace, including instance proxies.
    #[derive(Debug, Clone, PartialEq, Eq)]
    struct PrimInfo {
        path: String,
        /// The USD type name, empty for an untyped prim.
        type_name: String,
        active: bool,
        has_children: bool,
        instance: bool,
        proxy: bool,
    }

    /// A display value in the file's units, at the current time.
    #[derive(Debug, Clone, PartialEq, Eq)]
    struct Property {
        name: String,
        /// The USD value type for an attribute, or `rel` for a relationship.
        type_name: String,
        /// A summary for arrays, which can be larger than the rest of the stage.
        value: String,
        /// Where the value came from, e.g. time samples or a schema fallback.
        source: String,
    }

    /// Composed USD information independent of whether the renderer draws this prim.
    #[derive(Debug, Clone, PartialEq, Eq)]
    struct Inspection {
        prim: PrimInfo,
        /// Computed visibility, empty for a prim without visibility semantics.
        visibility: String,
        /// Resolved all-purpose material and the relationship that bound it, if any.
        material: String,
        binding: String,
        /// Authored properties and camera and light defaults.
        properties: Vec<Property>,
    }

    /// Before subdivision, face cutting, and material splitting.
    struct SourceMesh {
        prim: String,
        copy_id: i64,
        points: Vec<f32>,
        mesh: Mesh,
    }

    /// The animation of a file. The first and the last one are the same when there is none.
    #[derive(Debug, Clone, Copy)]
    struct Frames {
        first: f64,
        last: f64,
        a_second: f64,
        /// How many of a second are meant to be seen.
        pictures_a_second: f64,
    }

    /// Something OpenUSD could not put together, such as a file that is not there.
    #[derive(Debug, Clone)]
    struct Problem {
        path: String,
        text: String,
    }

    extern "Rust" {
        // C++ can only add to a Rust list one by one, so long lists are copied here.
        fn bools(values: &[bool]) -> Vec<bool>;
        fn ints(values: &[i32]) -> Vec<i32>;
        fn floats(values: &[f32]) -> Vec<f32>;
        fn places(values: &[i32]) -> Vec<u32>;
    }

    unsafe extern "C++" {
        include!("n3-hydra/src/files.h");
        include!("n3-hydra/src/hydra.h");
        include!("n3-hydra/src/smooth.h");
        include!("n3-hydra/src/watch.h");
        include!("n3-hydra/src/stage.h");

        /// A Hydra scene, from a USD file or from a program that hosts us.
        type Hydra;

        fn watch(&self) -> UniquePtr<Watch>;
        /// Whether these are two handles of one scene.
        fn is_same(&self, other: &Hydra) -> bool;

        /// What there is at a path. A group without anything when there is nothing.
        fn prim(&self, path: &str) -> Prim;
        fn mesh(&self, path: &str) -> Result<Mesh>;
        fn curves(&self, path: &str) -> Result<Curves>;
        fn solid(&self, path: &str) -> Result<Solid>;
        fn primvars(&self, path: &str, names: &[&str]) -> Result<UniquePtr<Primvars>>;
        /// What moves a mesh or a solid. Its primvars are already where that takes them.
        fn bones(&self, path: &str) -> Result<Bones>;
        /// What does not fit together about an animation of bones and blend shapes. It can be
        /// something else in the next frame.
        fn wrong_about_animation(&self, path: &str) -> Result<Vec<String>>;
        fn topology(&self, instancer: &str) -> Result<Topology>;
        /// For each copy whether it is shown. Empty when all are.
        fn shown(&self, instancer: &str) -> Result<Vec<bool>>;
        fn steps(&self, instancer: &str) -> Result<UniquePtr<Steps>>;
        fn light(&self, path: &str) -> Result<Light>;
        fn camera(&self, path: &str) -> Result<Camera>;
        fn render_settings(&self) -> Result<RenderSettings>;
        /// All that a material has. There is at most one for the same renderers.
        fn networks(&self, material: &str) -> Result<Vec<Network>>;
        /// The faces of a mesh that a part of it stands for. Refuses parts that are not made
        /// of faces.
        fn faces(&self, part: &str) -> Result<Vec<i32>>;
    }

    unsafe extern "C++" {
        /// Notes what changes in a Hydra scene, until somebody asks.
        type Watch;

        fn changes(self: Pin<&mut Watch>) -> Result<Changes>;
    }

    unsafe extern "C++" {
        /// Values that belong to a thing, by their names. As long as the scene has the same
        /// ones, holding on to them costs no memory.
        type Primvars;

        /// Also when neither has a value of this name.
        fn same(&self, other: &Primvars, name: &str) -> bool;
        /// How many values there are.
        fn count(&self, name: &str) -> usize;
        /// The values as the scene has them. Refuses those that are not one to four numbers.
        fn values(&self, name: &str) -> Result<Values>;
        /// Which of the values in the file each of these is. Empty when the file does not say.
        fn indices(&self, name: &str) -> Vec<i32>;
    }

    unsafe extern "C++" {
        /// The lists that place the copies of a point instancer, where OpenUSD has them. A
        /// list is empty when nothing is said.
        type Steps;

        /// Three numbers for each copy.
        fn translations(&self) -> &[f32];
        fn scales(&self) -> &[f32];
        /// Like [`Prim::matrix`], one after the other.
        fn matrices(&self) -> &[f64];
        /// How many turns there are.
        fn turns(&self) -> usize;
        /// A quaternion as x, y, z, w.
        fn turn(&self, place: usize) -> Result<[f32; 4]>;
        /// All turns, only good for finding out which are different.
        fn turns_as_bytes(&self) -> &[u8];
    }

    unsafe extern "C++" {
        /// An open USD file.
        type Stage;

        /// The Hydra scene made from it. After [`Self::hand_on_changes`] it can be another
        /// one.
        fn hydra(&self) -> UniquePtr<Hydra>;
        fn meters_per_unit(&self) -> f64;
        /// `Y` or `Z`.
        fn up_axis(&self) -> String;
        /// What OpenUSD could not put together.
        fn problems(&self) -> Vec<Problem>;
        fn children(&self, path: &str) -> Result<Vec<PrimInfo>>;
        fn inspect(&self, path: &str) -> Result<Inspection>;
        fn source_mesh(&self, path: &str, copy: i64, inside: &str) -> Result<SourceMesh>;
        fn session_empty(&self) -> bool;

        fn frames(&self) -> Frames;
        /// Shows the scene at a frame of its animation. At first that is the file's first one.
        fn show_frame(self: Pin<&mut Stage>, frame: f64);
        /// For every [`Hydra`] from now on.
        fn show_cages(self: Pin<&mut Stage>);
        /// Tells Hydra what was changed about the file since the last time. OpenUSD can lose
        /// track of it. Then this makes a new Hydra scene.
        fn hand_on_changes(self: Pin<&mut Stage>) -> Result<()>;

        /// Where something is, like [`Prim::matrix`]. It leads to the file's world.
        fn to_world(&self, path: &str) -> Result<[f64; 16]>;
        /// The same for what is around something. Refuses what cannot be moved.
        fn parent_to_world(&self, path: &str) -> Result<[f64; 16]>;
        /// The last transform that [`Self::set_to_parent`] got for something. Nothing when there was
        /// none since [`Self::let_go`].
        fn placed(&self, path: &str) -> Vec<f64>;
        /// Puts something elsewhere in what is around it.
        fn set_to_parent(&self, path: &str, rows: [f64; 16]) -> Result<()>;
        /// Something is where the file has it again.
        fn let_go(&self, path: &str) -> Result<()>;
        /// The path of what moves when somebody wants something to move: the outermost native
        /// instance around it, the figure whose bones move it, or its own.
        fn whole(&self, path: &str) -> Result<String>;

        /// Lays a text in USD's own format over the file, in place of the last one. Tests
        /// change scenes with it.
        #[allow(dead_code)]
        fn overlay(self: Pin<&mut Stage>, text: &str) -> Result<()>;
        /// The same file with the same changes, opened as if for the first time, for tests.
        #[allow(dead_code)]
        fn again(&self) -> Result<UniquePtr<Stage>>;
    }

    unsafe extern "C++" {
        /// A file, wherever OpenUSD found it. It can be inside of another one.
        type File;

        fn bytes(&self) -> &[u8];
    }

    unsafe extern "C++" {
        /// Opens a file by a path that OpenUSD has found.
        fn open_file(path: &str) -> Result<UniquePtr<File>>;
        /// The tiles of a picture whose path has `<UDIM>` in place of their numbers.
        fn tiles(path: &str) -> Result<Vec<Tile>>;
        /// Where the files are that describe the nodes of MaterialX.
        fn materialx_folders() -> Result<Vec<String>>;
    }

    unsafe extern "C++" {
        /// Works out the smooth surface.
        fn smooth(cage: &Cage) -> Result<Finer>;
    }

    unsafe extern "C++" {
        fn open(path: &str) -> Result<UniquePtr<Stage>>;
        /// The color of a glowing body, linear Rec. 709, with a luminance of one.
        fn color_of_temperature(kelvin: f32) -> [f32; 3];
        /// Turns colors into linear Rec. 709. False when OpenUSD does not know the space.
        fn make_linear_rec709(colors: &mut [f32], from: &str) -> bool;
        /// Two numbers that tell apart everything that is not the same. `before` is the
        /// fingerprint of what comes before these bytes.
        fn fingerprint(bytes: &[u8], before: [u64; 2]) -> [u64; 2];
    }
}

impl Topics {
    pub const ALL: Self = Self {
        prim: true,
        shape: true,
        primvars: true,
        topology: true,
        shown: true,
        steps: true,
        light: true,
        camera: true,
        settings: true,
        material: true,
        faces: true,
        bones: true,
    };
}

fn bools(values: &[bool]) -> Vec<bool> {
    values.to_vec()
}

fn ints(values: &[i32]) -> Vec<i32> {
    values.to_vec()
}

fn floats(values: &[f32]) -> Vec<f32> {
    values.to_vec()
}

fn places(values: &[i32]) -> Vec<u32> {
    values.iter().map(|&value| value as u32).collect()
}
