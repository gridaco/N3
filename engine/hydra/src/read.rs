//! Goes through everything in a Hydra scene once and hands it over as plain data.

use std::collections::{HashMap, HashSet};
use std::hash::{DefaultHasher, Hasher};

use glam::{DAffine3, UVec2, Vec3};

use crate::bridge::{self, Prim};
use crate::copies::{Placer, Places};
use crate::mesh::Cut;
use crate::scene::{Missing, Object, Scene, Settings, Shape, Values};
use crate::units::to_meters_y_up;
use crate::{cameras, color, lights, solids};

pub fn read(hydra: &bridge::Scene) -> Result<Scene, cxx::Exception> {
    let prims = hydra.prims()?;
    let by_path = prims
        .iter()
        .map(|prim| (prim.path.as_str(), prim))
        .collect();
    let mut reader = Reader {
        hydra,
        meters: hydra.meters_per_unit(),
        prims: &by_path,
        placer: Placer::new(
            hydra,
            &by_path,
            to_meters_y_up(hydra.meters_per_unit(), &hydra.up_axis()),
        ),
        shapes: HashMap::new(),
        materials: HashMap::new(),
        scene: Scene::default(),
    };
    for problem in hydra.problems() {
        reader.scene.missing.push(Missing {
            path: problem.path,
            what: problem.text,
        });
    }
    // Hydra finds the prototypes of native instances in another order each time.
    let (mut copied, once): (Vec<&Prim>, Vec<&Prim>) =
        prims.iter().partition(|prim| !prim.instancers.is_empty());
    copied.sort_by_cached_key(|prim| reader.placer.name(prim));
    for prim in once.into_iter().chain(copied) {
        if let Err(error) = reader.prim(prim) {
            reader
                .placer
                .report(prim, format!("It cannot be read and is left out: {error}."));
        }
    }
    if let Err(error) = reader.settings() {
        reader.scene.missing.push(Missing {
            path: "/".to_owned(),
            what: format!("Its render settings cannot be read: {error}."),
        });
    }
    let mut scene = reader.scene;
    scene.missing.append(&mut reader.placer.missing);
    // Instancers are looked at again for each of their prototypes.
    let mut said = HashSet::new();
    scene.missing.retain(|missing| said.insert(missing.clone()));
    Ok(scene)
}

struct Reader<'a> {
    hydra: &'a bridge::Scene,
    /// The length of the file's unit.
    meters: f64,
    prims: &'a HashMap<&'a str, &'a Prim>,
    placer: Placer<'a>,
    /// Where shapes are in the scene, by a hash of some of their points.
    shapes: HashMap<u64, Vec<u32>>,
    /// Where materials are in the scene, by their path in Hydra.
    materials: HashMap<&'a str, u32>,
    scene: Scene,
}

impl<'a> Reader<'a> {
    fn prim(&mut self, prim: &'a Prim) -> Result<(), cxx::Exception> {
        let kind = prim.kind.as_str();
        // Groups, and things that only count once something else names them.
        if matches!(
            kind,
            "" | "material" | "renderSettings" | "renderProduct" | "renderVar"
        ) {
            return Ok(());
        }
        // A camera takes pictures even when it is hidden itself.
        let shown = kind == "camera"
            || (prim.visible && !matches!(prim.purpose.as_str(), "proxy" | "guide"));
        if !shown {
            return Ok(());
        }
        if kind == "instancer" {
            // Its copies are read with the things they are copies of.
            return self.placer.report_lost_prototypes(prim);
        }
        let Some(places) = self.placer.places(prim) else {
            return Ok(());
        };
        if prim.instancers.len() > 1 {
            // Never seen from a USD file, which gives every instancer prototypes of its own.
            self.report(
                prim,
                "Several instancers copy it. Only the copies of the first are shown.",
            );
        }
        if !matches!(prim.purpose.as_str(), "geometry" | "render") && kind != "camera" {
            // `geometry` is Hydra's word for `default`.
            self.report(
                prim,
                format!(
                    "Its purpose `{}` is unknown to USD. It is left out.",
                    prim.purpose
                ),
            );
            return Ok(());
        }
        match kind {
            "mesh" => {
                if let Some(shape) = self.mesh(prim)? {
                    self.show(prim, shape, places);
                }
            }
            "sphere" | "cube" | "cylinder" | "cone" | "capsule" | "plane" => {
                if let Some(shape) = self.solid(prim)? {
                    self.show(prim, shape, places);
                }
            }
            "rectLight" => self.light(prim, &places, lights::Kind::Rectangle)?,
            "diskLight" => self.light(prim, &places, lights::Kind::Disk)?,
            "sphereLight" => self.light(prim, &places, lights::Kind::Sphere)?,
            "cylinderLight" => self.light(prim, &places, lights::Kind::Cylinder)?,
            "distantLight" => self.light(prim, &places, lights::Kind::Distant)?,
            "domeLight" => self.dome_light(prim, &places)?,
            "camera" => self.camera(prim, &places)?,
            "geomSubset" => self.part_of_a_mesh(prim),
            _ => self.report(prim, format!("It is a `{kind}`, which is not shown yet.")),
        }
        Ok(())
    }

    fn report(&mut self, prim: &'a Prim, what: impl Into<String>) {
        self.placer.report(prim, what);
    }

    fn mesh(&mut self, prim: &'a Prim) -> Result<Option<Shape>, cxx::Exception> {
        let mesh = self.hydra.mesh(&prim.path)?;
        if mesh.points_are_computed {
            self.report(
                prim,
                "A skeleton or another calculation moves its points. It is left out.",
            );
            return Ok(None);
        }
        let points =
            bytemuck::cast_slice(&self.hydra.triples(&prim.path, "points")?.numbers).to_vec();
        let cut = match Cut::new(&mesh, &points) {
            Ok(cut) => cut,
            Err(what) => {
                self.report(prim, format!("{what} It is left out."));
                return Ok(None);
            }
        };
        if cut.triangles.is_empty() {
            // Without faces there is nothing to see, so nothing is missing.
            return Ok(None);
        }
        let colors = self.colors(prim)?;
        let colors = self.values(prim, cut.spread("colors", &colors));
        let normals = if mesh.smoothing == "none" {
            let mut normals = self.hydra.triples(&prim.path, "normals")?;
            for normal in bytemuck::cast_slice_mut::<f32, Vec3>(&mut normals.numbers) {
                *normal = normal.normalize_or_zero();
            }
            self.values(prim, cut.spread("normals", &normals))
        } else {
            // Smoothing gives the surface its normals. USD ignores all others.
            let what = format!(
                "It is to be smoothed (`{}`). The cage that controls it is shown.",
                mesh.smoothing
            );
            self.report(prim, what);
            None
        };
        Ok(Some(Shape {
            points,
            triangles: cut.triangles,
            normals,
            colors,
        }))
    }

    /// Values that do not fit are reported and not used.
    fn values(&mut self, prim: &'a Prim, values: Result<Option<Values>, String>) -> Option<Values> {
        values.unwrap_or_else(|what| {
            self.report(prim, what);
            None
        })
    }

    fn solid(&mut self, prim: &'a Prim) -> Result<Option<Shape>, cxx::Exception> {
        let solid = self.hydra.solid(&prim.path)?;
        if !solids::has_lengths(&solid) {
            self.report(prim, "One of its sizes is not a length. It is left out.");
            return Ok(None);
        }
        let mut shape = solids::triangles(&prim.kind, &solid);
        if !solids::has_area(&shape) {
            // A ball with a radius of zero, for example. There is nothing to see.
            return Ok(None);
        }
        let colors = self.colors(prim)?;
        match (
            colors.spread.as_str(),
            bytemuck::cast_slice(&colors.numbers),
        ) {
            ("", _) => {}
            ("constant", &[color]) => shape.colors = Some(Values::Everywhere(color)),
            _ => self.report(
                prim,
                format!(
                    "Its colors change along the surface, which a `{}` cannot show yet.",
                    prim.kind
                ),
            ),
        }
        Ok(Some(shape))
    }

    /// The colors of a shape in linear Rec. 709, still spread as the file says.
    fn colors(&mut self, prim: &'a Prim) -> Result<bridge::Values, cxx::Exception> {
        let (colors, missing) = color::display(self.hydra, &prim.path)?;
        missing.into_iter().for_each(|what| self.report(prim, what));
        Ok(colors)
    }

    fn show(&mut self, prim: &'a Prim, shape: Shape, places: Places) {
        if prim.gives_light {
            self.report(prim, "It is also a light, but gives off none.");
        }
        let has_colors = shape.colors.is_some();
        let shape = self.shape(shape);
        let material = self.material(prim);
        self.scene
            .names
            .push((self.scene.objects.len(), places.name.clone()));
        self.scene.objects.reserve(places.len());
        self.scene.objects.extend(places.iter().map(|place| Object {
            to_world: place.to_world,
            mirrored: place.to_world.matrix3.determinant() < 0.0,
            shape,
            material,
            color: place.color.filter(|_| !has_colors),
        }));
    }

    /// Hydra repeats a prototype for every instancer that uses it, and files repeat shapes
    /// on their own.
    fn shape(&mut self, shape: Shape) -> u32 {
        // A few points tell most shapes apart. Those that agree there are compared.
        let mut few = DefaultHasher::new();
        few.write_usize(shape.triangles.len());
        for point in shape.points.iter().step_by(shape.points.len() / 100 + 1) {
            few.write(bytemuck::bytes_of(point));
        }
        let same = self.shapes.entry(few.finish()).or_default();
        if let Some(&known) = same
            .iter()
            .find(|&&known| self.scene.shapes[known as usize] == shape)
        {
            return known;
        }
        let index = self.scene.shapes.len() as u32;
        same.push(index);
        self.scene.shapes.push(shape);
        index
    }

    fn material(&mut self, prim: &'a Prim) -> Option<u32> {
        let path = prim.material.as_str();
        if path.is_empty() {
            return None;
        }
        if let Some(&known) = self.materials.get(path) {
            return Some(known);
        }
        let Some(material) = self.prims.get(path).copied() else {
            self.report(prim, format!("Its material {path} is not in the scene."));
            return None;
        };
        self.report(
            material,
            "It is a material, which is not shown yet. Shapes have their own color instead.",
        );
        let index = self.scene.materials.len() as u32;
        self.scene.materials.push(self.placer.name(material));
        self.materials.insert(path, index);
        Some(index)
    }

    /// Some faces of a mesh, set apart so that they can have another material.
    fn part_of_a_mesh(&mut self, prim: &'a Prim) {
        let parent = prim
            .path
            .rsplit_once('/')
            .and_then(|(parent, _)| self.prims.get(parent));
        if parent.is_some_and(|parent| parent.material != prim.material) {
            self.report(prim, "These faces have a material of their own. They have the material of the whole mesh instead.");
        }
    }

    fn light(
        &mut self,
        prim: &'a Prim,
        places: &Places,
        kind: lights::Kind,
    ) -> Result<(), cxx::Exception> {
        let light = self.numbers_of_light(prim)?;
        let lights = each(places)
            .map(|(path, to_world)| lights::placed(path, kind, &light, to_world, self.meters))
            .collect();
        let lights = self.all_or_none(prim, lights);
        // Copies can be stretched each in its own way, so one is named that really is.
        let stretched = lights.iter().find_map(|(light, instead)| {
            instead.map(|what| Missing {
                path: light.path.clone(),
                what: what.to_owned(),
            })
        });
        self.scene.missing.extend(stretched);
        self.scene
            .lights
            .extend(lights.into_iter().map(|(light, _)| light));
        Ok(())
    }

    fn dome_light(&mut self, prim: &'a Prim, places: &Places) -> Result<(), cxx::Exception> {
        let light = self.numbers_of_light(prim)?;
        if lights::has_beam(&light) {
            self.report(
                prim,
                "It is narrowed to a cone or focused, which is not shown.",
            );
        }
        let lights = each(places)
            .map(|(path, to_world)| lights::dome(path, &light, to_world))
            .collect();
        let lights = self.all_or_none(prim, lights);
        self.scene.dome_lights.extend(lights);
        Ok(())
    }

    /// All copies of a light or camera. What is wrong with one is wrong with all of them.
    fn all_or_none<T>(&mut self, prim: &'a Prim, copies: Result<Vec<T>, &str>) -> Vec<T> {
        copies.unwrap_or_else(|what| {
            self.report(prim, format!("{what} It is left out."));
            Vec::new()
        })
    }

    /// What a light says about itself, with colors in linear Rec. 709.
    fn numbers_of_light(&mut self, prim: &'a Prim) -> Result<bridge::Light, cxx::Exception> {
        let mut light = self.hydra.light(&prim.path)?;
        for (color, space) in [
            (&mut light.color, &light.color_space),
            (&mut light.focus_tint, &light.focus_tint_space),
        ] {
            if let Err(what) = color::make_linear(color, space) {
                self.report(prim, what);
            }
        }
        for what in lights::missing(&light) {
            self.report(prim, what);
        }
        Ok(light)
    }

    fn camera(&mut self, prim: &'a Prim, places: &Places) -> Result<(), cxx::Exception> {
        let camera = self.hydra.camera(&prim.path)?;
        for what in each(places)
            .take(1)
            .flat_map(|(_, to_world)| cameras::missing(&camera, to_world))
        {
            self.report(prim, what);
        }
        let cameras = each(places)
            .map(|(path, to_world)| cameras::camera(path, &camera, to_world))
            .collect();
        let cameras = self.all_or_none(prim, cameras);
        self.scene.cameras.extend(cameras);
        Ok(())
    }

    fn settings(&mut self) -> Result<(), cxx::Exception> {
        let settings = self.hydra.render_settings()?;
        if settings.path.is_empty() {
            return Ok(());
        }
        let mut report = |what: String| {
            self.scene.missing.push(Missing {
                path: settings.path.clone(),
                what,
            })
        };
        let camera = self
            .scene
            .cameras
            .iter()
            .position(|camera| camera.path == settings.camera);
        if camera.is_none() {
            report(format!(
                "It asks for the camera `{}`, which is not in the scene.",
                settings.camera
            ));
        }
        cameras::missing_settings(&settings)
            .into_iter()
            .for_each(|what| report(what.to_owned()));
        let picture = UVec2::new(settings.width.max(0) as u32, settings.height.max(0) as u32);
        self.scene.settings = Some(Settings {
            path: settings.path,
            camera,
            picture,
        });
        Ok(())
    }
}

/// Every copy of a light or a camera, with its path.
fn each(places: &Places) -> impl Iterator<Item = (String, DAffine3)> {
    places
        .iter()
        .enumerate()
        .map(|(copy, place)| (places.name.text(copy), place.to_world))
}
