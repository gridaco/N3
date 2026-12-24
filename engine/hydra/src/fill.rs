//! Puts what was read into a scene of the renderer.

use std::collections::HashMap;

use glam::{UVec2, Vec3, vec2};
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
            shapes.push(match scene.add_shape(&borrowed(shape)) {
                Ok(id) => Ok(id),
                Err(render::Error::Scene(reason)) => Err(reason),
                Err(error) => return Err(error),
            });
        }
        // Objects of one color share a material.
        let mut materials = Materials::default();
        for (index, object) in self.objects.iter().enumerate() {
            let material = materials.of_color(object.color, scene);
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
        });
        Ok(filled)
    }
}

impl Camera {
    /// The renderer's camera for a picture of `size` pixels. When the camera has other
    /// proportions, the picture shows more on two sides and never less.
    pub fn for_picture(&self, size: UVec2) -> render::Camera {
        let aspect = size.x as f32 / size.y as f32;
        let middle = (self.window_low + self.window_high) / 2.0;
        // Negative where the camera is mirrored.
        let half = (self.window_high - self.window_low) / 2.0;
        let (width, height) = (half.x.abs(), half.y.abs());
        let half = vec2(width.max(height * aspect), height.max(width / aspect)).copysign(half);
        render::Camera {
            to_world: self.to_world,
            projection: match self.projection {
                Projection::Perspective => render::Projection::Perspective,
                Projection::Orthographic => render::Projection::Parallel,
            },
            window_low: middle - half,
            window_high: middle + half,
            near: self.near,
            far: self.far,
        }
    }
}

/// The materials so far, one for each color.
#[derive(Default)]
struct Materials {
    of_shapes: Option<render::MaterialId>,
    by_color: HashMap<[u32; 3], render::MaterialId>,
}

impl Materials {
    fn of_color(&mut self, color: Option<Vec3>, scene: &mut render::Scene) -> render::MaterialId {
        match color {
            Some(color) => *self
                .by_color
                .entry(color.to_array().map(f32::to_bits))
                .or_insert_with(|| {
                    scene.add_material(render::Material {
                        base_color: render::BaseColor::Value(color),
                    })
                }),
            None => *self.of_shapes.get_or_insert_with(|| {
                scene.add_material(render::Material {
                    base_color: render::BaseColor::Shape,
                })
            }),
        }
    }
}

fn borrowed(shape: &Shape) -> render::Shape<'_> {
    render::Shape {
        points: &shape.points,
        triangles: &shape.triangles,
        normals: shape.normals.as_ref().map(borrowed_values),
        colors: shape.colors.as_ref().map(borrowed_values),
    }
}

fn borrowed_values(values: &Values) -> render::Values<'_> {
    match values {
        Values::Everywhere(value) => render::Values::Everywhere(*value),
        Values::Triangles(values) => render::Values::Triangles(values),
        Values::Points(values) => render::Values::Points(values),
        Values::Corners(values) => render::Values::Corners(values.as_flattened()),
    }
}

#[cfg(test)]
mod tests {
    use glam::{DAffine3, Vec2, uvec2};

    use super::*;

    fn camera(low: Vec2, high: Vec2) -> Camera {
        Camera {
            path: "/Camera".to_owned(),
            to_world: DAffine3::IDENTITY,
            projection: Projection::Perspective,
            window_low: low,
            window_high: high,
            near: 0.1,
            far: 100.0,
            exposure: 1.0,
        }
    }

    /// The window of a picture of `size` pixels, taken with a camera with this window.
    fn window(low: Vec2, high: Vec2, size: UVec2) -> [Vec2; 2] {
        let camera = camera(low, high).for_picture(size);
        [camera.window_low, camera.window_high]
    }

    #[test]
    fn pictures_show_more_than_the_camera_and_never_less() {
        let (low, high) = (vec2(-2.0, -1.0), vec2(2.0, 1.0));
        assert_eq!(window(low, high, uvec2(200, 100)), [low, high]);
        assert_eq!(
            window(low, high, uvec2(100, 100)),
            [vec2(-2.0, -2.0), vec2(2.0, 2.0)]
        );
        assert_eq!(
            window(low, high, uvec2(400, 100)),
            [vec2(-4.0, -1.0), vec2(4.0, 1.0)]
        );
    }

    #[test]
    fn what_is_off_center_or_mirrored_stays_so() {
        let (low, high) = (vec2(3.0, 0.0), vec2(1.0, 1.0));
        assert_eq!(
            window(low, high, uvec2(100, 100)),
            [vec2(3.0, -0.5), vec2(1.0, 1.5)]
        );
    }
}
