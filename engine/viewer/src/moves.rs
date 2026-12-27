//! What was moved, so that it can be taken back.

use glam::DAffine3;
use n3_hydra::{Error, Placed, Stage};

/// Things that went elsewhere, one after the other.
///
/// A hand moves something many times before it lets go. All of that is one move, and Escape
/// ends it as if it had never begun.
#[derive(Debug, Default)]
pub struct Moves {
    /// The one that goes on right now.
    now: Option<Now>,
    done: Vec<Move>,
    undone: Vec<Move>,
    /// The path of what the last move could not move, and why.
    refused: Option<(String, String)>,
}

#[derive(Debug)]
struct Now {
    path: String,
    from: Placed,
    /// Where it is in the world, as far as a hand has moved it.
    at: DAffine3,
}

/// These are no places in the world. What moves by itself or along with others has another one in
/// every frame.
#[derive(Debug)]
struct Move {
    path: String,
    from: Placed,
    to: Placed,
}

impl Moves {
    /// The thing at `path` is about to leave its place in the world.
    pub fn begin(&mut self, stage: &Stage, path: &str, at: DAffine3) {
        self.finish(stage);
        self.refused = None;
        self.now = Some(Now {
            path: path.to_owned(),
            from: stage.placed(path),
            at,
        });
    }

    /// Puts the thing that moves elsewhere in the world. When it cannot go there, it is as if the
    /// move had never begun.
    pub fn put(&mut self, stage: &mut Stage, to: DAffine3) {
        let Some(now) = self.now.as_mut().filter(|now| now.at != to) else {
            return;
        };
        match stage.place(&now.path, to) {
            Ok(()) => now.at = to,
            Err(error) => {
                let refused = (now.path.clone(), why_not(error));
                self.cancel(stage);
                self.refused = Some(refused);
            }
        }
    }

    /// What moves right now stays where it is.
    pub fn finish(&mut self, stage: &Stage) {
        if let Some(Now { path, from, .. }) = self.now.take()
            && let to = stage.placed(&path)
            && to != from
        {
            self.done.push(Move { path, from, to });
            self.undone.clear();
        }
    }

    /// What moves right now goes back to where it was. Says whether anything moved.
    pub fn cancel(&mut self, stage: &mut Stage) -> bool {
        let Some(Now { path, from, .. }) = self.now.take() else {
            return false;
        };
        if stage.placed(&path) != from {
            put_back(stage, &path, &from);
        }
        true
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
    pub fn undo(&mut self, stage: &mut Stage) {
        if self.can_undo()
            && let Some(last) = self.done.pop()
        {
            put_back(stage, &last.path, &last.from);
            self.undone.push(last);
        }
    }

    /// Makes the move again that was taken back last.
    pub fn redo(&mut self, stage: &mut Stage) {
        if self.can_redo()
            && let Some(last) = self.undone.pop()
        {
            put_back(stage, &last.path, &last.to);
            self.done.push(last);
        }
    }
}

fn put_back(stage: &mut Stage, path: &str, placed: &Placed) {
    let done = stage.put_back(path, placed);
    // Nobody but us changes anything about the file.
    done.expect("it was there before");
}

/// Why something cannot be moved, without its path, which is already on the screen.
pub fn why_not(error: Error) -> String {
    match error {
        Error::Place { reason, .. } => reason,
        error => error.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use glam::{DVec3, dvec3};

    use super::*;
    use crate::testing::fixture;

    /// The file moves it 0.8 meters to the left in 24 frames.
    const BOX: &str = "/Room/ShortBox";
    const LAMP: &str = "/Room/Light";

    fn room() -> Stage {
        Stage::open(fixture("n3/room-moves.usda")).unwrap()
    }

    fn at(stage: &Stage, path: &str) -> DVec3 {
        stage.place_of(path).unwrap().translation
    }

    /// Moves something in two steps, as a hand does.
    fn move_by(moves: &mut Moves, stage: &mut Stage, path: &str, by: DVec3) {
        let from = stage.place_of(path).unwrap();
        moves.begin(stage, path, from);
        for part in [0.3, 1.0] {
            moves.put(stage, DAffine3::from_translation(part * by) * from);
        }
        moves.finish(stage);
    }

    /// Where the file has things in some frames.
    fn way(stage: &mut Stage) -> Vec<[DVec3; 2]> {
        let frames = [1.0, 12.0, 24.0].into_iter();
        let way = frames.map(|frame| {
            stage.show_frame(frame);
            [BOX, LAMP].map(|path| at(stage, path))
        });
        way.collect()
    }

    #[test]
    fn a_whole_movement_is_taken_back_at_once() {
        let (mut moves, mut stage) = (Moves::default(), room());
        let before = [BOX, LAMP].map(|path| at(&stage, path));
        move_by(&mut moves, &mut stage, BOX, DVec3::X);
        move_by(&mut moves, &mut stage, LAMP, DVec3::Z);
        let after = [BOX, LAMP].map(|path| at(&stage, path));
        assert!(after[0].abs_diff_eq(before[0] + DVec3::X, 1e-9));
        assert!(after[1].abs_diff_eq(before[1] + DVec3::Z, 1e-9));
        moves.undo(&mut stage);
        assert_eq!(
            [BOX, LAMP].map(|path| at(&stage, path)),
            [after[0], before[1]]
        );
        moves.undo(&mut stage);
        assert_eq!([BOX, LAMP].map(|path| at(&stage, path)), before);
        assert!(!moves.can_undo());
        moves.redo(&mut stage);
        moves.redo(&mut stage);
        assert_eq!([BOX, LAMP].map(|path| at(&stage, path)), after);
        assert!(!moves.can_redo());
    }

    /// The hand holds it still while it has it. Afterwards the file moves it again.
    #[test]
    fn what_goes_back_moves_again() {
        let before = way(&mut room());
        assert_ne!(before[0], before[1]);
        for is_let_go in [false, true] {
            let (mut moves, mut stage) = (Moves::default(), room());
            stage.show_frame(12.0);
            let from = stage.place_of(BOX).unwrap();
            moves.begin(&stage, BOX, from);
            moves.put(&mut stage, DAffine3::from_translation(DVec3::Y) * from);
            if is_let_go {
                moves.finish(&stage);
                let there = way(&mut stage)
                    .into_iter()
                    .map(|[at, _]| at.y - from.translation.y);
                assert!(there.into_iter().all(|up| (up - 1.0).abs() < 1e-9));
                moves.undo(&mut stage);
            } else {
                assert!(moves.cancel(&mut stage));
            }
            assert_eq!(way(&mut stage), before);
        }
    }

    #[test]
    fn a_new_move_ends_what_could_be_made_again() {
        let (mut moves, mut stage) = (Moves::default(), room());
        move_by(&mut moves, &mut stage, BOX, DVec3::X);
        moves.undo(&mut stage);
        assert!(moves.can_redo());
        move_by(&mut moves, &mut stage, LAMP, DVec3::Z);
        assert!(!moves.can_redo());
        moves.undo(&mut stage);
        assert!(!moves.can_undo());
    }

    #[test]
    fn a_hand_that_moves_nothing_leaves_no_trace() {
        let (mut moves, mut stage) = (Moves::default(), room());
        assert!(!moves.cancel(&mut stage));
        move_by(&mut moves, &mut stage, BOX, DVec3::ZERO);
        assert!(!moves.can_undo());
        assert_eq!(way(&mut stage), way(&mut room()));
    }

    #[test]
    fn nothing_is_taken_back_while_a_hand_has_something() {
        let (mut moves, mut stage) = (Moves::default(), room());
        move_by(&mut moves, &mut stage, LAMP, DVec3::Z);
        let from = stage.place_of(BOX).unwrap();
        moves.begin(&stage, BOX, from);
        moves.put(&mut stage, DAffine3::from_translation(DVec3::X) * from);
        let held = at(&stage, LAMP);
        assert!(!moves.can_undo() && !moves.can_redo());
        moves.undo(&mut stage);
        moves.redo(&mut stage);
        assert_eq!(at(&stage, LAMP), held);
        assert!(moves.is_moving());
        assert!(moves.cancel(&mut stage));
        assert_eq!(at(&stage, BOX), from.translation);
        assert!(moves.can_undo());
    }

    #[test]
    fn what_cannot_go_somewhere_never_left() {
        let (mut moves, mut stage) = (Moves::default(), room());
        let from = stage.place_of(BOX).unwrap();
        moves.begin(&stage, BOX, from);
        moves.put(&mut stage, DAffine3::from_translation(DVec3::X) * from);
        // That is no place at all.
        moves.put(
            &mut stage,
            DAffine3::from_translation(dvec3(f64::NAN, 0.0, 0.0)),
        );
        assert_eq!(at(&stage, BOX), from.translation);
        assert!(!moves.is_moving() && !moves.can_undo());
        assert!(moves.refused(BOX).is_some());
        assert_eq!(moves.refused(LAMP), None);
        moves.begin(&stage, BOX, from);
        assert_eq!(moves.refused(BOX), None);
    }
}
