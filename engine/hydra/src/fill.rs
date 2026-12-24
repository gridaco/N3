//! Puts what was read into a scene of the renderer.

use std::collections::HashMap;

use glam::{Vec3, Vec4};
use n3_render as render;

use crate::scene::{Camera, Missing, Projection, Scene, Shape, Values};

/// What became of a [`Scene`] in the renderer.
#[derive(Debug, Clone, Default)]
pub struct Filled {
    /// The renderer's name for each of [`Scene::objects`]. The ones it refused have none.
    pub objects: Vec<Option<render::ObjectId>>,
    /// What the renderer does not show, or not as the scene has it. [`Scene::missing`]
    /// does not have these.
    pub missing: Vec<Missing>,
}

impl Scene {
    /// Adds everything to a scene of the renderer. What it refuses is listed and does not
    /// stop the rest. An error means that nothing more can be added at all.
    pub fn fill(&self, scene: &mut render::Scene) -> Result<Filled, render::Error> {
        let mut filled = Filled::default();
        let mut shapes = Vec::with_capacity(self.shapes.len());
        for shape in &self.shapes {
            // A refused shape is reported once for each object that has it.
            shapes.push(match add_shape(shape, scene) {
                Ok(id) => Ok(id),
                Err(render::Error::Scene(reason)) => Err(reason),
                Err(error) => return Err(error),
            });
        }
        // Objects of one color share a material.
        let mut materials = Materials::default();
        for (index, object) in self.objects.iter().enumerate() {
            let material = materials.of_color(object.color, scene)?;
            let placed = shapes[object.shape as usize].clone().and_then(|shape| {
                scene.add_object(render::Object {
                    shape,
                    material,
                    to_world: object.to_world,
                })
            });
            filled.objects.push(placed.as_ref().ok().copied());
            if let Err(reason) = placed {
                filled.missing.push(Missing {
                    path: self.object_path(index),
                    what: format!("The renderer refuses it: {reason}."),
                });
            }
        }
        for light in &self.rect_lights {
            let added = scene.add_light(render::Light {
                form: render::LightForm::Rectangle {
                    center: light.center,
                    right: light.right,
                    up: light.up,
                },
                radiance: light.radiance,
                beam: None,
                seen_by_camera: light.seen_by_camera,
            });
            if let Err(reason) = added {
                filled.missing.push(Missing {
                    path: light.path.clone(),
                    what: format!("The renderer refuses it: {reason}."),
                });
            }
        }
        let domes = self.dome_lights.iter();
        scene.set_sky(render::Sky {
            light: domes.clone().map(|dome| dome.radiance).sum(),
            backdrop: domes
                .filter(|dome| dome.seen_by_camera)
                .map(|dome| dome.radiance)
                .sum(),
        })?;
        Ok(filled)
    }
}

impl Camera {
    /// The same camera in the renderer's words.
    pub fn for_renderer(&self) -> render::Camera {
        render::Camera {
            to_world: self.to_world,
            projection: match self.projection {
                Projection::Perspective => render::Projection::Perspective,
                Projection::Orthographic => render::Projection::Parallel,
            },
            window_low: self.window_low,
            window_high: self.window_high,
            near: self.near,
            far: self.far,
        }
    }
}

/// The materials so far, one for each color. Without a color, it is the shape's own.
#[derive(Default)]
struct Materials(HashMap<Option<[u32; 3]>, render::MaterialId>);

impl Materials {
    fn of_color(
        &mut self,
        color: Option<Vec3>,
        scene: &mut render::Scene,
    ) -> Result<render::MaterialId, render::Error> {
        let key = color.map(|color| color.to_array().map(f32::to_bits));
        if let Some(known) = self.0.get(&key) {
            return Ok(*known);
        }
        let mut material = render::Material::matte(color.unwrap_or(Vec3::ONE));
        if color.is_none() {
            let own = material.network.add(render::Step::Named {
                name: DISPLAY_COLOR.into(),
                otherwise: Vec4::ONE,
            });
            material.network.set(render::Setting::BaseColor, own);
        }
        let material = scene.add_material(material)?;
        self.0.insert(key, material);
        Ok(material)
    }
}

/// What the color of a shape is called.
const DISPLAY_COLOR: &str = "displayColor";

fn add_shape(shape: &Shape, scene: &mut render::Scene) -> Result<render::ShapeId, render::Error> {
    let color = shape.colors.as_ref().map(|colors| {
        let colors = render::NamedValues::Three(borrowed_values(colors));
        (DISPLAY_COLOR, colors)
    });
    scene.add_shape(&render::Shape {
        points: &shape.points,
        triangles: &shape.triangles,
        normals: shape.normals.as_ref().map(borrowed_values),
        named: color.as_slice(),
    })
}

fn borrowed_values(values: &Values) -> render::Values<'_, Vec3> {
    match values {
        Values::Everywhere(value) => render::Values::Everywhere(*value),
        Values::Triangles(values) => render::Values::Triangles(values),
        Values::Points(values) => render::Values::Points(values),
        Values::Corners(values) => render::Values::Corners(values.as_flattened()),
    }
}
