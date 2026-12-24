//! The border to C++, where OpenUSD lives.
//!
//! C++ only asks Hydra and copies the answers. Everything here is still as the file has
//! it: its units, its axes, its words. What an answer means is decided in Rust, where it
//! can be tested without OpenUSD.

pub(crate) use ffi::*;

#[cxx::bridge(namespace = "n3::hydra")]
mod ffi {
    /// One entry of the Hydra scene: a shape, a light, a camera, a group.
    #[derive(Debug, Clone)]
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

    /// How copies are placed. Lists are empty when nothing is said.
    #[derive(Debug, Clone, Default)]
    struct Copies {
        /// Where Hydra keeps the prototypes, or would keep them.
        prototypes: Vec<String>,
        /// For native instances, where Hydra keeps each one.
        locations: Vec<String>,
        /// False for copies that are not shown.
        shown: Vec<bool>,
        translations: Vec<f32>,
        /// Quaternions as x, y, z, w.
        rotations: Vec<f32>,
        scales: Vec<f32>,
        /// Like [`Prim::matrix`], one after the other.
        matrices: Vec<f64>,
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
        fn ints(values: &[i32]) -> Vec<i32>;
        fn floats(values: &[f32]) -> Vec<f32>;
        fn doubles(values: &[f64]) -> Vec<f64>;
    }

    unsafe extern "C++" {
        include!("n3-hydra/src/hydra.h");

        /// A USD stage and the Hydra scene made from it.
        type Scene;

        fn open(path: &str) -> Result<UniquePtr<Scene>>;

        fn meters_per_unit(&self) -> f64;
        /// `Y` or `Z`.
        fn up_axis(&self) -> String;
        fn problems(&self) -> Vec<Problem>;

        /// Shows the scene at a frame of its animation. At first that is the file's first one.
        fn show_frame(&self, frame: f64);

        /// Everything there is, parents before children.
        fn prims(&self) -> Result<Vec<Prim>>;

        fn mesh(&self, path: &str) -> Result<Mesh>;
        fn solid(&self, path: &str) -> Result<Solid>;
        /// Values with three numbers each, for example points, normals or colors.
        fn triples(&self, path: &str, name: &str) -> Result<Values>;
        /// Values with one number each.
        fn singles(&self, path: &str, name: &str) -> Result<Values>;
        fn copies(&self, instancer: &str) -> Result<Copies>;
        /// Which copies show this prototype.
        fn copies_of(&self, instancer: &str, prototype: &str) -> Result<Vec<i32>>;
        fn light(&self, path: &str) -> Result<Light>;
        fn camera(&self, path: &str) -> Result<Camera>;
        fn render_settings(&self) -> Result<RenderSettings>;

        /// The color of a glowing body, linear Rec. 709, with a luminance of one.
        fn color_of_temperature(kelvin: f32) -> [f32; 3];
        /// Turns colors into linear Rec. 709. False when OpenUSD does not know the space.
        fn make_linear_rec709(colors: &mut [f32], from: &str) -> bool;
    }
}

fn ints(values: &[i32]) -> Vec<i32> {
    values.to_vec()
}

fn floats(values: &[f32]) -> Vec<f32> {
    values.to_vec()
}

fn doubles(values: &[f64]) -> Vec<f64> {
    values.to_vec()
}
