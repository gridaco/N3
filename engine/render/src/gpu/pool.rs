use std::collections::BTreeMap;
use std::ops::Range;

use bytemuck::{AnyBitPattern, NoUninit};

use crate::Error;

use super::{Gpu, GrowingBuffer};

/// A list on the graphics card whose parts come and go. New parts use the room that
/// removed ones left behind.
#[derive(Debug)]
pub(crate) struct Pool<T> {
    list: GrowingBuffer<T>,
    gaps: Gaps,
}

impl<T: NoUninit> Pool<T> {
    pub fn new(gpu: &Gpu, label: &'static str, extra_usage: wgpu::BufferUsages) -> Self {
        Self {
            list: GrowingBuffer::new(gpu, label, extra_usage),
            gaps: Gaps::default(),
        }
    }

    /// Changes when the list grows.
    pub fn buffer(&self) -> &wgpu::Buffer {
        self.list.buffer()
    }

    /// Returns where the items are now. They stay there until they are removed.
    pub fn add(&mut self, gpu: &Gpu, items: &[T]) -> Result<Range<usize>, Error> {
        let part = self.make_room(gpu, items.len())?;
        self.write(gpu, part.start, items);
        Ok(part)
    }

    /// Room for items that are written later.
    pub fn make_room(&mut self, gpu: &Gpu, len: usize) -> Result<Range<usize>, Error> {
        let start = match self.gaps.take(len) {
            Some(start) => start,
            None => {
                let end = self.list.len();
                self.list.resize(gpu, end + len)?;
                end
            }
        };
        Ok(start..start + len)
    }

    pub fn write(&self, gpu: &Gpu, start: usize, items: &[T]) {
        self.list.write(gpu, start, items);
    }

    /// Copies parts back, one behind the other. Waits until the card has finished everything.
    pub fn read<'a>(
        &self,
        gpu: &Gpu,
        parts: impl Iterator<Item = &'a Range<usize>>,
    ) -> Result<Vec<T>, Error>
    where
        T: AnyBitPattern,
    {
        let bytes = |item: usize| (item * size_of::<T>()) as u64;
        let parts = parts.map(|part| bytes(part.start)..bytes(part.end));
        gpu.read_parts(self.buffer(), &parts.collect::<Vec<_>>())
    }

    pub fn remove(&mut self, part: Range<usize>) {
        let gap = self.gaps.give(part);
        if gap.end == self.list.len() {
            self.gaps.by_start.remove(&gap.start);
            self.list.shrink(gap.start);
        }
    }
}

/// Room between the parts of a list. Two gaps never touch.
#[derive(Debug, Default)]
struct Gaps {
    /// Where each gap ends.
    by_start: BTreeMap<usize, usize>,
}

impl Gaps {
    /// Takes room out of the first gap that is large enough.
    fn take(&mut self, len: usize) -> Option<usize> {
        let large_enough = |(start, end): &(&usize, &usize)| **end - **start >= len;
        let (&start, &end) = self.by_start.iter().find(large_enough)?;
        self.by_start.remove(&start);
        if start + len < end {
            self.by_start.insert(start + len, end);
        }
        Some(start)
    }

    /// Returns the gap that `part` is in now.
    fn give(&mut self, part: Range<usize>) -> Range<usize> {
        let mut gap = part;
        if gap.is_empty() {
            return gap;
        }
        if let Some((&start, &end)) = self.by_start.range(..gap.start).next_back()
            && end == gap.start
        {
            gap.start = start;
        }
        if let Some(end) = self.by_start.remove(&gap.end) {
            gap.end = end;
        }
        self.by_start.insert(gap.start, gap.end);
        gap
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gpu::testing::test_gpu;

    #[test]
    fn parts_find_room_in_gaps_and_never_overlap() {
        let gpu = test_gpu();
        let mut pool = Pool::<u32>::new(&gpu, "test", wgpu::BufferUsages::empty());
        let mut parts: Vec<(u32, Range<usize>)> = Vec::new();
        // Sizes and choices that repeat late. Small parts come and go, so there are gaps.
        for step in 0..2000_u32 {
            let dice = step.wrapping_mul(2_654_435_769) >> 7;
            if parts.len() > 20 {
                let (_, part) = parts.swap_remove(dice as usize % parts.len());
                pool.remove(part);
            }
            let len = 1 + (dice >> 9) as usize % 50;
            parts.push((step, pool.add(&gpu, &vec![step; len]).unwrap()));
        }
        let content: Vec<u32> = gpu.read(pool.buffer()).unwrap();
        for (step, part) in &parts {
            assert!(content[part.clone()].iter().all(|word| word == step));
        }
        let used: usize = parts.iter().map(|(_, part)| part.len()).sum();
        assert!(pool.list.len() < 3 * used, "{} for {used}", pool.list.len());

        for (_, part) in parts {
            pool.remove(part);
        }
        assert_eq!((pool.list.len(), pool.gaps.by_start.len()), (0, 0));
    }
}
