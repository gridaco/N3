//! Long lists, made by several threads at once.

use rayon::prelude::*;

/// A list with fewer things is done before other threads have started.
const WORTH_SHARING: usize = 1 << 13;

/// A thread takes at least so many at a time.
const TOGETHER: usize = 1 << 10;

/// What `one` makes of every number below `count`, in order.
pub(crate) fn each<T: Send>(count: usize, one: impl Fn(usize) -> T + Send + Sync) -> Vec<T> {
    if count < WORTH_SHARING {
        return (0..count).map(one).collect();
    }
    let all = (0..count).into_par_iter();
    all.with_min_len(TOGETHER).map(one).collect()
}

/// All that `one` makes of the numbers below `count`, taken together in any order.
pub(crate) fn sum<T: Copy + Send + Sync>(
    count: usize,
    one: impl Fn(usize) -> T + Send + Sync,
    nothing: T,
    with: impl Fn(T, T) -> T + Send + Sync,
) -> T {
    if count < WORTH_SHARING {
        return (0..count).map(one).fold(nothing, with);
    }
    let all = (0..count).into_par_iter().with_min_len(TOGETHER);
    all.map(one).reduce(|| nothing, with)
}

pub(crate) fn sort<T: Ord + Send>(list: &mut [T]) {
    if list.len() < WORTH_SHARING {
        list.sort_unstable();
    } else {
        list.par_sort_unstable();
    }
}

/// Does all of these jobs, and returns what came out of them, in order. Another thread may take each
/// of them, so they should be large.
pub(crate) fn share<T: Send, R: Send>(
    jobs: impl IntoIterator<Item = T>,
    one: impl Fn(T) -> R + Send + Sync,
) -> Vec<R> {
    let jobs: Vec<T> = jobs.into_iter().collect();
    if jobs.len() < 2 {
        return jobs.into_iter().map(one).collect();
    }
    jobs.into_par_iter().map(one).collect()
}

/// Cuts a list into parts of these lengths, so that several threads can fill them.
pub(crate) fn cut<T>(mut list: &mut [T], parts: impl IntoIterator<Item = usize>) -> Vec<&mut [T]> {
    let cut = |len: usize| {
        let (part, rest) = std::mem::take(&mut list).split_at_mut(len);
        list = rest;
        part
    };
    parts.into_iter().map(cut).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn many_threads_make_the_same_as_one() {
        for count in [0, 1, 100, WORTH_SHARING - 1, WORTH_SHARING, 100_000] {
            let mixed = |i: usize| (i as u64).wrapping_mul(0x9e37_79b9_7f4a_7c15);
            let list = each(count, mixed);
            assert_eq!(list, (0..count).map(mixed).collect::<Vec<_>>());
            let largest = list.iter().copied().max().unwrap_or(0);
            assert_eq!(sum(count, |i| list[i], 0, u64::max), largest);
            assert_eq!(
                share(list.clone(), |one| one ^ 1),
                each(count, |i| list[i] ^ 1)
            );
            let mut sorted = list.clone();
            sort(&mut sorted);
            let mut right = list;
            right.sort();
            assert_eq!(sorted, right);
        }
    }

    #[test]
    fn a_list_is_cut_into_parts() {
        let mut list = [0; 6];
        let parts = cut(&mut list, [1, 0, 3]);
        assert_eq!(
            parts.iter().map(|part| part.len()).collect::<Vec<_>>(),
            [1, 0, 3]
        );
        for (number, part) in (1..).zip(parts) {
            part.fill(number);
        }
        assert_eq!(list, [1, 3, 3, 3, 0, 0]);
    }
}
