//! A scene that is open and followed into plain data, with a count of what that takes.

use glam::Vec3;
use n3_render::wgpu::TextureFormat;
use n3_render::{Error, SceneError};

use crate::bridge;
use crate::fingerprint::of_shape;
use crate::follow::Following;
use crate::material::Look;
use crate::pictures::Pixels;
use crate::scene::{DomeLight, Material, Scene, Shape};
use crate::stage::Stage;
use crate::target::{self, Light, Placed, Plain, Target};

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
    /// Materials that were read again.
    pub materials_read: usize,
    pub sent: Sent,
}

/// How many times something was added, changed or removed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Sent {
    pub pictures: usize,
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
    /// What the camera sees where nothing else is, if there is anything.
    pub backdrop: Option<Vec3>,
    /// Everything after this many more calls fails.
    pub works_for: Option<usize>,
    /// Which materials it does not want, like a renderer with limits, and why.
    pub refuses: Option<fn(&Look) -> Option<SceneError>>,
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
            let surfaces = &following.shown.surfaces;
            [
                following.things.described,
                surfaces.shapes_read,
                surfaces.materials.read,
            ]
        };
        let before = count(&self.following);
        self.target.sent = Sent::default();
        self.stage.hand_on_changes(&mut self.following)?;
        self.following.update(&mut self.target)?;
        let now = count(&self.following);
        self.check_for_leftovers();
        // After a failure it counts from the beginning.
        let since = |which: usize| now[which].checked_sub(before[which]).unwrap_or(now[which]);
        Ok(Work {
            described: since(0),
            shapes_read: since(1),
            materials_read: since(2),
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
        let skies = scene.dome_lights.iter().filter(|dome| dome.has_picture());
        assert_eq!(there(&plain.lights), scene.lights.len() + skies.count());
        let surfaces = &self.following.shown.surfaces;
        // Hidden things keep their materials, shapes and pictures.
        let (materials, mut pictures) = surfaces.materials.needed();
        let skies = self.following.shown.lamps.pictures();
        pictures.extend(surfaces.materials.pictures.ids(&skies));
        assert_eq!(there(&plain.materials), materials.len());
        assert_eq!(there(&plain.pictures), pictures.len());
        for path in surfaces.materials.paths() {
            let mut all = surfaces.iter();
            assert!(all.any(|(_, surface)| surface.has(path)), "{path}");
        }
        let unseen = surfaces
            .iter()
            .filter(|(_, surface)| surface.shown().next().is_none())
            .map(|(_, surface)| surface.shapes());
        assert!(there(&plain.shapes) <= scene.shapes.len() + unseen.sum::<usize>());
        assert_eq!(surfaces.remembered_for_nothing(), 0);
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
    let shape = |shape: &Shape| format!("{:x?} {}", of_shape(shape), shape.triangles.len());
    let shapes: Vec<_> = scene.shapes.iter().map(shape).collect();
    let mut lines: Vec<String> = shapes
        .iter()
        .map(|shape| format!("shape {shape}"))
        .collect();
    lines.extend(scene.objects.iter().enumerate().map(|(index, object)| {
        let material = object
            .material
            .map(|material| &scene.materials[material as usize].path);
        format!(
            "object {} {:?} mirrored {} color {:?} material {material:?} unlit {} shape {}",
            scene.object_path(index),
            object.to_world,
            object.mirrored,
            object.color,
            object.is_unlit,
            shapes[object.shape as usize],
        )
    }));
    let picture = |picture: &Pixels| {
        let print = bridge::fingerprint(&picture.bytes, [0, 1]);
        format!("{} {:?} {print:x?}", picture.size, picture.format)
    };
    let pictures: Vec<_> = scene.pictures.iter().map(picture).collect();
    lines.extend(scene.materials.iter().map(|Material { path, look }| {
        let look = look.as_ref().map(|(look, used)| {
            let used = used.iter().map(|&picture| &pictures[picture]);
            (look, used.collect::<Vec<_>>())
        });
        format!("material {path} {look:?}")
    }));
    lines.extend(scene.lights.iter().map(|light| format!("{light:?}")));
    lines.extend(scene.dome_lights.iter().map(|dome| {
        let plain = DomeLight {
            picture: None,
            ..dome.clone()
        };
        format!("{plain:?} {:?}", dome.picture.map(|place| &pictures[place]))
    }));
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
    // Zero is zero with both signs, so nobody has to hear of a change from one to the other.
    for line in lines.iter_mut().filter(|line| line.contains("-0.0")) {
        for end in [",", ")", "]", " "] {
            *line = line.replace(&format!("-0.0{end}"), &format!("0.0{end}"));
        }
    }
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

    fn check(&self, material: &target::Material<Self>) -> Result<(), Error> {
        let target::Material::Look { look, .. } = material else {
            return Ok(());
        };
        let why = self.refuses.and_then(|refuses| refuses(look));
        why.map_or(Ok(()), |why| Err(why.into()))
    }
}

fn plain(object: Placed<Counted>) -> Placed<Plain> {
    Placed {
        shape: object.shape,
        material: object.material,
        to_world: object.to_world,
        is_unlit: object.is_unlit,
    }
}

fn plain_light(light: Light<Counted>) -> Light<Plain> {
    match light {
        Light::Lamp(light) => Light::Lamp(light),
        Light::Sky {
            picture,
            to_world,
            radiance,
            seen_by_camera,
        } => Light::Sky {
            picture,
            to_world,
            radiance,
            seen_by_camera,
        },
    }
}

fn plain_material<'a>(material: &'a target::Material<'a, Counted>) -> target::Material<'a, Plain> {
    match *material {
        target::Material::Matte(color) => target::Material::Matte(color),
        target::Material::Look { look, pictures } => target::Material::Look { look, pictures },
    }
}

impl Target for Counted {
    type Picture = usize;
    type Shape = usize;
    type Material = usize;
    type Object = usize;
    type Light = usize;

    fn takes(&self, format: TextureFormat) -> bool {
        self.plain.takes(format)
    }

    fn add_picture(&mut self, picture: Pixels) -> Result<usize, Error> {
        self.count(|sent| &mut sent.pictures)?.add_picture(picture)
    }

    fn remove_picture(&mut self, id: usize) -> Result<(), Error> {
        self.count(|sent| &mut sent.pictures)?.remove_picture(id)
    }

    fn add_shape(&mut self, shape: Shape) -> Result<usize, Error> {
        self.count(|sent| &mut sent.shapes)?.add_shape(shape)
    }

    fn set_shape(&mut self, id: usize, shape: Shape) -> Result<(), Error> {
        self.count(|sent| &mut sent.shapes)?.set_shape(id, shape)
    }

    fn remove_shape(&mut self, id: usize) -> Result<(), Error> {
        self.count(|sent| &mut sent.shapes)?.remove_shape(id)
    }

    fn add_material(&mut self, material: target::Material<Self>) -> Result<usize, Error> {
        self.check(&material)?;
        self.count(|sent| &mut sent.materials)?
            .add_material(plain_material(&material))
    }

    fn set_material(&mut self, id: usize, material: target::Material<Self>) -> Result<(), Error> {
        self.check(&material)?;
        self.count(|sent| &mut sent.materials)?
            .set_material(id, plain_material(&material))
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

    fn add_light(&mut self, light: Light<Self>) -> Result<usize, Error> {
        self.count(|sent| &mut sent.lights)?
            .add_light(plain_light(light))
    }

    fn set_light(&mut self, id: usize, light: Light<Self>) -> Result<(), Error> {
        self.count(|sent| &mut sent.lights)?
            .set_light(id, plain_light(light))
    }

    fn remove_light(&mut self, id: usize) -> Result<(), Error> {
        self.count(|sent| &mut sent.lights)?.remove_light(id)
    }

    fn set_sky(&mut self, light: Vec3, backdrop: Option<Vec3>) -> Result<(), Error> {
        self.backdrop = backdrop;
        self.count(|sent| &mut sent.skies)?.set_sky(light, backdrop)
    }
}
