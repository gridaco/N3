//! The border to C++, where OpenUSD lives.
//!
//! C++ only asks Hydra and copies the answers. Everything here is still as the file has
//! it: its units, its axes, its words. What an answer means is decided in Rust, where it
//! can be tested without OpenUSD.

pub(crate) use ffi::*;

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
        /// [`Hydra::mesh`] or [`Hydra::solid`].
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
        /// USD's word: `constant`, `uniform`, `varying`, `vertex` or `faceVarying`. For
        /// values that belong to copies, `instance`. Empty when there are no values.
        spread: String,
        /// The name USD has for the space of colors. Empty when nothing is said.
        color_space: String,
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
        /// The points come out of a calculation, such as a skeleton's.
        points_are_computed: bool,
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
        /// The rest is only read to say what is not shown.
        texture: String,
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
        /// The rest is only read to say what is not shown.
        f_stop: f32,
        /// How long the shutter stays open, in frames.
        shutter: f64,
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
        include!("n3-hydra/src/hydra.h");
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
        fn solid(&self, path: &str) -> Result<Solid>;
        fn primvars(&self, path: &str) -> Result<UniquePtr<Primvars>>;
        fn topology(&self, instancer: &str) -> Result<Topology>;
        /// For each copy whether it is shown. Empty when all are.
        fn shown(&self, instancer: &str) -> Result<Vec<bool>>;
        fn steps(&self, instancer: &str) -> Result<UniquePtr<Steps>>;
        fn light(&self, path: &str) -> Result<Light>;
        fn camera(&self, path: &str) -> Result<Camera>;
        fn render_settings(&self) -> Result<RenderSettings>;
    }

    unsafe extern "C++" {
        /// Notes what changes in a Hydra scene, until somebody asks.
        type Watch;

        fn changes(self: Pin<&mut Watch>) -> Result<Changes>;
    }

    unsafe extern "C++" {
        /// The `points`, `normals`, `displayColor` and `displayOpacity` of a thing. As long as
        /// the scene has the same ones, holding on to them costs no memory.
        type Primvars;

        fn same(&self, other: &Primvars, name: &str) -> bool;
        /// Values with three numbers each: all but the opacity.
        fn triples(&self, name: &str) -> Result<Values>;
        /// Values with one number each.
        fn singles(&self, name: &str) -> Result<Values>;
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

        /// Shows the scene at a frame of its animation. At first that is the file's first one.
        fn show_frame(self: Pin<&mut Stage>, frame: f64);
        /// Tells Hydra what was changed about the file since the last time. OpenUSD can lose
        /// track of it. Then this makes a new Hydra scene.
        fn hand_on_changes(self: Pin<&mut Stage>) -> Result<()>;

        /// Where something is, like [`Prim::matrix`]. It leads to the file's world.
        fn to_world(&self, path: &str) -> Result<[f64; 16]>;
        /// The same for what is around something. Refuses what cannot be moved.
        fn parent_to_world(&self, path: &str) -> Result<[f64; 16]>;
        /// Puts something elsewhere in what is around it.
        fn set_to_parent(&self, path: &str, rows: [f64; 16]) -> Result<()>;
        /// The path of the outermost native instance around something, or its own.
        fn outermost(&self, path: &str) -> Result<String>;

        /// Lays a text in USD's own format over the file, in place of the last one. Tests
        /// change scenes with it.
        #[allow(dead_code)]
        fn overlay(self: Pin<&mut Stage>, text: &str) -> Result<()>;
        /// The same file with the same changes, opened as if for the first time, for tests.
        #[allow(dead_code)]
        fn again(&self) -> Result<UniquePtr<Stage>>;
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
