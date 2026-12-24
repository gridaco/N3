//! The caller's graphics card, and the small helpers the rest is built on.

use bytemuck::AnyBitPattern;

use crate::Error;

mod buffer;
mod letter;
mod needs;
mod pool;
mod shader;
mod stopwatch;
#[cfg(test)]
pub(crate) mod testing;

pub(crate) use buffer::GrowingBuffer;
pub(crate) use letter::{Letter, Lost};
pub use needs::Needs;
pub(crate) use pool::Pool;
pub(crate) use shader::shader_module;
use stopwatch::Stopwatches;
pub(crate) use stopwatch::{Stopwatch, Times};

/// The device and queue the caller opened. A copy of this is a cheap handle to the same.
#[derive(Debug, Clone)]
pub(crate) struct Gpu {
    pub device: wgpu::Device,
    pub queue: wgpu::Queue,
    stopwatches: Stopwatches,
}

impl Gpu {
    pub fn new(device: &wgpu::Device, queue: &wgpu::Queue) -> Self {
        Self {
            stopwatches: Stopwatches::new(device),
            device: device.clone(),
            queue: queue.clone(),
        }
    }

    /// The most bytes one buffer can have that shaders use as a whole.
    pub fn largest_buffer(&self) -> u64 {
        let limits = self.device.limits();
        limits
            .max_buffer_size
            .min(limits.max_storage_buffer_binding_size)
    }

    /// Runs `make`, and turns what the device says against it into an error. `what`
    /// completes the sentence "no room for ...".
    pub fn checked<T>(&self, what: &'static str, make: impl FnOnce() -> T) -> Result<T, Error> {
        let memory = self.device.push_error_scope(wgpu::ErrorFilter::OutOfMemory);
        let validation = self.device.push_error_scope(wgpu::ErrorFilter::Validation);
        let made = make();
        let refused = pollster::block_on(validation.pop());
        let is_full = pollster::block_on(memory.pop()).is_some();
        // A device that is gone says nothing when it makes things that cannot be used. But
        // it takes no more work, not even an empty list.
        if self.queue.submit([]).is_none() {
            return Err(Error::DeviceLost);
        }
        match refused {
            Some(error) => Err(Error::Device(error.to_string())),
            None if is_full => Err(Error::OutOfMemory { what }),
            None => Ok(made),
        }
    }

    /// Why the card did not do work that it had accepted.
    pub fn why_work_is_lost(&self) -> Error {
        match self.queue.submit([]) {
            None => Error::DeviceLost,
            Some(_) => Error::LostWork,
        }
    }

    pub fn submit_and_wait(&self, encoder: wgpu::CommandEncoder) -> Result<(), Error> {
        let submission = self.queue.submit([encoder.finish()]);
        self.device
            .poll(wgpu::PollType::Wait {
                submission_index: Some(submission.ok_or(Error::DeviceLost)?),
                timeout: None,
            })
            .map(drop)
            .map_err(|error| Error::Device(error.to_string()))
    }

    /// Copies a whole buffer back. Waits until the card has finished everything.
    pub fn read<T: AnyBitPattern>(&self, buffer: &wgpu::Buffer) -> Result<Vec<T>, Error> {
        self.read_part(buffer, 0..buffer.size())
    }

    /// Copies a part of a buffer back. The range counts bytes.
    pub fn read_part<T: AnyBitPattern>(
        &self,
        buffer: &wgpu::Buffer,
        part: std::ops::Range<u64>,
    ) -> Result<Vec<T>, Error> {
        let size = part.end - part.start;
        let readable = self.checked("a copy of the picture", || {
            self.device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("copy to read"),
                size,
                usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            })
        })?;
        let mut encoder = self.device.create_command_encoder(&Default::default());
        encoder.copy_buffer_to_buffer(buffer, part.start, &readable, 0, size);
        // A failure shows as an error from `get_mapped_range` below.
        encoder.map_buffer_on_submit(&readable, wgpu::MapMode::Read, .., |_| {});
        self.submit_and_wait(encoder)?;
        let bytes = readable
            .get_mapped_range(..)
            .map_err(|_| self.why_work_is_lost())?;
        Ok(bytes
            .chunks_exact(size_of::<T>())
            .map(bytemuck::pod_read_unaligned)
            .collect())
    }

    /// Binds whole buffers to the places 0, 1, 2 and so on.
    pub fn bind_group(
        &self,
        label: &str,
        layout: &wgpu::BindGroupLayout,
        buffers: &[&wgpu::Buffer],
    ) -> wgpu::BindGroup {
        let entries: Vec<_> = buffers
            .iter()
            .enumerate()
            .map(|(binding, buffer)| wgpu::BindGroupEntry {
                binding: binding as u32,
                resource: buffer.as_entire_binding(),
            })
            .collect();
        self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some(label),
            layout,
            entries: &entries,
        })
    }
}

/// The layout entry for a uniform buffer that compute shaders use.
pub(crate) fn uniform_entry(binding: u32) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding,
        visibility: wgpu::ShaderStages::COMPUTE,
        ty: wgpu::BindingType::Buffer {
            ty: wgpu::BufferBindingType::Uniform,
            has_dynamic_offset: false,
            min_binding_size: None,
        },
        count: None,
    }
}

/// Layout entries for storage buffers that compute shaders use.
pub(crate) fn storage_entries(
    bindings: std::ops::Range<u32>,
    read_only: bool,
) -> Vec<wgpu::BindGroupLayoutEntry> {
    bindings
        .map(|binding| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::COMPUTE,
            ty: wgpu::BindingType::Buffer {
                ty: wgpu::BufferBindingType::Storage { read_only },
                has_dynamic_offset: false,
                min_binding_size: None,
            },
            count: None,
        })
        .collect()
}
