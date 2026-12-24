//! A scene of the renderer as a target, and cameras in the renderer's words.

use glam::{Vec3, Vec4};
use n3_render as render;

use crate::scene::{Camera, Projection, Shape, Values};
use crate::target::{Placed, Target};

impl Target for render::Scene {
    type Shape = render::ShapeId;
    type Material = render::MaterialId;
    type Object = render::ObjectId;
    type Light = render::LightId;

    fn add_shape(&mut self, shape: Shape) -> Result<render::ShapeId, render::Error> {
        with_borrowed(&shape, |shape| self.add_shape(shape))
    }

    fn set_shape(&mut self, id: render::ShapeId, shape: Shape) -> Result<(), render::Error> {
        with_borrowed(&shape, |shape| self.set_shape(id, shape))
    }

    fn remove_shape(&mut self, id: render::ShapeId) -> Result<(), render::Error> {
        Ok(self.remove_shape(id)?)
    }

    fn add_material(&mut self, color: Option<Vec3>) -> Result<render::MaterialId, render::Error> {
        self.add_material(matte(color))
    }

    fn set_material(
        &mut self,
        id: render::MaterialId,
        color: Option<Vec3>,
    ) -> Result<(), render::Error> {
        self.set_material(id, matte(color))
    }

    fn remove_material(&mut self, id: render::MaterialId) -> Result<(), render::Error> {
        Ok(self.remove_material(id)?)
    }

    fn add_object(&mut self, object: Placed<Self>) -> Result<render::ObjectId, render::Error> {
        Ok(self.add_object(object.into())?)
    }

    fn set_object(
        &mut self,
        id: render::ObjectId,
        object: Placed<Self>,
    ) -> Result<(), render::Error> {
        Ok(self.set_object(id, object.into())?)
    }

    fn remove_object(&mut self, id: render::ObjectId) -> Result<(), render::Error> {
        Ok(self.remove_object(id)?)
    }

    fn add_light(&mut self, light: render::Light) -> Result<render::LightId, render::Error> {
        Ok(self.add_light(light)?)
    }

    fn set_light(
        &mut self,
        id: render::LightId,
        light: render::Light,
    ) -> Result<(), render::Error> {
        Ok(self.set_light(id, light)?)
    }

    fn remove_light(&mut self, id: render::LightId) -> Result<(), render::Error> {
        Ok(self.remove_light(id)?)
    }

    fn set_sky(&mut self, light: Vec3, backdrop: Vec3) -> Result<(), render::Error> {
        Ok(self.set_sky(render::Sky { light, backdrop })?)
    }
}

impl From<Placed<render::Scene>> for render::Object {
    fn from(object: Placed<render::Scene>) -> Self {
        Self {
            shape: object.shape,
            material: object.material,
            to_world: object.to_world,
        }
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

/// Without a color, it is the shape's own.
fn matte(color: Option<Vec3>) -> render::Material {
    let mut material = render::Material::matte(color.unwrap_or(Vec3::ONE));
    if color.is_none() {
        let own = material.network.add(render::Step::Named {
            name: DISPLAY_COLOR.into(),
            otherwise: Vec4::ONE,
        });
        material.network.set(render::Setting::BaseColor, own);
    }
    material
}

/// What the color of a shape is called.
const DISPLAY_COLOR: &str = "displayColor";

/// Calls `take` with a shape in the renderer's words.
fn with_borrowed<Taken>(shape: &Shape, take: impl FnOnce(&render::Shape) -> Taken) -> Taken {
    let color = shape.colors.as_ref().map(|colors| {
        let colors = render::NamedValues::Three(borrowed_values(colors));
        (DISPLAY_COLOR, colors)
    });
    take(&render::Shape {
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
