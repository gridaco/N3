//! What is different between two versions of a list, so that a change to one of a million
//! copies does not touch the others.

/// A list compared with an older one.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Difference {
    /// For each entry, where it was before. `None` when all are still where they were.
    pub before: Option<Vec<Option<usize>>>,
    /// The entries that are new or have another value, in ascending order.
    pub changed: Vec<usize>,
}

impl Difference {
    /// For a list of which nothing was there before.
    pub fn everything(len: usize) -> Self {
        Self {
            before: Some(vec![None; len]),
            changed: (0..len).collect(),
        }
    }

    pub fn is_none(&self) -> bool {
        self.before.is_none() && self.changed.is_empty()
    }

    fn before(&self, entry: usize) -> Option<usize> {
        self.before.as_ref().map_or(Some(entry), |list| list[entry])
    }

    /// Compares selections from the lists. `old` and `new` are the selected entries of the
    /// older list and of this one, in ascending order.
    pub fn of_part(&self, old: &[u32], new: &[u32]) -> Self {
        let place = |entries: &[u32], entry: usize| entries.binary_search(&(entry as u32)).ok();
        let mut changed: Vec<usize> = self
            .changed
            .iter()
            .filter_map(|&entry| place(new, entry))
            .collect();
        if self.before.is_none() && (std::ptr::eq(old, new) || old == new) {
            return Self {
                before: None,
                changed,
            };
        }
        let before: Vec<_> = new
            .iter()
            .map(|&entry| place(old, self.before(entry as usize)?))
            .collect();
        // What was in the list before but not in the selection is new here.
        let is_new = |&entry: &usize| before[entry].is_none();
        changed.extend((0..new.len()).filter(is_new));
        changed.sort_unstable();
        changed.dedup();
        Self {
            before: Some(before),
            changed,
        }
    }

    /// Compares lists that have an entry for every pair: for each entry of `outer`, all
    /// those of `inner`. The lengths are those of `inner` before, and of both now.
    pub fn of_pairs(
        outer: &Self,
        inner: &Self,
        inner_before: usize,
        [outer_len, inner_len]: [usize; 2],
    ) -> Self {
        let mut changed = Vec::new();
        let mut changed_outer = outer.changed.iter().peekable();
        for entry in 0..outer_len {
            let first = entry * inner_len;
            if changed_outer.next_if_eq(&&entry).is_some() {
                changed.extend(first..first + inner_len);
            } else {
                changed.extend(inner.changed.iter().map(|inner| first + inner));
            }
        }
        let has_moved = outer.before.is_some() || inner.before.is_some();
        let before = has_moved.then(|| {
            let before = |entry: usize, step: usize| {
                Some(outer.before(entry)? * inner_before + inner.before(step)?)
            };
            (0..outer_len)
                .flat_map(|entry| (0..inner_len).map(move |step| before(entry, step)))
                .collect()
        });
        Self { before, changed }
    }
}

/// Adds the entries that differ between two lists, where each entry has `width` numbers.
///
/// Says whether only one of the lists is empty. Such a list says nothing, and then every
/// entry has the usual value, even one that the other list is too short for. So there is a
/// difference for all of them.
#[must_use]
pub fn compare<Number: bytemuck::NoUninit>(
    old: &[Number],
    new: &[Number],
    width: usize,
    changed: &mut Vec<usize>,
) -> bool {
    // OpenUSD hands out the same memory as long as nothing has changed.
    if std::ptr::eq(old, new) {
        return false;
    }
    if old.is_empty() != new.is_empty() {
        return true;
    }
    /// Long stretches are the same most of the time, and are compared at once.
    const ENTRIES: usize = 1024;
    let common = old.len().min(new.len());
    let stretch = ENTRIES * width;
    let stretches = old[..common]
        .chunks(stretch)
        .zip(new[..common].chunks(stretch));
    for (index, (old, new)) in stretches.enumerate() {
        if same(old, new) {
            continue;
        }
        let entries = old.chunks(width).zip(new.chunks(width)).enumerate();
        let different = entries.filter(|(_, (old, new))| !same(old, new));
        changed.extend(different.map(|(entry, _)| index * ENTRIES + entry));
    }
    changed.extend(common / width..old.len().max(new.len()) / width);
    false
}

/// Bit by bit, so that a value that is not a number equals itself.
fn same<Number: bytemuck::NoUninit>(old: &[Number], new: &[Number]) -> bool {
    bytemuck::cast_slice::<_, u8>(old) == bytemuck::cast_slice::<_, u8>(new)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn difference(before: Option<&[i32]>, changed: &[usize]) -> Difference {
        let place = |&place: &i32| usize::try_from(place).ok();
        Difference {
            before: before.map(|list| list.iter().map(place).collect()),
            changed: changed.to_vec(),
        }
    }

    #[test]
    fn a_part_only_has_the_changes_of_its_own_entries() {
        let list = difference(None, &[1, 4, 7]);
        assert_eq!(
            list.of_part(&[0, 4, 7, 9], &[0, 4, 7, 9]),
            difference(None, &[1, 2])
        );
        assert_eq!(
            Difference::default().of_part(&[3, 5], &[3, 5]),
            Difference::default()
        );
    }

    #[test]
    fn entries_that_join_a_part_are_new_there() {
        // The entry 6 leaves, 5 and 8 come. The entry 9 has another value.
        let part = difference(None, &[9]).of_part(&[2, 6, 9], &[2, 5, 8, 9]);
        assert_eq!(part, difference(Some(&[0, -1, -1, 2]), &[1, 2, 3]));
    }

    #[test]
    fn a_part_of_a_list_that_shifted() {
        // The list lost its first entry and got one at the end.
        let list = difference(Some(&[1, 2, 3, -1]), &[1, 3]);
        assert_eq!(
            list.of_part(&[0, 1, 2, 3], &[0, 1, 2, 3]),
            difference(Some(&[1, 2, 3, -1]), &[1, 3])
        );
        assert_eq!(
            list.of_part(&[1, 3], &[0, 2]),
            difference(Some(&[0, 1]), &[])
        );
    }

    #[test]
    fn pairs_change_when_one_side_does() {
        let same = Difference::default();
        fn pairs(outer: &Difference, inner: &Difference) -> Difference {
            Difference::of_pairs(outer, inner, 3, [2, 3])
        }
        assert!(pairs(&same, &same).is_none());
        assert_eq!(
            pairs(&difference(None, &[1]), &same),
            difference(None, &[3, 4, 5])
        );
        assert_eq!(
            pairs(&same, &difference(None, &[2])),
            difference(None, &[2, 5])
        );
        assert_eq!(
            pairs(&difference(None, &[0]), &difference(None, &[1])),
            difference(None, &[0, 1, 2, 4])
        );
    }

    #[test]
    fn pairs_move_with_both_sides() {
        // Of three inner entries the first is gone, and the outer ones are a new one and
        // the one that was first.
        let outer = difference(Some(&[-1, 0]), &[0]);
        let inner = difference(Some(&[1, 2]), &[]);
        assert_eq!(
            Difference::of_pairs(&outer, &inner, 3, [2, 2]),
            difference(Some(&[-1, -1, 1, 2]), &[0, 1])
        );
    }

    fn compared(old: &[f32], new: &[f32]) -> Vec<usize> {
        let mut changed = Vec::new();
        assert!(!compare(old, new, 2, &mut changed));
        changed
    }

    #[test]
    fn lists_are_compared_entry_by_entry() {
        let old: Vec<f32> = (0..10_000).map(|number| number as f32).collect();
        assert_eq!(compared(&old, &old.clone()), [0; 0]);
        let mut new = old.clone();
        (new[3], new[2048], new[9_999]) = (0.5, 0.5, f32::NAN);
        assert_eq!(compared(&old, &new), [1, 1024, 4_999]);
        assert_eq!(compared(&new, &new.clone()), [0; 0]);
    }

    #[test]
    fn what_is_only_in_one_list_is_different() {
        assert_eq!(compared(&[1.0, 2.0], &[1.0, 2.0, 3.0, 4.0]), [1]);
        assert_eq!(compared(&[1.0, 2.0, 3.0, 4.0], &[1.0, 5.0]), [0, 1]);
        assert_eq!(compared(&[], &[]), [0; 0]);
        assert!(compare(&[], &[1.0, 2.0], 2, &mut Vec::new()));
        assert!(compare(&[1.0, 2.0], &[], 2, &mut Vec::new()));
    }
}
