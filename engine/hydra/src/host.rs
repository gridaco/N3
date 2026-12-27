use std::fmt;

use n3_render as render;

use crate::bridge;
use crate::follow::{Following, Purposes, Units};
use crate::scene::{Camera, Missing};
use crate::stage::Error;

/// Keeps a scene of the renderer the same as the Hydra scene of another program.
///
/// Hydra does not say how long the units of a scene are, nor which way is up in it. So everything
/// stays as the program has it: one of its units is one meter, and its cameras fit.
///
/// OpenUSD forgets the normals of a mesh that bones move, unless somebody has started the program
/// with `USDSKELIMAGING_ENABLE_NORMAL_COMPUTATIONS=1`.
pub struct HostFollower {
    following: Following<render::Scene>,
}

impl HostFollower {
    /// The scene may still get everything that is in it.
    pub fn new(scene: cxx::UniquePtr<bridge::Hydra>) -> Self {
        let units = Units {
            meters: 1.0,
            up_axis: "Y".to_owned(),
        };
        Self {
            following: Following::new(scene, units),
        }
    }

    /// Which things to show from the next update on.
    pub fn show(&mut self, purposes: Purposes) {
        self.following.show(purposes);
    }

    /// See [`Follower::update`](crate::Follower::update).
    pub fn update(&mut self, scene: &mut render::Scene) -> Result<bool, Error> {
        self.following.update(scene)
    }

    /// See [`Follower::cameras`](crate::Follower::cameras).
    pub fn cameras(&self) -> &[Camera] {
        self.following.cameras()
    }

    /// See [`Follower::missing`](crate::Follower::missing).
    pub fn missing(&self) -> Vec<Missing> {
        self.following.missing()
    }
}

impl fmt::Debug for HostFollower {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("HostFollower").finish_non_exhaustive()
    }
}

#[cfg(test)]
mod tests {
    use glam::{DVec3, dvec3};

    use super::*;
    use crate::testing::{open_text, renderer};

    #[test]
    fn the_scene_of_another_program_stays_in_its_units() {
        let text = r#"
def Cube "Box"
{
    double size = 2
    double3 xformOp:translate = (0, 0, 300)
    uniform token[] xformOpOrder = ["xformOp:translate"]
}
"#;
        // It has centimeters, and Z is up in it. Whoever only sees its Hydra scene cannot know.
        let mut stage = open_text("host", text);
        let mut host = HostFollower::new(stage.changed_hydra().unwrap());
        let mut scene = renderer().new_scene().unwrap();
        assert!(host.update(&mut scene).unwrap());
        let middle = |scene: &render::Scene| {
            let render::Bounds { low, high } = scene.bounds().unwrap();
            assert_eq!(high - low, DVec3::splat(2.0));
            (low + high) / 2.0
        };
        assert_eq!(middle(&scene), dvec3(0.0, 0.0, 300.0));
        assert!(!host.update(&mut scene).unwrap(), "nothing is new");

        // The other program changes it and tells Hydra.
        let mut place = stage.place_of("/Box").unwrap();
        place.translation.x += 0.05;
        stage.place("/Box", place).unwrap();
        stage.changed_hydra().unwrap();
        assert!(host.update(&mut scene).unwrap());
        assert_eq!(middle(&scene), dvec3(5.0, 0.0, 300.0));
    }
}
