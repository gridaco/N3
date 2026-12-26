use std::marker::PhantomData;

use bytemuck::NoUninit;

use crate::Error;

use super::Gpu;

/// A list on the graphics card that can grow. Growing copies the old content into a
/// larger buffer, so everything that refers to [`Self::buffer`] must ask again.
#[derive(Debug)]
pub(crate) struct GrowingBuffer<T> {
    label: &'static str,
    usage: wgpu::BufferUsages,
    buffer: wgpu::Buffer,
    len: usize,
    item: PhantomData<T>,
}

/// A list with more bytes than this grows by a quarter, and not to twice its size. It is copied more
/// often then, but what a large scene needs may be all the memory that there is.
const LARGE: usize = 1 << 24;

impl<T: NoUninit> GrowingBuffer<T> {
    const ITEM: usize = size_of::<T>();

    pub fn new(gpu: &Gpu, label: &'static str, extra_usage: wgpu::BufferUsages) -> Self {
        let usage = wgpu::BufferUsages::STORAGE
            | wgpu::BufferUsages::COPY_DST
            | wgpu::BufferUsages::COPY_SRC
            | extra_usage;
        // Bindings may not be empty, so there is always room for a few items.
        let buffer = Self::allocate(gpu, label, usage, 16);
        Self {
            label,
            usage,
            buffer,
            len: 0,
            item: PhantomData,
        }
    }

    pub fn buffer(&self) -> &wgpu::Buffer {
        &self.buffer
    }

    pub fn len(&self) -> usize {
        self.len
    }

    /// Makes the list longer or shorter. New items hold anything until they are written.
    /// When there is no room for them, the list stays as it was.
    pub fn resize(&mut self, gpu: &Gpu, len: usize) -> Result<(), Error> {
        let kept = (self.len.min(len) * Self::ITEM) as u64;
        if (len * Self::ITEM) as u64 > self.buffer.size() {
            let most = gpu.largest_buffer() as usize / Self::ITEM;
            if len > most {
                return Err(Error::OutOfMemory { what: self.label });
            }
            let room = if len * Self::ITEM <= LARGE {
                len.next_power_of_two()
            } else {
                let before = self.buffer.size() as usize / Self::ITEM;
                len.max(before + before / 4)
            };
            let room = room.min(most);
            let larger = gpu.checked(self.label, || {
                Self::allocate(gpu, self.label, self.usage, room)
            })?;
            let smaller = std::mem::replace(&mut self.buffer, larger.clone());
            if kept > 0 {
                gpu.send(move |encoder| {
                    encoder.copy_buffer_to_buffer(&smaller, 0, &larger, 0, kept);
                });
            }
        }
        self.len = len;
        Ok(())
    }

    pub fn shrink(&mut self, len: usize) {
        self.len = self.len.min(len);
    }

    /// Replaces items that are in the list.
    pub fn write(&self, gpu: &Gpu, first: usize, items: &[T]) {
        assert!(
            first + items.len() <= self.len,
            "beyond the end of the list"
        );
        if !items.is_empty() {
            let offset = (first * Self::ITEM) as u64;
            gpu.write(&self.buffer, offset, bytemuck::cast_slice(items));
        }
    }

    /// Replaces the whole list.
    pub fn replace(&mut self, gpu: &Gpu, items: &[T]) -> Result<(), Error> {
        self.shrink(0);
        self.resize(gpu, items.len())?;
        self.write(gpu, 0, items);
        Ok(())
    }

    fn allocate(
        gpu: &Gpu,
        label: &'static str,
        usage: wgpu::BufferUsages,
        items: usize,
    ) -> wgpu::Buffer {
        gpu.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some(label),
            size: ((items * Self::ITEM) as u64).next_multiple_of(wgpu::COPY_BUFFER_ALIGNMENT),
            usage,
            mapped_at_creation: false,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gpu::testing::test_gpu;

    #[test]
    fn only_a_small_list_has_much_room_to_spare() {
        let gpu = test_gpu();
        let mut list = GrowingBuffer::<u32>::new(&gpu, "test", wgpu::BufferUsages::empty());
        let mut lens = vec![1, 17, 1000, 100_000, 5_000_000];
        lens.extend((1..=8).map(|step| 5_000_000 + step * 400_000));
        let mut moves = 0;
        for len in lens {
            let before = list.buffer().clone();
            list.resize(&gpu, len).unwrap();
            let room = list.buffer().size() as usize / 4;
            let most = if 4 * len <= LARGE {
                2 * len.max(16)
            } else {
                len + len / 4
            };
            assert!((len..=most).contains(&room), "{room} for {len}");
            moves += u32::from(before != *list.buffer());
        }
        // From 5 to 8.2 million, it goes over 6.25 and 7.8 million.
        assert_eq!(moves, 4 + 3);
    }
}
