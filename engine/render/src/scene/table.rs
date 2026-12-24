use std::ops::Range;

use super::slots::{Key, Slots};
use crate::gpu::{Gpu, GrowingBuffer};
use crate::{Error, SceneError};

/// Things of one kind, and a row for each on the graphics card. The row has the index of
/// the thing's name.
#[derive(Debug)]
pub(super) struct Table<T, Row> {
    pub things: Slots<T>,
    pub rows: GrowingBuffer<Row>,
    /// From the first row that is out of date to the last one.
    changed: Range<usize>,
}

impl<T, Row: bytemuck::NoUninit + bytemuck::Zeroable> Table<T, Row> {
    pub fn new(gpu: &Gpu, label: &'static str) -> Self {
        Self {
            things: Slots::new(),
            rows: GrowingBuffer::new(gpu, label, wgpu::BufferUsages::empty()),
            changed: 0..0,
        }
    }

    pub fn add(&mut self, thing: T) -> Key {
        let key = self.things.add(thing);
        self.has_changed(key);
        key
    }

    /// Something to write a change into.
    pub fn change(&mut self, key: Key) -> Option<&mut T> {
        self.things.get(key)?;
        self.has_changed(key);
        self.things.get_mut(key)
    }

    fn has_changed(&mut self, key: Key) {
        let index = key.index as usize;
        self.changed = if self.changed.is_empty() {
            index..index + 1
        } else {
            self.changed.start.min(index)..self.changed.end.max(index + 1)
        };
    }

    pub fn all_changed(&mut self) {
        self.changed = 0..self.things.places();
    }

    pub fn upload(&mut self, gpu: &Gpu, row: impl Fn(Key, &T) -> Row) -> Result<(), Error> {
        if self.changed.is_empty() {
            return Ok(());
        }
        self.rows.resize(gpu, self.things.places())?;
        // Nobody asks for the rows of empty places.
        let row = |index| {
            self.things
                .at(index)
                .map_or(Row::zeroed(), |(key, thing)| row(key, thing))
        };
        let rows: Vec<Row> = self.changed.clone().map(row).collect();
        self.rows.write(gpu, self.changed.start, &rows);
        self.changed = 0..0;
        Ok(())
    }
}

/// Something that other things in the scene use, and how many do.
#[derive(Debug)]
pub(super) struct Shared<T> {
    pub thing: T,
    pub users: usize,
}

impl<T> Shared<T> {
    pub fn new(thing: T) -> Self {
        Self { thing, users: 0 }
    }
}

impl<T> Slots<Shared<T>> {
    pub fn count_users(&mut self, key: Key, by: isize) {
        let shared = self.get_mut(key);
        let shared = shared.expect("what something uses stays in the scene");
        shared.users = shared.users.strict_add_signed(by);
    }

    /// `what` completes the sentences "no such ..." and "something still uses the ...".
    pub fn remove_unused(&mut self, key: Key, what: &'static str) -> Result<T, SceneError> {
        match self.get(key) {
            None => Err(SceneError::Unknown(what)),
            Some(shared) if shared.users > 0 => Err(SceneError::InUse(what)),
            Some(_) => {
                let gone = self.remove(key).expect("it was just there");
                Ok(gone.thing)
            }
        }
    }
}
