//! What is not in the scene any more, but in pictures of it.
//!
//! Who draws pictures that follow each other wants to know where things were in the picture before.
//! So what tells that has to stay on the card for a while.

use std::ops::Range;
use std::sync::Arc;

/// A time during which nothing left the scene that a picture has shown. They are counted. Pictures
/// hold on to theirs, and to the one of the picture before.
pub(crate) type Moment = Arc<u64>;

/// Keeps things for as long as a picture may ask for them.
#[derive(Debug)]
pub(super) struct Past<T> {
    now: Moment,
    /// Those before that a picture still holds on to.
    earlier: Vec<Moment>,
    /// With the moments when they were in the scene.
    gone: Vec<(Range<u64>, T)>,
}

impl<T> Default for Past<T> {
    fn default() -> Self {
        Self {
            now: Moment::default(),
            earlier: Vec::new(),
            gone: Vec::new(),
        }
    }
}

impl<T> Past<T> {
    pub fn now(&self) -> &Moment {
        &self.now
    }

    /// Takes what leaves the scene, and since when it was there. Gives it back when no picture can
    /// ask for it.
    pub fn keep(&mut self, since: u64, thing: T) -> Option<T> {
        if is_held(&self.now) {
            let next = Moment::new(*self.now + 1);
            self.earlier.push(std::mem::replace(&mut self.now, next));
        }
        let there = since..*self.now;
        if !holds(&self.earlier, &there) {
            return Some(thing);
        }
        self.gone.push((there, thing));
        None
    }

    /// Gives back what no picture can ask for any more.
    pub fn let_go(&mut self) -> Vec<T> {
        let before = self.earlier.len();
        self.earlier.retain(is_held);
        // Usually nothing is different, and there may be thousands of things.
        if self.earlier.len() == before {
            return Vec::new();
        }
        let is_over = |(there, _): &mut (Range<u64>, T)| !holds(&self.earlier, there);
        let over = self.gone.extract_if(.., is_over);
        over.map(|(_, thing)| thing).collect()
    }
}

fn is_held(moment: &Moment) -> bool {
    Arc::strong_count(moment) > 1
}

fn holds(moments: &[Moment], range: &Range<u64>) -> bool {
    moments.iter().any(|moment| range.contains(moment))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nothing_stays_without_a_picture() {
        let mut past = Past::default();
        for thing in 0..5 {
            assert_eq!(past.keep(*past.now, thing), Some(thing));
            assert!(past.let_go().is_empty());
        }
        assert!(past.earlier.is_empty());
    }

    #[test]
    fn things_stay_as_long_as_a_picture_has_them() {
        let mut past = Past::default();
        let since = *past.now;
        let first = past.now.clone();
        assert_eq!(past.keep(since, 'a'), None);
        // It came after the first picture, and the second one has it.
        let since = *past.now;
        let second = past.now.clone();
        assert_eq!(past.keep(since, 'b'), None);
        assert!(past.let_go().is_empty());
        drop(first);
        assert_eq!(past.let_go(), ['a']);
        assert!(past.let_go().is_empty());
        drop(second);
        assert_eq!(past.let_go(), ['b']);
        assert!(past.earlier.is_empty() && past.gone.is_empty());
    }

    /// Somebody may keep a picture for hours without drawing it again.
    #[test]
    fn an_old_picture_keeps_nothing_that_is_newer() {
        let mut past = Past::default();
        let mut since = *past.now;
        let old = past.now.clone();
        let mut pictures = [past.now.clone(), past.now.clone()];
        for thing in 0..100 {
            past.let_go();
            let kept = past.keep(since, thing);
            assert_eq!(kept, None);
            since = *past.now;
            pictures = [pictures[1].clone(), past.now.clone()];
            // What the old one shows, and what the last three have.
            assert!(past.gone.len() <= 4, "{}", past.gone.len());
        }
        drop(pictures);
        assert!(!past.let_go().is_empty());
        assert_eq!(past.gone.len(), 1);
        drop(old);
        assert_eq!(past.let_go(), [0]);
    }
}
