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

    /// Makes the list longer or shorter. New items hold anything until they are written.
    /// When there is no room for them, the list stays as it was.
    pub fn resize(&mut self, gpu: &Gpu, len: usize) -> Result<(), Error> {
        let kept = (self.len.min(len) * Self::ITEM) as u64;
        if (len * Self::ITEM) as u64 > self.buffer.size() {
            let most = gpu.largest_buffer() as usize / Self::ITEM;
            if len > most {
                return Err(Error::OutOfMemory { what: self.label });
            }
            let room = len.next_power_of_two().min(most);
            let larger = gpu.checked(self.label, || {
                Self::allocate(gpu, self.label, self.usage, room)
            })?;
            if kept > 0 {
                let mut encoder = gpu.device.create_command_encoder(&Default::default());
                encoder.copy_buffer_to_buffer(&self.buffer, 0, &larger, 0, kept);
                gpu.queue.submit([encoder.finish()]);
            }
            self.buffer = larger;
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
            gpu.queue
                .write_buffer(&self.buffer, offset, bytemuck::cast_slice(items));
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
