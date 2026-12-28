//! Things that glow. Surfaces choose them like lamps, and then one of their triangles.

use glam::Affine3A;

use super::geometry::Stored;
use super::light::tree::Source;
use super::slots::Key;
use super::{Kind, Kinds, Object, Scene, ShapeId, StoredObject};
use crate::Error;

impl Scene {
    /// What kind of thing an object is, if it glows and surfaces can choose it. If only some rays
    /// see it, only those that meet it bring its light, and nobody chooses in vain.
    pub(super) fn glow_kind(&self, stored: &StoredObject) -> Option<Kind> {
        // A curve can give off light when hit. Only triangles take part in direct light sampling.
        if self.shape(stored.object.shape).triangles.is_empty() {
            return None;
        }
        self.emission(stored)
    }

    pub(super) fn emission(&self, StoredObject { object, role }: &StoredObject) -> Option<Kind> {
        if !role.is_seen_from_surfaces() {
            return None;
        }
        let material = self.materials.things.get(object.material.0);
        material.and_then(|shared| shared.thing.material.glow_kind())
    }

    /// Takes that from before a change, and from after it.
    pub(super) fn glow_changed(&mut self, before: Option<Kind>, now: Option<Kind>) {
        if before != now {
            self.glowing_changed = true;
            self.glow_kinds = None;
        }
        self.lights_changed |= before.or(now).is_some();
    }

    /// That of all objects together.
    pub(super) fn glow_kinds(&mut self) -> Kinds {
        if let Some(kinds) = self.glow_kinds {
            return kinds;
        }
        let objects = self.objects.things.iter();
        let kinds = objects
            .filter_map(|(_, object)| self.glow_kind(object))
            .collect();
        self.glow_kinds = Some(kinds);
        kinds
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
        self.grow_light_trees()?;
        let mut sources = Vec::with_capacity(self.glowing.len() + self.lights.len());
        for (key, object) in self.all_glowing() {
            let glow = self.shape(object.shape).glow;
            let glow = glow.expect("every shape that glows has a tree by now");
            let material = self.materials.things.get(object.material.0);
            let material = material.expect("what an object uses stays in the scene");
            let brightness = material.thing.material.brightness();
            sources.push(glow.placed(&to_world(object), brightness, key.index));
        }
        Ok(sources)
    }

    fn all_glowing(&self) -> impl Iterator<Item = (Key, &Object)> {
        self.glowing.iter().map(|&key| {
            let stored = self.objects.things.get(key);
            let stored = stored.expect("without it, the list would be another one");
            (key, &stored.object)
        })
    }

    fn shape(&self, id: ShapeId) -> &Stored {
        let shape = self.shapes.things.get(id.0);
        &shape.expect("what an object uses stays in the scene").thing
    }

    /// Shapes get a tree over their triangles when something glows for the first time that has
    /// them. Few shapes ever do, so by then only the card has the triangles. It gives them back
    /// for all shapes at once, because each time it has to be waited for.
    fn grow_light_trees(&mut self) -> Result<(), Error> {
        let glowing = self.all_glowing().map(|(_, object)| object.shape);
        let new = glowing.filter(|id| self.shape(*id).glow.is_none());
        let mut new: Vec<ShapeId> = new.collect();
        new.sort_unstable_by_key(|id| id.0.index);
        new.dedup();
        if new.is_empty() {
            return Ok(());
        }
        let shapes = new.iter().map(|id| self.shape(*id));
        let (points, triangles) = self.geometry.read(&self.gpu, shapes)?;
        let (mut points, mut triangles) = (&points[..], &triangles[..]);
        for id in new {
            let shape = &mut self.shapes.change(id.0).expect("it was just there").thing;
            let (own_points, other_points) = points.split_at(shape.points.len());
            let (own_triangles, other_triangles) = triangles.split_at(shape.triangles.len());
            self.geometry
                .grow_light_tree(&self.gpu, shape, own_points, own_triangles)?;
            (points, triangles) = (other_points, other_triangles);
        }
        Ok(())
    }
}
