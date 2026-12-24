//! A scene that is open and followed into plain data, with a count of what that takes.

use std::collections::HashSet;

use glam::Vec3;
use n3_render::{Error, Light};

use crate::follow::Following;
use crate::scene::{Scene, Shape};
use crate::stage::Stage;
use crate::surfaces::fingerprint;
use crate::target::{Placed, Plain, Target};

pub struct Live {
    pub stage: Stage,
    pub following: Following<Counted>,
    pub target: Counted,
}

/// How much an update had to do.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Work {
    /// Things that Hydra described again.
    pub described: usize,
    /// Meshes and solids that were read again.
    pub shapes_read: usize,
    pub sent: Sent,
}

/// How many times something was added, changed or removed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Sent {
    pub shapes: usize,
    pub materials: usize,
    pub objects: usize,
    pub lights: usize,
    pub skies: usize,
}

/// Plain data that counts what is done to it, and can stop working.
#[derive(Default)]
pub struct Counted {
    pub plain: Plain,
    pub sent: Sent,
    /// Everything after this many more calls fails.
    pub works_for: Option<usize>,
}

impl Live {
    pub fn new(stage: Stage) -> Self {
        let mut live = Self {
            following: stage.follow(),
            stage,
            target: Counted::default(),
        };
        live.update();
        live
    }

    /// Follows what has changed, checks that this was all, and says what it took.
    pub fn update(&mut self) -> Work {
        let work = self.follow().expect("plain data takes everything");
        if let Err(difference) = compare(&self.scene(), &self.stage.read().unwrap()) {
            panic!("{difference}");
        }
        work
    }

    pub fn follow(&mut self) -> Result<Work, crate::Error> {
        let count = |following: &Following<Counted>| {
            (
                following.things.described,
                following.shown.surfaces.shapes_read,
            )
        };
        let before = count(&self.following);
        self.target.sent = Sent::default();
        self.stage.hand_on_changes(&mut self.following)?;
        self.following.update(&mut self.target)?;
        let now = count(&self.following);
        self.check_for_leftovers();
        // After a failure it counts from the beginning.
        let since = |before: usize, now: usize| now.checked_sub(before).unwrap_or(now);
        Ok(Work {
            described: since(before.0, now.0),
            shapes_read: since(before.1, now.1),
            sent: self.target.sent,
        })
    }

    /// What stays in the target although nobody needs it would add up over time.
    fn check_for_leftovers(&self) {
        fn there<T>(list: &[Option<T>]) -> usize {
            list.iter().flatten().count()
        }
        let (plain, scene) = (&self.target.plain, self.scene());
        assert_eq!(there(&plain.objects), scene.objects.len());
        assert_eq!(there(&plain.lights), scene.lights.len());
        let used = plain.objects.iter().flatten().map(|object| object.material);
        assert_eq!(there(&plain.colors), used.collect::<HashSet<_>>().len());
        // Hidden things keep their shapes.
        let surfaces = self.following.shown.surfaces.iter();
        let unseen =
            surfaces.filter(|(_, surface)| surface.has_shape() && surface.shown().next().is_none());
        assert!(there(&plain.shapes) <= scene.shapes.len() + unseen.count());
    }

    pub fn scene(&self) -> Scene {
        let mut scene = self.following.scene(self.target.plain.clone());
        scene.missing.extend(self.stage.missing());
        scene
    }
}

/// Everything has to be the same, except the order in which things came. Otherwise this is
/// what is only in one of the two.
pub fn compare(followed: &Scene, read: &Scene) -> Result<(), String> {
    let [followed, read] = [followed, read].map(lines);
    if followed == read {
        return Ok(());
    }
    let only = |whose: &str, these: &[String], others: &[String]| {
        let only = these
            .iter()
            .filter(|line| others.binary_search(line).is_err());
        only.map(|line| format!("only {whose}: {line}\n"))
            .collect::<String>()
    };
    Err(format!(
        "followed {} things, read {}\n{}{}",
        followed.len(),
        read.len(),
        only("followed", &followed, &read),
        only("read", &read, &followed)
    ))
}

/// Everything about a scene, one line for each thing, with all digits.
fn lines(scene: &Scene) -> Vec<String> {
    let shape = |shape: &Shape| format!("{:x?} {}", fingerprint(shape), shape.triangles.len());
    let shapes: Vec<_> = scene.shapes.iter().map(shape).collect();
    let mut lines: Vec<String> = shapes
        .iter()
        .map(|shape| format!("shape {shape}"))
        .collect();
    lines.extend(scene.objects.iter().enumerate().map(|(index, object)| {
        let material = object
            .material
            .map(|material| &scene.materials[material as usize]);
        format!(
            "object {} {:?} mirrored {} color {:?} material {material:?} shape {}",
            scene.object_path(index),
            object.to_world,
            object.mirrored,
            object.color,
            shapes[object.shape as usize],
        )
    }));
    lines.extend(
        scene
            .materials
            .iter()
            .map(|path| format!("material {path}")),
    );
    lines.extend(scene.lights.iter().map(|light| format!("{light:?}")));
    lines.extend(scene.dome_lights.iter().map(|light| format!("{light:?}")));
    lines.extend(scene.cameras.iter().map(|camera| format!("{camera:?}")));
    lines.extend(scene.settings.iter().map(|settings| {
        let camera = settings.camera.map(|camera| &scene.cameras[camera].path);
        format!("settings {} {} {camera:?}", settings.path, settings.picture)
    }));
    // OpenUSD complains about its own state now and then, to those who ask for more.
    let missing = scene
        .missing
        .iter()
        .filter(|missing| !missing.what.starts_with("OpenUSD"));
    lines.extend(missing.map(|missing| format!("{missing:?}")));
    lines.sort();
    lines
}

impl Counted {
    fn count(&mut self, which: fn(&mut Sent) -> &mut usize) -> Result<&mut Plain, Error> {
        if let Some(left) = &mut self.works_for {
            *left = left.checked_sub(1).ok_or(Error::LostWork)?;
        }
        *which(&mut self.sent) += 1;
        Ok(&mut self.plain)
    }
}

fn plain(object: Placed<Counted>) -> Placed<Plain> {
    Placed {
        shape: object.shape,
        material: object.material,
        to_world: object.to_world,
    }
}

impl Target for Counted {
    type Shape = usize;
    type Material = usize;
    type Object = usize;
    type Light = usize;

    fn add_shape(&mut self, shape: Shape) -> Result<usize, Error> {
        self.count(|sent| &mut sent.shapes)?.add_shape(shape)
    }

    fn set_shape(&mut self, id: usize, shape: Shape) -> Result<(), Error> {
        self.count(|sent| &mut sent.shapes)?.set_shape(id, shape)
    }

    fn remove_shape(&mut self, id: usize) -> Result<(), Error> {
        self.count(|sent| &mut sent.shapes)?.remove_shape(id)
    }

    fn add_material(&mut self, color: Option<Vec3>) -> Result<usize, Error> {
        self.count(|sent| &mut sent.materials)?.add_material(color)
    }

    fn set_material(&mut self, id: usize, color: Option<Vec3>) -> Result<(), Error> {
        self.count(|sent| &mut sent.materials)?
            .set_material(id, color)
    }

    fn remove_material(&mut self, id: usize) -> Result<(), Error> {
        self.count(|sent| &mut sent.materials)?.remove_material(id)
    }

    fn add_object(&mut self, object: Placed<Self>) -> Result<usize, Error> {
        self.count(|sent| &mut sent.objects)?
            .add_object(plain(object))
    }

    fn set_object(&mut self, id: usize, object: Placed<Self>) -> Result<(), Error> {
        self.count(|sent| &mut sent.objects)?
            .set_object(id, plain(object))
    }

    fn remove_object(&mut self, id: usize) -> Result<(), Error> {
        self.count(|sent| &mut sent.objects)?.remove_object(id)
    }

    fn add_light(&mut self, light: Light) -> Result<usize, Error> {
        self.count(|sent| &mut sent.lights)?.add_light(light)
    }

    fn set_light(&mut self, id: usize, light: Light) -> Result<(), Error> {
        self.count(|sent| &mut sent.lights)?.set_light(id, light)
    }

    fn remove_light(&mut self, id: usize) -> Result<(), Error> {
        self.count(|sent| &mut sent.lights)?.remove_light(id)
    }

    fn set_sky(&mut self, light: Vec3, backdrop: Vec3) -> Result<(), Error> {
        self.count(|sent| &mut sent.skies)?.set_sky(light, backdrop)
    }
}
