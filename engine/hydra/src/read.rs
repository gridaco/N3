//! A whole scene as plain data.

use std::collections::HashMap;

use crate::follow::Following;
use crate::scene::{Light, Material, Object, Scene};
use crate::target::{Plain, PlainMaterial, Target};

/// For everything that keeps its things in the lists of [`Plain`].
impl<T> Following<T>
where
    T: Target<Picture = usize, Shape = usize, Material = usize, Object = usize, Light = usize>,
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
        let mut pictures = HashMap::new();
        for (path, surface) in surfaces {
            let Some(name) = self.things.name(path) else {
                continue;
            };
            scene.names.push((scene.objects.len(), name));
            for (material, copy, object) in surface.shown_by_piece() {
                let placed = plain.objects[object]
                    .take()
                    .expect("every object is there once");
                let shape = *shapes.entry(placed.shape).or_insert_with(|| {
                    let shape = plain.shapes[placed.shape].take();
                    scene.shapes.push(shape.expect("every shape is there once"));
                    scene.shapes.len() as u32 - 1
                });
                let (color, look) = match &plain.materials[placed.material] {
                    Some(PlainMaterial::Matte(color)) => (*color, None),
                    Some(PlainMaterial::Look { look, pictures }) => (None, Some((look, pictures))),
                    None => unreachable!("materials stay as long as something has them"),
                };
                let is_there = self.things.get(material).is_some();
                let material = is_there.then(|| {
                    let made = look.map(|_| placed.material);
                    *materials.entry((material, made)).or_insert_with(|| {
                        let look = look.map(|(look, used)| {
                            let used = used.iter().map(|&picture| {
                                *pictures.entry(picture).or_insert_with(|| {
                                    let pixels = plain.pictures[picture].take();
                                    let pixels = pixels.expect("every picture is there once");
                                    scene.pictures.push(pixels);
                                    scene.pictures.len() - 1
                                })
                            });
                            (look.as_ref().clone(), used.collect())
                        });
                        let path = self.things.first_name(material);
                        scene.materials.push(Material { path, look });
                        scene.materials.len() as u32 - 1
                    })
                });
                scene.copies.push(copy as u32);
                scene.objects.push(Object {
                    to_world: placed.to_world,
                    mirrored: placed.to_world.matrix3.determinant() < 0.0,
                    shape,
                    material,
                    color,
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
