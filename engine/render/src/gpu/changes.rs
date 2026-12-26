use std::ops::Range;

use crate::marks::Marks;

/// Which rows of a list the graphics card does not know yet.
#[derive(Debug, Default)]
pub(crate) struct Changes {
    some: Marks,
    are_all: bool,
}

/// One copy with a few thousand bytes too many takes less time than two copies. So as many rows as
/// this go along that have not changed.
const GAP: usize = 64;

impl Changes {
    pub fn add(&mut self, row: u32) {
        if !self.are_all {
            self.some.add(row);
        }
    }

    pub fn add_all(&mut self) {
        self.are_all = true;
        self.some = Marks::default();
    }

    /// The rows, in order. `None` for all of them. Nothing has changed after that.
    pub fn take(&mut self) -> Option<Vec<u32>> {
        let are_all = std::mem::take(&mut self.are_all);
        (!are_all).then(|| self.some.take_all())
    }

    /// Parts of a list with so many rows, in which all of them are.
    pub fn take_parts(&mut self, len: usize) -> Vec<Range<usize>> {
        match self.take() {
            Some(rows) => parts(rows),
            None => std::iter::once(0..len)
                .filter(|all| !all.is_empty())
                .collect(),
        }
    }
}

/// Parts of a list in which all of these rows are. They come in order.
pub(crate) fn parts(rows: impl IntoIterator<Item = u32>) -> Vec<Range<usize>> {
    let mut parts: Vec<Range<usize>> = Vec::new();
    for row in rows {
        let row = row as usize;
        match parts.last_mut() {
            Some(part) if row <= part.end + GAP => part.end = row + 1,
            _ => parts.push(row..row + 1),
        }
    }
    parts
}

/// Parts of a part, for whoever makes the rows and hands them on. Large scenes would take twice the
/// memory if all were made at once.
pub(crate) fn in_pieces(part: Range<usize>) -> impl Iterator<Item = Range<usize>> {
    const MOST: usize = 1 << 16;
    let end = part.end;
    let starts = part.step_by(MOST);
    starts.map(move |start| start..end.min(start + MOST))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rows_close_to_each_other_go_together() {
        let mut changes = Changes::default();
        for row in [700, 3, 5, 700 + GAP as u32 + 1, 2000] {
            changes.add(row);
        }
        let parts = changes.take_parts(3000);
        assert_eq!(parts, [3..6, 700..702 + GAP, 2000..2001]);
        assert_eq!(changes.take(), Some(Vec::new()));
        assert!(changes.take_parts(3000).is_empty());
    }

    #[test]
    fn pieces_leave_nothing_out() {
        assert_eq!(in_pieces(5..5).count(), 0);
        let end = 300_000;
        let pieces: Vec<_> = in_pieces(7..end).collect();
        assert_eq!(pieces.len(), 5);
        assert!(pieces.into_iter().flatten().eq(7..end));
    }

    #[test]
    fn all_rows_are_more_than_some() {
        let mut changes = Changes::default();
        changes.add(3);
        changes.add_all();
        changes.add(5);
        assert_eq!(changes.take_parts(7), std::slice::from_ref(&(0..7)));
        changes.add_all();
        assert_eq!(changes.take(), None);
        assert_eq!(changes.take(), Some(Vec::new()));
        changes.add_all();
        assert!(changes.take_parts(0).is_empty());
    }
}
