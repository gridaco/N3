//! Things that glow. Surfaces choose them like lamps, and then one of their triangles.

use glam::Affine3A;

use super::light::tree::{Glow, Source};
use super::{Kind, Object, Scene, ShapeId};
use crate::Error;

impl Scene {
    /// What kind of thing an object is, if it glows.
    pub(super) fn glow_kind(&self, object: &Object) -> Option<Kind> {
        let material = self.materials.things.get(object.material.0);
        material.and_then(|shared| shared.thing.material.glow_kind())
    }

    /// Takes that from before a change, and from after it.
    pub(super) fn glow_changed(&mut self, before: Option<Kind>, now: Option<Kind>) {
        self.glowing_changed |= before != now;
        self.lights_changed |= before.or(now).is_some();
    }

    /// Every object that glows and that surfaces can choose, as a source of light. The order is
    /// that of `glowing`.
    pub(super) fn all_that_glows(
        &mut self,
        to_world: impl Fn(&Object) -> Affine3A,
    ) -> Result<Vec<Source>, Error> {
        if self.glowing_changed {
            let can_be_chosen = |object| {
                let kind = self.glow_kind(object);
                kind.is_some_and(|kind| self.ready.glow.contains(kind))
            };
            let all = self.objects.things.iter();
            let glowing = all.filter(|(_, object)| can_be_chosen(object));
            self.glowing = glowing.map(|(key, _)| key).collect();
            self.glowing_changed = false;
            // The card's table of objects says where they are in this list.
            self.objects.all_changed();
        }
        let mut sources = Vec::with_capacity(self.glowing.len() + self.lights.len());
        for number in 0..self.glowing.len() {
            let key = self.glowing[number];
            let object = self.objects.things.get(key);
            let object = *object.expect("without it, the list would be another one");
            let glow = self.glow_of(object.shape)?;
            let material = self.materials.things.get(object.material.0);
            let material = &material
                .expect("what an object uses stays in the scene")
                .thing;
            let brightness = material.material.brightness();
            sources.push(glow.placed(&to_world(&object), brightness, key.index));
        }
        Ok(sources)
    }

    /// A shape gets a tree over its triangles when something glows for the first time that has it.
    fn glow_of(&mut self, id: ShapeId) -> Result<Glow, Error> {
        let shape = self.shapes.things.get(id.0);
        let shape = &shape.expect("what an object uses stays in the scene").thing;
        if let Some(glow) = shape.glow {
            return Ok(glow);
        }
        let shape = self.shapes.change(id.0).expect("it was just there");
        self.geometry.read_light_tree(&self.gpu, &mut shape.thing)
    }
}
