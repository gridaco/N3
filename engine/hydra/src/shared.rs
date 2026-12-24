//! Things that are sent once, however many use them.

use std::collections::HashMap;
use std::hash::Hash;

use n3_render::Error;

/// Equal things have the same key. What nobody uses any more is kept until
/// [`Self::take_unused`], because something else may want it a moment later.
pub struct Shared<Key, Id> {
    known: HashMap<Key, Id>,
    uses: HashMap<Id, (Key, usize)>,
    /// Among these are all that nobody uses.
    idle: Vec<Id>,
}

impl<Key, Id> Default for Shared<Key, Id> {
    fn default() -> Self {
        Self {
            known: HashMap::new(),
            uses: HashMap::new(),
            idle: Vec::new(),
        }
    }
}

impl<Key: Clone + Eq + Hash, Id: Copy + Eq + Hash> Shared<Key, Id> {
    pub fn find(&self, key: &Key) -> Option<Id> {
        self.known.get(key).copied()
    }

    pub fn add(&mut self, key: Key, id: Id) {
        self.known.insert(key.clone(), id);
        self.uses.insert(id, (key, 0));
        self.idle.push(id);
    }

    /// The thing itself has changed.
    pub fn rename(&mut self, id: Id, key: Key) {
        let (old, _) = self.uses.get_mut(&id).expect("only known ones are used");
        self.known.remove(old);
        *old = key.clone();
        self.known.insert(key, id);
    }

    pub fn users(&self, id: Id) -> usize {
        self.uses.get(&id).map_or(0, |(_, users)| *users)
    }

    /// One more uses it.
    pub fn take(&mut self, id: Id) {
        self.uses.get_mut(&id).expect("only known ones are used").1 += 1;
    }

    /// One less uses it.
    pub fn release(&mut self, id: Id) {
        let (_, users) = self.uses.get_mut(&id).expect("only known ones are used");
        *users -= 1;
        if *users == 0 {
            self.idle.push(id);
        }
    }

    /// Forgets the ones that nobody uses, and says which they were.
    pub fn take_unused(&mut self) -> Vec<Id> {
        let mut unused = std::mem::take(&mut self.idle);
        // One that was idle several times is only there the first time.
        unused.retain(|id| {
            let is_used = |(_, users): &(Key, usize)| *users > 0;
            if self.uses.get(id).is_none_or(is_used) {
                return false;
            }
            let (key, _) = self.uses.remove(id).expect("it was just found");
            self.known.remove(&key);
            true
        });
        unused
    }

    /// What the thing is made from.
    pub fn key(&self, id: Id) -> Option<&Key> {
        self.uses.get(&id).map(|(key, _)| key)
    }

    pub fn iter(&self) -> impl Iterator<Item = (&Key, Id)> {
        self.known.iter().map(|(key, id)| (key, *id))
    }

    pub fn ids(&self) -> impl Iterator<Item = Id> {
        self.uses.keys().copied()
    }
}

/// Takes everything on a list out of a target. When something goes wrong, what is still
/// there also stays on the list.
pub fn remove_all<Id: Copy>(
    list: &mut Vec<Id>,
    mut remove: impl FnMut(Id) -> Result<(), Error>,
) -> Result<(), Error> {
    while let Some(&id) = list.last() {
        remove(id)?;
        list.pop();
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_could_not_be_removed_is_still_known() {
        let mut list = vec![1, 2, 3];
        let remove = |id| {
            if id == 2 {
                Err(Error::LostWork)
            } else {
                Ok(())
            }
        };
        assert!(remove_all(&mut list, remove).is_err());
        assert_eq!(list, [1, 2]);
        remove_all(&mut list, |_| Ok(())).unwrap();
        assert_eq!(list, []);
    }

    #[test]
    fn what_nobody_uses_is_forgotten() {
        let mut shared = Shared::default();
        shared.add("red", 1);
        shared.add("blue", 2);
        shared.take(1);
        shared.take(1);
        assert_eq!(shared.take_unused(), [2]);
        assert_eq!((shared.find(&"red"), shared.find(&"blue")), (Some(1), None));

        shared.release(1);
        assert_eq!((shared.users(1), shared.take_unused()), (1, vec![]));
        // It is idle for a moment, and then again.
        shared.release(1);
        shared.take(1);
        assert_eq!(shared.take_unused(), []);
        shared.release(1);
        shared.take(1);
        shared.release(1);
        assert_eq!(shared.take_unused(), [1]);
        assert_eq!(shared.find(&"red"), None);
    }

    #[test]
    fn a_thing_that_changes_is_found_by_its_new_key() {
        let mut shared = Shared::default();
        shared.add("red", 1);
        shared.take(1);
        shared.rename(1, "blue");
        assert_eq!((shared.find(&"red"), shared.find(&"blue")), (None, Some(1)));
        shared.release(1);
        assert_eq!(shared.take_unused(), [1]);
        assert_eq!(shared.find(&"blue"), None);
    }
}
