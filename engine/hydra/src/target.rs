//! Where the things of a Hydra scene go.

use std::hash::Hash;

use glam::{DAffine3, Vec3};
use n3_render::{Error, Light, SceneError};

use crate::material::Look;
use crate::pictures::Pixels;
use crate::scene::Shape;

/// A scene of the renderer, or plain data.
///
/// With [`Error::Scene`] it refuses one thing, which is then listed as missing. Every
/// other error ends the update.
pub trait Target {
    type Picture: Copy + Eq + Hash;
    type Shape: Copy + Eq + Hash;
    type Material: Copy + Eq + Hash;
    type Object: Copy + Eq;
    type Light: Copy + Eq;

    fn add_picture(&mut self, picture: Pixels) -> Result<Self::Picture, Error>;
    fn remove_picture(&mut self, id: Self::Picture) -> Result<(), Error>;

    fn add_shape(&mut self, shape: Shape) -> Result<Self::Shape, Error>;
    fn set_shape(&mut self, id: Self::Shape, shape: Shape) -> Result<(), Error>;
    fn remove_shape(&mut self, id: Self::Shape) -> Result<(), Error>;

    fn add_material(&mut self, material: Material<Self>) -> Result<Self::Material, Error>;
    fn set_material(&mut self, id: Self::Material, material: Material<Self>) -> Result<(), Error>;
    fn remove_material(&mut self, id: Self::Material) -> Result<(), Error>;

    fn add_object(&mut self, object: Placed<Self>) -> Result<Self::Object, Error>;
    fn set_object(&mut self, id: Self::Object, object: Placed<Self>) -> Result<(), Error>;
    fn remove_object(&mut self, id: Self::Object) -> Result<(), Error>;

    fn add_light(&mut self, light: Light) -> Result<Self::Light, Error>;
    fn set_light(&mut self, id: Self::Light, light: Light) -> Result<(), Error>;
    fn remove_light(&mut self, id: Self::Light) -> Result<(), Error>;

    /// What comes from everywhere: how much of it arrives, and how much the camera sees.
    fn set_sky(&mut self, light: Vec3, backdrop: Vec3) -> Result<(), Error>;
}

pub enum Material<'a, T: Target + ?Sized> {
    /// Plain and dull, in this color. Without a color it is the shape's own.
    Matte(Option<Vec3>),
    /// Everything else. `pictures` are the ones that the steps of the look name by their
    /// places in this list.
    Look {
        look: &'a Look,
        pictures: &'a [T::Picture],
    },
}

/// A shape somewhere in the world.
#[derive(Debug, Clone)]
pub struct Placed<T: Target + ?Sized> {
    pub shape: T::Shape,
    pub material: T::Material,
    pub to_world: DAffine3,
}

/// Takes apart what a target answers. The inner error says why it refuses this one thing.
pub fn refused<Id>(answer: Result<Id, Error>) -> Result<Result<Id, String>, Error> {
    match answer {
        Ok(id) => Ok(Ok(id)),
        // We only name what we have put there. If that is unknown, this is another scene.
        Err(error @ Error::Scene(SceneError::Unknown(_) | SceneError::InUse(_))) => Err(error),
        Err(Error::Scene(reason)) => Ok(Err(format!("The renderer refuses it: {reason}."))),
        Err(error) => Err(error),
    }
}

/// For taking away what may not be there any more.
pub fn if_there(answer: Result<(), Error>) -> Result<(), Error> {
    match answer {
        Err(Error::Scene(_)) => Ok(()),
        answer => answer,
    }
}

/// Plain data, for [`Stage::read`](crate::Stage::read). The names of things are their
/// places in these lists. What was removed leaves a gap.
#[derive(Debug, Clone, Default)]
pub struct Plain {
    pub pictures: Vec<Option<Pixels>>,
    pub shapes: Vec<Option<Shape>>,
    pub materials: Vec<Option<PlainMaterial>>,
    pub objects: Vec<Option<Placed<Plain>>>,
    pub lights: Vec<Option<Light>>,
}

/// A [`Material`] that is kept.
#[derive(Debug, Clone, PartialEq)]
pub enum PlainMaterial {
    Matte(Option<Vec3>),
    Look {
        look: Box<Look>,
        pictures: Vec<usize>,
    },
}

fn add<T>(list: &mut Vec<Option<T>>, thing: T) -> usize {
    list.push(Some(thing));
    list.len() - 1
}

/// The place in one of the lists where something is.
fn at<'a, T>(
    list: &'a mut [Option<T>],
    id: usize,
    what: &'static str,
) -> Result<&'a mut Option<T>, Error> {
    let place = list.get_mut(id).filter(|place| place.is_some());
    Ok(place.ok_or(SceneError::Unknown(what))?)
}

impl Plain {
    fn check(&mut self, object: &Placed<Self>) -> Result<(), Error> {
        at(&mut self.shapes, object.shape, "shape")?;
        at(&mut self.materials, object.material, "material")?;
        Ok(())
    }

    fn keep(&mut self, material: Material<Self>) -> Result<PlainMaterial, Error> {
        Ok(match material {
            Material::Matte(color) => PlainMaterial::Matte(color),
            Material::Look { look, pictures } => {
                for &picture in pictures {
                    at(&mut self.pictures, picture, "texture")?;
                }
                PlainMaterial::Look {
                    look: Box::new(look.clone()),
                    pictures: pictures.to_vec(),
                }
            }
        })
    }

    /// Like the renderer, this keeps what is still in use.
    fn check_unused(
        &self,
        uses: impl Fn(&Placed<Self>) -> bool,
        what: &'static str,
    ) -> Result<(), Error> {
        if self.objects.iter().flatten().any(uses) {
            return Err(SceneError::InUse(what).into());
        }
        Ok(())
    }
}

impl Target for Plain {
    type Picture = usize;
    type Shape = usize;
    type Material = usize;
    type Object = usize;
    type Light = usize;

    fn add_picture(&mut self, picture: Pixels) -> Result<usize, Error> {
        Ok(add(&mut self.pictures, picture))
    }

    fn remove_picture(&mut self, id: usize) -> Result<(), Error> {
        let uses = |material: &PlainMaterial| match material {
            PlainMaterial::Look { pictures, .. } => pictures.contains(&id),
            PlainMaterial::Matte(_) => false,
        };
        if self.materials.iter().flatten().any(uses) {
            return Err(SceneError::InUse("texture").into());
        }
        *at(&mut self.pictures, id, "texture")? = None;
        Ok(())
    }

    fn add_shape(&mut self, shape: Shape) -> Result<usize, Error> {
        Ok(add(&mut self.shapes, shape))
    }

    fn set_shape(&mut self, id: usize, shape: Shape) -> Result<(), Error> {
        *at(&mut self.shapes, id, "shape")? = Some(shape);
        Ok(())
    }

    fn remove_shape(&mut self, id: usize) -> Result<(), Error> {
        self.check_unused(|object| object.shape == id, "shape")?;
        *at(&mut self.shapes, id, "shape")? = None;
        Ok(())
    }

    fn add_material(&mut self, material: Material<Self>) -> Result<usize, Error> {
        let material = self.keep(material)?;
        Ok(add(&mut self.materials, material))
    }

    fn set_material(&mut self, id: usize, material: Material<Self>) -> Result<(), Error> {
        let material = self.keep(material)?;
        *at(&mut self.materials, id, "material")? = Some(material);
        Ok(())
    }

    fn remove_material(&mut self, id: usize) -> Result<(), Error> {
        self.check_unused(|object| object.material == id, "material")?;
        *at(&mut self.materials, id, "material")? = None;
        Ok(())
    }

    fn add_object(&mut self, object: Placed<Self>) -> Result<usize, Error> {
        self.check(&object)?;
        Ok(add(&mut self.objects, object))
    }

    fn set_object(&mut self, id: usize, object: Placed<Self>) -> Result<(), Error> {
        self.check(&object)?;
        *at(&mut self.objects, id, "object")? = Some(object);
        Ok(())
    }

    fn remove_object(&mut self, id: usize) -> Result<(), Error> {
        *at(&mut self.objects, id, "object")? = None;
        Ok(())
    }

    fn add_light(&mut self, light: Light) -> Result<usize, Error> {
        Ok(add(&mut self.lights, light))
    }

    fn set_light(&mut self, id: usize, light: Light) -> Result<(), Error> {
        *at(&mut self.lights, id, "light")? = Some(light);
        Ok(())
    }

    fn remove_light(&mut self, id: usize) -> Result<(), Error> {
        *at(&mut self.lights, id, "light")? = None;
        Ok(())
    }

    fn set_sky(&mut self, _: Vec3, _: Vec3) -> Result<(), Error> {
        // Plain data lists every dome by itself.
        Ok(())
    }
}
