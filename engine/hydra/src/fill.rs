//! A scene of the renderer as a target, and cameras in the renderer's words.

#[cfg(test)]
mod drawn;

use bytemuck::NoUninit;
use glam::{Vec3, Vec4};
use n3_render as render;
use n3_render::wgpu::TextureFormat;

use crate::material::{Act, Look};
use crate::pictures::Pixels;
use crate::scene::{Camera, NamedValues, Projection, Shape, Values};
use crate::tangents;
use crate::target::{Light, Material, Placed, Target};
use crate::values::DISPLAY_COLOR;

impl Target for render::Scene {
    type Picture = render::TextureId;
    type Shape = render::ShapeId;
    type Material = render::MaterialId;
    type Object = render::ObjectId;
    type Light = render::LightId;

    fn takes(&self, format: TextureFormat) -> bool {
        self.takes(format)
    }

    fn add_picture(&mut self, picture: Pixels) -> Result<render::TextureId, render::Error> {
        self.add_texture(&render::Texture {
            size: picture.size,
            format: picture.format,
            bytes: &picture.bytes,
        })
    }

    fn remove_picture(&mut self, id: render::TextureId) -> Result<(), render::Error> {
        Ok(self.remove_texture(id)?)
    }

    fn add_shape(&mut self, shape: Shape) -> Result<render::ShapeId, render::Error> {
        if let Some(curves) = &shape.curves {
            self.add_curves(&render::Curves {
                points: &shape.points,
                radii: &curves.radii,
                counts: &curves.counts,
                named: &named(&shape),
            })
        } else {
            with_borrowed(&shape, |shape| self.add_shape(shape))
        }
    }

    fn set_shape(&mut self, id: render::ShapeId, shape: Shape) -> Result<(), render::Error> {
        if let Some(curves) = &shape.curves {
            self.set_curves(
                id,
                &render::Curves {
                    points: &shape.points,
                    radii: &curves.radii,
                    counts: &curves.counts,
                    named: &named(&shape),
                },
            )
        } else {
            with_borrowed(&shape, |shape| self.set_shape(id, shape))
        }
    }

    fn remove_shape(&mut self, id: render::ShapeId) -> Result<(), render::Error> {
        Ok(self.remove_shape(id)?)
    }

    fn add_material(
        &mut self,
        material: Material<Self>,
    ) -> Result<render::MaterialId, render::Error> {
        self.add_material(material.into())
    }

    fn set_material(
        &mut self,
        id: render::MaterialId,
        material: Material<Self>,
    ) -> Result<(), render::Error> {
        self.set_material(id, material.into())
    }

    fn remove_material(&mut self, id: render::MaterialId) -> Result<(), render::Error> {
        Ok(self.remove_material(id)?)
    }

    fn add_object(&mut self, object: Placed<Self>) -> Result<render::ObjectId, render::Error> {
        let role = role_of(&object);
        let id = self.add_object(object.into())?;
        self.set_role(id, role)?;
        Ok(id)
    }

    fn set_object(
        &mut self,
        id: render::ObjectId,
        object: Placed<Self>,
    ) -> Result<(), render::Error> {
        let role = role_of(&object);
        self.set_object(id, object.into())?;
        Ok(self.set_role(id, role)?)
    }

    fn remove_object(&mut self, id: render::ObjectId) -> Result<(), render::Error> {
        Ok(self.remove_object(id)?)
    }

    fn add_light(&mut self, light: Light<Self>) -> Result<render::LightId, render::Error> {
        Ok(self.add_light(light.into())?)
    }

    fn set_light(&mut self, id: render::LightId, light: Light<Self>) -> Result<(), render::Error> {
        Ok(self.set_light(id, light.into())?)
    }

    fn remove_light(&mut self, id: render::LightId) -> Result<(), render::Error> {
        Ok(self.remove_light(id)?)
    }

    fn set_sky(&mut self, light: Vec3, backdrop: Option<Vec3>) -> Result<(), render::Error> {
        Ok(self.set_sky(render::Sky { light, backdrop })?)
    }
}

/// What is unlit gives no light to matte things, but still throws shadows.
fn role_of(object: &Placed<render::Scene>) -> render::Role {
    let mut role = render::Role::default();
    role.seen_by.set(render::Rays::MATTE, !object.is_unlit);
    role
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

impl From<Light<render::Scene>> for render::Light {
    fn from(light: Light<render::Scene>) -> Self {
        match light {
            Light::Lamp(light) => light,
            Light::Sky {
                picture,
                to_world,
                radiance,
                seen_by_camera,
            } => Self {
                form: render::LightForm::Dome { picture, to_world },
                radiance,
                beam: None,
                seen_by_camera,
            },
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
            lens: self.lens.map(|lens| render::Lens {
                radius: lens.radius,
                focus: lens.focus,
            }),
        }
    }
}

impl From<Material<'_, render::Scene>> for render::Material {
    fn from(material: Material<render::Scene>) -> Self {
        match material {
            Material::Matte(color) => matte(color),
            Material::Look { look, pictures } => with_network(look, pictures),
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

fn with_network(look: &Look, pictures: &[render::TextureId]) -> render::Material {
    let mut network = render::Network::default();
    let mut wires: Vec<render::Wire> = Vec::with_capacity(look.steps.len());
    for step in &look.steps {
        let input = |place: usize| wires[step.inputs[place].0 as usize];
        let step = match &step.act {
            Act::Value(value) => render::Step::Value(*value),
            Act::Named {
                name, otherwise, ..
            } => render::Step::Named {
                name: name.clone(),
                otherwise: *otherwise,
            },
            Act::Tangent(places) => render::Step::Named {
                name: tangents::name(places).into(),
                // The renderer then takes some direction along the surface.
                otherwise: Vec4::ZERO,
            },
            Act::Position(space) => render::Step::Position(*space),
            Act::Normal(space) => render::Step::Normal(*space),
            Act::Picture {
                picture,
                beyond,
                otherwise,
            } => render::Step::Texture {
                texture: pictures[*picture as usize],
                place: input(0),
                beyond: *beyond,
                otherwise: *otherwise,
            },
            Act::Bend => render::Step::Bend {
                normal: input(0),
                tangent: input(1),
            },
            Act::ToWorld => render::Step::ToWorld(input(0)),
            Act::Mix => render::Step::Mix {
                from: input(0),
                to: input(1),
                share: input(2),
            },
            Act::Choose => render::Step::Choose {
                this: input(0),
                that: input(1),
                then: input(2),
                otherwise: input(3),
            },
            Act::Pick(places) => render::Step::Pick(input(0), *places),
            Act::Combine => render::Step::Combine([input(0), input(1), input(2), input(3)]),
            Act::Transform(rows) => render::Step::Transform(input(0), *rows),
            Act::Noise { octaves } => render::Step::Noise {
                place: input(0),
                octaves: *octaves,
                lacunarity: input(1),
                diminish: input(2),
            },
            Act::Unary(act) => render::Step::Unary(*act, input(0)),
            Act::Binary(act) => render::Step::Binary(*act, input(0), input(1)),
        };
        wires.push(network.add(step));
    }
    for (setting, wire) in &look.made {
        network.set(*setting, wires[wire.0 as usize]);
    }
    render::Material {
        settings: look.settings,
        network,
    }
}

/// Calls `take` with a shape in the renderer's words.
pub fn with_borrowed<Taken>(shape: &Shape, take: impl FnOnce(&render::Shape) -> Taken) -> Taken {
    take(&render::Shape {
        points: &shape.points,
        triangles: &shape.triangles,
        normals: shape.normals.as_ref().map(borrowed),
        named: &named(shape),
    })
}

fn named(shape: &Shape) -> Vec<(&str, render::NamedValues<'_>)> {
    shape
        .named
        .iter()
        .map(|(name, values)| {
            let values = match values {
                NamedValues::One(values) => render::NamedValues::One(borrowed(values)),
                NamedValues::Two(values) => render::NamedValues::Two(borrowed(values)),
                NamedValues::Three(values) => render::NamedValues::Three(borrowed(values)),
                NamedValues::Four(values) => render::NamedValues::Four(borrowed(values)),
            };
            (&**name, values)
        })
        .collect()
}

/// Values in the renderer's words.
pub fn borrowed<T: NoUninit>(values: &Values<T>) -> render::Values<'_, T> {
    match values {
        Values::Everywhere(value) => render::Values::Everywhere(*value),
        Values::Triangles(values) => render::Values::Triangles(values),
        Values::Points(values) => render::Values::Points(values),
        Values::Corners(values) => render::Values::Corners(values.as_flattened()),
    }
}
