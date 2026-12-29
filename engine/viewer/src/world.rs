//! An open USD file and the renderer's copy of it, which follows every change.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use glam::{UVec2, Vec3, vec3};
use n3_hydra::{Camera, Follower, Missing, Stage, Time};
use n3_render::{Light, LightForm, Renderer, Scene, Seen, Sky};

use crate::Error;

#[derive(Debug)]
pub struct World {
    path: PathBuf,
    /// What the renderer draws.
    pub scene: Scene,
    follower: Follower,
    time: Time,
    /// The one that is shown, if the file says with which one it begins.
    frame: Option<f64>,
    missing: Vec<Reason>,
    /// Something changed since somebody last looked at what is missing.
    is_outdated: bool,
    has_own_light: bool,
}

/// Why something is not shown, or not as the file has it, and where.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Reason {
    pub what: String,
    /// There is at least one.
    pub paths: Vec<String>,
}

impl Reason {
    /// The first of its places, and how many more there are.
    pub fn place(&self) -> String {
        let first = &self.paths[0];
        match self.paths.len() - 1 {
            0 => first.clone(),
            others => format!("{first} and {others} more"),
        }
    }
}

impl World {
    /// It begins with this frame, or else with the file's first.
    pub fn open(path: &Path, frame: Option<f64>, renderer: &Renderer) -> Result<Self, Error> {
        let mut stage = Stage::open(path)?;
        if let Some(frame) = frame {
            stage.show_frame(frame);
        }
        let time = stage.time();
        let mut world = Self {
            path: path.to_owned(),
            scene: renderer.new_scene()?,
            time,
            frame: frame.or(time.ends.map(|[first, _]| first)),
            follower: Follower::new(stage),
            missing: Vec::new(),
            is_outdated: false,
            has_own_light: false,
        };
        world.follow()?;
        world.look_again();
        // What is dark because the file wants it so stays dark. But nobody knows yet what begins to
        // glow in a later frame.
        if !world.scene.has_light() && !world.follower.has_lights() {
            let sun = world.scene.add_light(plain_sun());
            sun.map_err(n3_render::Error::from)?;
            world.has_own_light = true;
            world.follow()?;
        }
        Ok(world)
    }

    /// The file's name.
    pub fn name(&self) -> String {
        name_of(&self.path)
    }

    pub fn cameras(&self) -> &[Camera] {
        self.follower.cameras()
    }

    /// The camera the file wants to be seen through: the one in its render settings, or
    /// its first.
    pub fn first_camera(&self) -> Option<&Camera> {
        let settings = self.follower.settings();
        let asked = settings.and_then(|settings| settings.camera);
        self.cameras().get(asked.unwrap_or(0))
    }

    /// The one with this path in the file. There may be none in some frames, when it cannot see
    /// anything there.
    pub fn camera(&self, path: &str) -> Option<&Camera> {
        self.cameras().iter().find(|camera| camera.path == path)
    }

    /// How large the file wants its picture to be.
    pub fn picture_size(&self) -> Option<UVec2> {
        self.follower.settings().map(|settings| settings.picture)
    }

    /// How the file's time goes, and whether there is something to play.
    pub fn time(&self) -> Time {
        self.time
    }

    /// Goes to a frame of the animation. [`Self::follow`] hands on what is different there.
    pub fn show_frame(&mut self, frame: f64) {
        if self.frame.replace(frame) != Some(frame) {
            self.follower.stage().show_frame(frame);
        }
    }

    /// Whether there is no light in the file that could be shown, so that this one is not from
    /// there.
    pub fn has_own_light(&self) -> bool {
        self.has_own_light
    }

    /// What is not shown, or not as the file has it. See [`Self::look_again`].
    pub fn missing(&self) -> &[Reason] {
        &self.missing
    }

    /// What a person means who points at something: the whole instance it is part of, or
    /// the thing itself. This is a path in the file.
    pub fn thing(&self, seen: Seen) -> Option<String> {
        let path = self.follower.path(seen)?;
        self.stage().handle(&path)
    }

    /// The surface itself, including its path inside the picked instance.
    pub fn surface(&self, seen: Seen) -> Option<String> {
        self.follower.path(seen)
    }

    /// All that can be seen at a path and below it.
    pub fn parts(&self, path: &str) -> Vec<Seen> {
        let objects = self.follower.objects(path).into_iter().map(Seen::Object);
        let lights = self.follower.lights(path).into_iter().map(Seen::Light);
        objects.chain(lights).collect()
    }

    /// The same stage that feeds the renderer. Inspection has read access only.
    pub fn stage(&self) -> &Stage {
        self.follower.source()
    }

    pub fn frame(&self) -> Option<f64> {
        self.frame
    }

    /// Hands the renderer what has changed.
    pub fn follow(&mut self) -> Result<bool, Error> {
        let changed = self.follower.update(&mut self.scene)?;
        self.is_outdated |= changed;
        if self.has_own_light {
            // When the follower starts over, it puts the file's sky there, which is black.
            let set = self.scene.set_sky(PLAIN_SKY);
            set.map_err(n3_render::Error::from)?;
        }
        Ok(changed)
    }

    /// Finds out again what is missing, if anything has changed. Says whether it has.
    ///
    /// This goes through everything in the scene, and a hundred thousand things take longer
    /// than a hand can wait. So it is not part of every step that a hand makes.
    pub fn look_again(&mut self) -> bool {
        let is_outdated = std::mem::take(&mut self.is_outdated);
        if is_outdated {
            self.missing = reasons(&self.follower.missing());
        }
        is_outdated
    }
}

/// Many files are single things for the scenes of others, and have no light. Everything in them
/// would be black. This light is as plain as possible, but its shadows show the shapes: an even sky,
/// and a [wide sun](plain_sun).
const PLAIN_SKY: Sky = Sky {
    light: Vec3::ONE,
    // Darker than most things in front of it.
    backdrop: Some(Vec3::splat(0.4)),
};

/// Somewhere in front, on the upper left.
fn plain_sun() -> Light {
    Light {
        form: LightForm::Sun {
            direction: vec3(1.0, -1.5, -1.2).normalize(),
            angle: 0.7,
        },
        // A surface that faces it gets twice as much from there as from the sky.
        radiance: Vec3::splat(2.0 / 0.35_f32.sin().powi(2)),
        beam: None,
        seen_by_camera: false,
    }
}

/// How much brighter than usual a camera makes its picture, in stops.
pub fn stops(camera: &Camera) -> f32 {
    camera.exposure.max(0.0).log2()
}

/// A file's name without its folders.
pub fn name_of(path: &Path) -> String {
    let name = path.file_name().unwrap_or(path.as_os_str());
    name.to_string_lossy().into_owned()
}

/// Collects the paths that share a reason, in the order the reasons first came.
fn reasons(missing: &[Missing]) -> Vec<Reason> {
    let mut reasons: Vec<Reason> = Vec::new();
    let mut places = HashMap::new();
    for Missing { path, what } in missing {
        let place = *places.entry(what).or_insert_with(|| {
            reasons.push(Reason {
                what: what.clone(),
                paths: Vec::new(),
            });
            reasons.len() - 1
        });
        reasons[place].paths.push(path.clone());
    }
    reasons
}

#[cfg(test)]
mod tests {
    use n3_render::RaySearch;

    use super::*;
    use crate::testing::{DAWN, fixture, gpu};

    #[test]
    fn a_mesh_with_several_materials_is_one_thing() {
        let (device, queue) = gpu();
        let renderer = Renderer::new(device, queue, RaySearch::Software).unwrap();
        let scene = fixture("museum/materials/binding/binding/parts/backsplash.usda");
        let world = World::open(&scene, None, &renderer).unwrap();
        let tiles = world.parts("/Backsplash/Tiles");
        assert_eq!(tiles.len(), 3, "white, blue and black ones");
        for part in tiles {
            assert_eq!(world.thing(part).as_deref(), Some("/Backsplash/Tiles"));
        }
    }

    #[test]
    fn a_file_without_light_gets_some() {
        let (device, queue) = gpu();
        let renderer = Renderer::new(device, queue, RaySearch::Software).unwrap();
        let here = Path::new(env!("CARGO_MANIFEST_DIR"));
        for (file, needs_light) in [
            (
                fixture("museum/materials/binding/binding/parts/bowl.usda"),
                true,
            ),
            // One with a sky, and one in which something glows.
            (here.join("src/app/tests/corner.usda"), false),
            (here.join("src/film/tests/passing.usda"), false),
        ] {
            let world = World::open(&file, None, &renderer).unwrap();
            assert_eq!(world.has_own_light(), needs_light, "{file:?}");
            assert!(world.scene.has_light(), "{file:?}");
        }
    }

    /// What is dark on purpose stays so.
    #[test]
    fn a_light_that_comes_later_is_the_only_one() {
        let (device, queue) = gpu();
        let renderer = Renderer::new(device, queue, RaySearch::Software).unwrap();
        let mut world = World::open(Path::new(DAWN), None, &renderer).unwrap();
        for (frame, is_lit) in [(0.0, false), (2.0, true), (0.0, false)] {
            world.show_frame(frame);
            world.follow().unwrap();
            assert!(!world.has_own_light());
            assert_eq!(world.scene.has_light(), is_lit, "{frame}");
        }
    }

    #[test]
    fn a_reason_is_told_once_with_all_its_places() {
        let missing = [
            ("/A", "Too soft."),
            ("/B", "Too hard."),
            ("/C", "Too soft."),
        ];
        let missing = missing.map(|(path, what)| Missing {
            path: path.to_owned(),
            what: what.to_owned(),
        });
        let [soft, hard] = &reasons(&missing)[..] else {
            panic!("there are two reasons");
        };
        assert_eq!(
            (&soft.what[..], &soft.paths[..]),
            ("Too soft.", &["/A".to_owned(), "/C".to_owned()][..])
        );
        assert_eq!(
            (&hard.what[..], &hard.paths[..]),
            ("Too hard.", &["/B".to_owned()][..])
        );
    }
}
