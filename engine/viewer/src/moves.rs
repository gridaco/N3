//! What was moved, so that it can be taken back.

use std::collections::BTreeMap;

use glam::DAffine3;

/// Things that go elsewhere, one after the other.
///
/// A hand moves something many times before it lets go. All of that is one move, and Escape
/// ends it as if it had never begun.
///
/// Nothing here touches the scene. Where things have to be waits until somebody
/// [takes](Self::take) it, because the scene may not be ready for a change.
#[derive(Debug, Default)]
pub struct Moves {
    /// The one that goes on right now.
    now: Option<Move>,
    done: Vec<Move>,
    undone: Vec<Move>,
    /// Where things have to be that the scene still has elsewhere, by their paths.
    waiting: BTreeMap<String, DAffine3>,
    /// The path of what the last move could not move, and why.
    refused: Option<(String, String)>,
}

#[derive(Debug, Clone, PartialEq)]
struct Move {
    path: String,
    from: DAffine3,
    to: DAffine3,
}

impl Moves {
    /// The thing at `path` is about to leave its place.
    pub fn begin(&mut self, path: &str, from: DAffine3) {
        self.finish();
        self.refused = None;
        self.now = Some(Move {
            path: path.to_owned(),
            from,
            to: from,
        });
    }

    /// Puts the thing that moves somewhere.
    pub fn put(&mut self, to: DAffine3) {
        if let Some(now) = &mut self.now
            && now.to != to
        {
            now.to = to;
            self.waiting.insert(now.path.clone(), to);
        }
    }

    /// What moves right now stays where it is.
    pub fn finish(&mut self) {
        if let Some(now) = self.now.take()
            && now.from != now.to
        {
            self.done.push(now);
            self.undone.clear();
        }
    }

    /// What moves right now goes back to where it was. Says whether anything moved.
    pub fn cancel(&mut self) -> bool {
        let Some(now) = self.now.take() else {
            return false;
        };
        if now.from != now.to {
            self.waiting.insert(now.path, now.from);
        }
        true
    }

    /// What is at `path` cannot go where somebody moved it, for this reason. It never left, so
    /// that move is as if it had never begun.
    pub fn refuse(&mut self, path: &str, why: String) {
        let is_it = |last: &mut Move| last.path == path;
        if self.now.take_if(is_it).is_none() {
            self.done.pop_if(is_it);
        }
        self.refused = Some((path.to_owned(), why));
    }

    /// Why what is at `path` stayed where it was, until the next move begins.
    pub fn refused(&self, path: &str) -> Option<&str> {
        let (known, why) = self.refused.as_ref()?;
        (known == path).then_some(why)
    }

    /// Somebody has something in the hand.
    pub fn is_moving(&self) -> bool {
        self.now.is_some()
    }

    pub fn can_undo(&self) -> bool {
        !self.is_moving() && !self.done.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.is_moving() && !self.undone.is_empty()
    }

    /// Takes the last move back. While something moves, nothing happens.
    pub fn undo(&mut self) {
        if self.can_undo()
            && let Some(last) = self.done.pop()
        {
            self.waiting.insert(last.path.clone(), last.from);
            self.undone.push(last);
        }
    }

    /// Makes the move again that was taken back last.
    pub fn redo(&mut self) {
        if self.can_redo()
            && let Some(last) = self.undone.pop()
        {
            self.waiting.insert(last.path.clone(), last.to);
            self.done.push(last);
        }
    }

    /// Where a thing has to be, if the scene still has it elsewhere.
    pub fn awaited(&self, path: &str) -> Option<DAffine3> {
        self.waiting.get(path).copied()
    }

    /// Everything that has to be somewhere else now. Whoever takes it puts it there.
    pub fn take(&mut self) -> BTreeMap<String, DAffine3> {
        std::mem::take(&mut self.waiting)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(x: f64) -> DAffine3 {
        DAffine3::from_translation(glam::dvec3(x, 0.0, 0.0))
    }

    fn waiting<const N: usize>(places: [(&str, f64); N]) -> BTreeMap<String, DAffine3> {
        places.map(|(path, x)| (path.to_owned(), at(x))).into()
    }

    /// Moves "/A" from 0 to 2 and then "/B" from 5 to 6.
    fn two_moves() -> Moves {
        let mut moves = Moves::default();
        moves.begin("/A", at(0.0));
        moves.put(at(1.0));
        assert_eq!(
            (moves.awaited("/A"), moves.awaited("/B")),
            (Some(at(1.0)), None)
        );
        assert_eq!(moves.take(), waiting([("/A", 1.0)]));
        assert_eq!(moves.awaited("/A"), None);
        moves.put(at(1.5));
        moves.put(at(2.0));
        moves.finish();
        moves.begin("/B", at(5.0));
        moves.put(at(6.0));
        moves.finish();
        assert_eq!(moves.take(), waiting([("/A", 2.0), ("/B", 6.0)]));
        moves
    }

    #[test]
    fn a_whole_movement_is_taken_back_at_once() {
        let mut moves = two_moves();
        moves.undo();
        assert_eq!(moves.take(), waiting([("/B", 5.0)]));
        moves.undo();
        assert_eq!(moves.take(), waiting([("/A", 0.0)]));
        assert!(!moves.can_undo());
        moves.undo();
        assert_eq!(moves.take(), waiting([]));

        moves.redo();
        moves.redo();
        assert_eq!(moves.take(), waiting([("/A", 2.0), ("/B", 6.0)]));
        assert!(moves.can_undo() && !moves.can_redo());
    }

    #[test]
    fn a_new_move_ends_what_could_be_made_again() {
        let mut moves = two_moves();
        moves.undo();
        moves.begin("/A", at(2.0));
        // Grabbing something without moving it is no move.
        moves.finish();
        assert!(moves.can_redo());
        moves.begin("/A", at(2.0));
        moves.put(at(3.0));
        assert!(!moves.can_undo() && !moves.can_redo());
        moves.finish();
        assert!(moves.can_undo() && !moves.can_redo());
    }

    #[test]
    fn a_refused_move_leaves_nothing_but_its_reason() {
        let mut moves = two_moves();
        // A hand still has it, and then it was typed.
        for is_done in [false, true] {
            moves.begin("/C", at(1.0));
            assert_eq!(moves.refused("/C"), None);
            moves.put(at(2.0));
            if is_done {
                moves.finish();
            }
            moves.take();
            moves.refuse("/C", "It is nailed down.".to_owned());
            assert_eq!(moves.refused("/C"), Some("It is nailed down."));
            assert_eq!(moves.refused("/A"), None);
            // The hand goes on, but nothing hangs on it.
            moves.put(at(3.0));
            moves.finish();
            assert_eq!(moves.take(), waiting([]));
        }
        moves.undo();
        assert_eq!(moves.take(), waiting([("/B", 5.0)]));
        // Nor does it end what goes on elsewhere.
        moves.begin("/A", at(2.0));
        moves.put(at(4.0));
        moves.refuse("/C", String::new());
        assert!(moves.cancel());
    }

    #[test]
    fn a_canceled_move_leaves_no_trace() {
        let mut moves = two_moves();
        moves.begin("/B", at(6.0));
        moves.put(at(9.0));
        assert!(moves.cancel());
        assert_eq!(moves.take(), waiting([("/B", 6.0)]));
        assert!(!moves.cancel());
        moves.undo();
        assert_eq!(moves.take(), waiting([("/B", 5.0)]));
    }
}
