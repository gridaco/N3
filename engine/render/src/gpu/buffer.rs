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

    /// Adds `items` at the end and returns the index of the first one. When there is no
    /// room for them, the list stays as it was.
    pub fn extend(&mut self, gpu: &Gpu, items: &[T]) -> Result<usize, Error> {
        self.reserve(gpu, items.len())?;
        let first = self.len;
        self.len += items.len();
        self.write(gpu, first, items);
        Ok(first)
    }

    /// Replaces the whole list.
    pub fn replace(&mut self, gpu: &Gpu, items: &[T]) -> Result<(), Error> {
        self.len = 0;
        self.extend(gpu, items).map(drop)
    }

    fn write(&self, gpu: &Gpu, first: usize, items: &[T]) {
        if !items.is_empty() {
            let offset = (first * Self::ITEM) as u64;
            gpu.queue
                .write_buffer(&self.buffer, offset, bytemuck::cast_slice(items));
        }
    }

    /// Makes room for this many more items, so that adding them cannot fail.
    pub fn reserve(&mut self, gpu: &Gpu, more: usize) -> Result<(), Error> {
        let items = self.len + more;
        if (items * Self::ITEM) as u64 <= self.buffer.size() {
            return Ok(());
        }
        let larger = gpu.checked(self.label, || {
            Self::allocate(gpu, self.label, self.usage, items.next_power_of_two())
        })?;
        let used = (self.len * Self::ITEM) as u64;
        if used > 0 {
            let mut encoder = gpu.device.create_command_encoder(&Default::default());
            encoder.copy_buffer_to_buffer(&self.buffer, 0, &larger, 0, used);
            gpu.queue.submit([encoder.finish()]);
        }
        self.buffer = larger;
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
