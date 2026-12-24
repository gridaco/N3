//! Where the things of a Hydra scene go.

use std::hash::Hash;

use glam::{DAffine3, Vec3};
use n3_render::{Error, Light, SceneError};

use crate::scene::Shape;

/// A scene of the renderer, or plain data.
///
/// With [`Error::Scene`] it refuses one thing, which is then listed as missing. Every
/// other error ends the update.
pub trait Target {
    type Shape: Copy + Eq + Hash;
    type Material: Copy + Eq + Hash;
    type Object: Copy + Eq;
    type Light: Copy + Eq;

    fn add_shape(&mut self, shape: Shape) -> Result<Self::Shape, Error>;
    fn set_shape(&mut self, id: Self::Shape, shape: Shape) -> Result<(), Error>;
    fn remove_shape(&mut self, id: Self::Shape) -> Result<(), Error>;

    /// Without a color it is the shape's own.
    fn add_material(&mut self, color: Option<Vec3>) -> Result<Self::Material, Error>;
    fn set_material(&mut self, id: Self::Material, color: Option<Vec3>) -> Result<(), Error>;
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

/// Plain data, for [`Stage::read`](crate::Stage::read). The names of things are their
/// places in these lists. What was removed leaves a gap.
#[derive(Debug, Clone, Default)]
pub struct Plain {
    pub shapes: Vec<Option<Shape>>,
    pub colors: Vec<Option<Option<Vec3>>>,
    pub objects: Vec<Option<Placed<Plain>>>,
    pub lights: Vec<Option<Light>>,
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
        at(&mut self.colors, object.material, "material")?;
        Ok(())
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
    type Shape = usize;
    type Material = usize;
    type Object = usize;
    type Light = usize;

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

    fn add_material(&mut self, color: Option<Vec3>) -> Result<usize, Error> {
        Ok(add(&mut self.colors, color))
    }

    fn set_material(&mut self, id: usize, color: Option<Vec3>) -> Result<(), Error> {
        *at(&mut self.colors, id, "material")? = Some(color);
        Ok(())
    }

    fn remove_material(&mut self, id: usize) -> Result<(), Error> {
        self.check_unused(|object| object.material == id, "material")?;
        *at(&mut self.colors, id, "material")? = None;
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
