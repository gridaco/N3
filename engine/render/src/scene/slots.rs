use std::sync::atomic::{AtomicU32, Ordering};

/// Names one thing. No name is given out twice, not even by another scene, so an old one
/// never means something new.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) struct Key {
    pub index: u32,
    /// Never zero.
    pub serial: u32,
}

impl Key {
    fn new(index: u32) -> Self {
        static NEXT: AtomicU32 = AtomicU32::new(1);
        let mut serial = 0;
        // Comes around after four billion things.
        while serial == 0 {
            serial = NEXT.fetch_add(1, Ordering::Relaxed);
        }
        Self { index, serial }
    }
}

/// Things that keep their place in a list for as long as they are in it. The place of a
/// removed thing goes to the next new one.
#[derive(Debug)]
pub(crate) struct Slots<T> {
    places: Vec<Option<(Key, T)>>,
    free: Vec<u32>,
}

impl<T> Slots<T> {
    pub fn new() -> Self {
        Self {
            places: Vec::new(),
            free: Vec::new(),
        }
    }

    /// How many places there are, the empty ones included.
    pub fn places(&self) -> usize {
        self.places.len()
    }

    pub fn len(&self) -> usize {
        self.places.len() - self.free.len()
    }

    pub fn add(&mut self, thing: T) -> Key {
        let key = Key::new(self.next_index());
        if key.index as usize == self.places.len() {
            self.places.push(Some((key, thing)));
        } else {
            self.free.pop();
            self.places[key.index as usize] = Some((key, thing));
        }
        key
    }

    /// The place the next new thing will have.
    pub fn next_index(&self) -> u32 {
        self.free
            .last()
            .copied()
            .unwrap_or(self.places.len() as u32)
    }

    pub fn get(&self, key: Key) -> Option<&T> {
        match self.places.get(key.index as usize) {
            Some(Some((found, thing))) if *found == key => Some(thing),
            _ => None,
        }
    }

    pub fn get_mut(&mut self, key: Key) -> Option<&mut T> {
        match self.places.get_mut(key.index as usize) {
            Some(Some((found, thing))) if *found == key => Some(thing),
            _ => None,
        }
    }

    pub fn remove(&mut self, key: Key) -> Option<T> {
        self.get(key)?;
        self.free.push(key.index);
        self.places[key.index as usize]
            .take()
            .map(|(_, thing)| thing)
    }

    /// What is at a place, with its name.
    pub fn at(&self, index: usize) -> Option<(Key, &T)> {
        self.places[index]
            .as_ref()
            .map(|(key, thing)| (*key, thing))
    }

    pub fn iter(&self) -> impl Iterator<Item = (Key, &T)> {
        let places = self.places.iter().flatten();
        places.map(|(key, thing)| (*key, thing))
    }

    pub fn iter_mut(&mut self) -> impl Iterator<Item = (Key, &mut T)> {
        let places = self.places.iter_mut().flatten();
        places.map(|(key, thing)| (*key, thing))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn old_names_mean_nothing_after_their_thing_is_gone() {
        let mut slots = Slots::new();
        let (a, b) = (slots.add("a"), slots.add("b"));
        assert_eq!(slots.remove(a), Some("a"));
        assert_eq!(slots.get(a), None);
        assert_eq!(slots.remove(a), None);

        let c = slots.add("c");
        assert_eq!(c.index, a.index, "the place is used again");
        assert_eq!(
            (slots.get(a), slots.get(b), slots.get(c)),
            (None, Some(&"b"), Some(&"c"))
        );
        assert_eq!((slots.places(), slots.len()), (2, 2));
        let left: Vec<_> = slots.iter().collect();
        assert_eq!(left, [(c, &"c"), (b, &"b")]);
    }

    #[test]
    fn another_list_does_not_know_the_name() {
        let (mut one, mut two) = (Slots::new(), Slots::new());
        let (a, b) = (one.add("a"), two.add("b"));
        assert_eq!(a.index, b.index);
        assert_eq!((one.get(b), two.get(a)), (None, None));
    }
}
