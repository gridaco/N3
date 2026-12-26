//! The border to C++, where Hydra lives.

use crate::drawing::{Drawing, begin};

#[cxx::bridge(namespace = "n3::usdview")]
pub mod ffi {
    /// What the host wants to see. Matrices are for vectors that stand to their left, one row after
    /// the other.
    #[derive(Debug, Clone, PartialEq)]
    struct View {
        /// From the scene to the camera, which looks along -Z.
        to_camera: [f64; 16],
        /// From there to a cube from -1 to 1 in which the picture is.
        to_picture: [f64; 16],
        /// The path of the camera in the scene.
        camera: String,
        width: u32,
        height: u32,
        /// What is behind everything.
        background: [f32; 4],
        shows_render: bool,
        shows_proxy: bool,
        shows_guide: bool,
        /// With so many for each pixel, the picture is finished.
        samples: u32,
        removes_noise: bool,
    }

    extern "Rust" {
        type Drawing;

        fn begin(scene: UniquePtr<Hydra>) -> Result<Box<Drawing>>;

        /// Goes on for a moment. False when the host has everything already.
        fn draw(&mut self, view: &View) -> Result<bool>;
        /// Linear colors with their alpha, as half floats, the lowest row first. False when there is
        /// nothing to see.
        fn copy_colors(&self, to: &mut [u8]) -> bool;
        /// From 0 to 1, as a graphics card keeps them.
        fn copy_depths(&self, to: &mut [u8]) -> bool;
        /// How many samples each pixel has.
        fn samples(&self) -> u32;
        fn is_finished(&self) -> bool;
        /// What is not shown, or not as the scene has it, when that is not known yet.
        fn news(&mut self) -> Vec<String>;
    }

    unsafe extern "C++" {
        include!("n3-hydra/src/hydra.h");

        #[namespace = "n3::hydra"]
        type Hydra = n3_hydra::HostScene;
    }
}
