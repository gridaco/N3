//! What the camera looks through although it is there.

use super::Seen;
use crate::gpu::{Gpu, GrowingBuffer};
use crate::scene::Key;
use crate::{Error, Scene};

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(super) struct LeftOut {
    /// In the order of their serials, and none of them twice.
    things: Vec<Seen>,
    /// It is everything but them.
    is_the_rest: bool,
}

/// The same for the shaders.
#[derive(Debug)]
pub(super) struct Marks {
    /// One bit for each object, and then one for each light, by their places in the scene's
    /// tables. Matches `left_out` in `paths.wgsl`.
    words: GrowingBuffer<u32>,
    /// The word in which the lights start. Zero: nothing is left out.
    pub first_light: u32,
}

impl LeftOut {
    pub fn these(things: &[Seen], is_the_rest: bool) -> Self {
        let mut things = things.to_vec();
        things.sort_unstable_by_key(|thing| thing.name().serial);
        things.dedup();
        Self {
            things,
            is_the_rest,
        }
    }

    pub fn allows(&self, thing: Seen) -> bool {
        let listed = self
            .things
            .binary_search_by_key(&thing.name().serial, |id| id.name().serial)
            .is_ok();
        listed == self.is_the_rest
    }

    /// The bits for a scene with room for so many objects and lights. Things that it does not
    /// know have none.
    fn words(&self, [objects, lights]: [usize; 2], knows: impl Fn(Seen) -> bool) -> Vec<u32> {
        let first_light = first_light(objects);
        let all = if self.is_the_rest { u32::MAX } else { 0 };
        let mut words = vec![all; first_light + lights.div_ceil(32)];
        for thing in self.things.iter().filter(|thing| knows(**thing)) {
            let Key { index, .. } = thing.name();
            let first = match thing {
                Seen::Object(_) => 0,
                Seen::Light(_) => first_light,
            };
            words[first + index as usize / 32] ^= 1 << (index % 32);
        }
        words
    }
}

/// Never zero.
fn first_light(objects: usize) -> usize {
    objects.div_ceil(32).max(1)
}

impl Marks {
    pub fn new(gpu: &Gpu) -> Self {
        let none = wgpu::BufferUsages::empty();
        Self {
            words: GrowingBuffer::new(gpu, "what is left out", none),
            first_light: 0,
        }
    }

    /// Has to happen after every change of the scene, which may have put other things into the
    /// places of old ones.
    pub fn find(&mut self, gpu: &Gpu, left_out: &LeftOut, scene: &Scene) -> Result<(), Error> {
        if *left_out == LeftOut::default() {
            self.first_light = 0;
            return Ok(());
        }
        let places = scene.places();
        let words = left_out.words(places, |thing| match thing {
            Seen::Object(id) => scene.object(id).is_some(),
            Seen::Light(id) => scene.light(id).is_some(),
        });
        self.words.replace(gpu, &words)?;
        self.first_light = first_light(places[0]) as u32;
        Ok(())
    }

    pub fn buffer(&self) -> &wgpu::Buffer {
        self.words.buffer()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{LightId, ObjectId};

    const OBJECT: fn(u32, u32) -> Seen =
        |index, serial| Seen::Object(ObjectId(Key { index, serial }));
    const LIGHT: fn(u32, u32) -> Seen = |index, serial| Seen::Light(LightId(Key { index, serial }));

    #[test]
    fn each_thing_has_a_bit() {
        let things = [OBJECT(33, 7), LIGHT(2, 9), OBJECT(0, 3), LIGHT(2, 9)];
        let left_out = LeftOut::these(&things, false);
        let words = left_out.words([40, 5], |_| true);
        assert_eq!(words, [1, 1 << 1, 1 << 2]);
        let rest = LeftOut::these(&things, true).words([40, 5], |_| true);
        assert_eq!(rest, words.iter().map(|word| !word).collect::<Vec<_>>());
        // The order does not matter, and neither does it when somebody is named twice.
        let same = LeftOut::these(&[things[2], things[0], things[1]], false);
        assert_eq!(left_out, same);
        assert_ne!(left_out, LeftOut::these(&things, true));

        // What is gone does not hide what is in its place now.
        let knows = |thing: Seen| thing.name().serial != 7;
        assert_eq!(left_out.words([40, 5], knows), [1, 0, 1 << 2]);
        // Without objects and lights there are still some words.
        assert_eq!(left_out.words([0, 0], |_| false), [0]);
    }
}
