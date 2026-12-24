//! A whole scene as plain data.

use std::collections::HashMap;

use crate::follow::Following;
use crate::scene::{Light, Object, Scene};
use crate::target::{Plain, Target};

/// For everything that keeps its things in the lists of [`Plain`].
impl<T> Following<T>
where
    T: Target<Shape = usize, Material = usize, Object = usize, Light = usize>,
{
    /// What has been followed so far, in the order of the file.
    pub fn scene(&self, mut plain: Plain) -> Scene {
        let mut scene = Scene {
            cameras: self.cameras().to_vec(),
            settings: self.settings().cloned(),
            missing: self.missing(),
            ..Default::default()
        };
        let mut surfaces: Vec<_> = self.shown.surfaces.iter().collect();
        surfaces.sort_by_cached_key(|(path, _)| self.things.order(path));
        let (mut shapes, mut materials) = (HashMap::new(), HashMap::new());
        for (path, surface) in surfaces {
            let Some(name) = self.things.name(path) else {
                continue;
            };
            scene.names.push((scene.objects.len(), name));
            let material = self
                .things
                .get(path)
                .map(|thing| thing.prim.material.as_str());
            let material = material.filter(|path| self.things.get(path).is_some());
            let mut material = material.map(|path| (path, materials.get(path).copied()));
            for (copy, object) in surface.shown() {
                let placed = plain.objects[object]
                    .take()
                    .expect("every object is there once");
                let shape = *shapes.entry(placed.shape).or_insert_with(|| {
                    let shape = plain.shapes[placed.shape].take();
                    scene.shapes.push(shape.expect("every shape is there once"));
                    scene.shapes.len() as u32 - 1
                });
                let material = material.as_mut().map(|(path, known)| {
                    *known.get_or_insert_with(|| {
                        scene.materials.push(self.things.first_name(path));
                        let index = scene.materials.len() as u32 - 1;
                        materials.insert(*path, index);
                        index
                    })
                });
                scene.copies.push(copy as u32);
                scene.objects.push(Object {
                    to_world: placed.to_world,
                    mirrored: placed.to_world.matrix3.determinant() < 0.0,
                    shape,
                    material,
                    color: plain.colors[placed.material].flatten(),
                });
            }
        }
        let mut lights: Vec<_> = self.shown.lamps.sent().collect();
        lights.sort_by_cached_key(|(path, copy, _)| (self.things.order(path), *copy));
        let lights = lights.into_iter().filter_map(|(path, copy, light)| {
            Some(Light {
                path: self.things.name(path)?.text(copy),
                light: plain.lights[light].take()?,
            })
        });
        scene.lights = lights.collect();
        scene.dome_lights = self.shown.lamps.domes().cloned().collect();
        scene.dome_lights.sort_by(|a, b| a.path.cmp(&b.path));
        scene
    }
}
