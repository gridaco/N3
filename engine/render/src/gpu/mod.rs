//! The caller's graphics card, and the small helpers the rest is built on.

use std::ops::Range;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use bytemuck::AnyBitPattern;

use crate::Error;

mod buffer;
mod changes;
mod letter;
mod needs;
mod pool;
mod shader;
mod stopwatch;
#[cfg(test)]
pub(crate) mod testing;
mod uploads;

pub(crate) use buffer::GrowingBuffer;
pub(crate) use changes::{Changes, in_pieces, parts};
pub(crate) use letter::{Letter, Lost};
pub use needs::Needs;
pub(crate) use pool::Pool;
pub(crate) use shader::shader_module;
use stopwatch::Stopwatches;
pub(crate) use stopwatch::{Stopwatch, Times};
use uploads::Uploads;

/// The device and queue the caller opened. A copy of this is a cheap handle to the same.
#[derive(Debug, Clone)]
pub(crate) struct Gpu {
    pub device: wgpu::Device,
    pub queue: wgpu::Queue,
    stopwatches: Stopwatches,
    uploads: Arc<Mutex<Uploads>>,
}

impl Gpu {
    pub fn new(device: &wgpu::Device, queue: &wgpu::Queue) -> Self {
        Self {
            stopwatches: Stopwatches::new(device),
            device: device.clone(),
            queue: queue.clone(),
            uploads: Arc::default(),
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

    /// Puts bytes into a buffer, before anything that is submitted from now on.
    pub fn write(&self, buffer: &wgpu::Buffer, offset: u64, bytes: &[u8]) {
        self.upload(|uploads| uploads.write(&self.device, buffer, offset, bytes));
    }

    /// Like [`Self::write`]. `bytes` are all layers of the texture, row by row and without
    /// gaps.
    pub fn write_texture(&self, texture: &wgpu::Texture, bytes: &[u8]) {
        self.upload(|uploads| uploads.write_texture(&self.device, texture, bytes));
    }

    /// Like [`Self::write`], for data that the card makes itself. When it is restarted, the
    /// commands may run a second time.
    pub fn send(&self, commands: impl Fn(&mut wgpu::CommandEncoder) + Send + 'static) {
        self.upload(|uploads| uploads.send(commands));
    }

    fn upload(&self, add: impl FnOnce(&mut Uploads)) {
        let mut uploads = self.uploads();
        add(&mut uploads);
        if uploads.are_many() {
            drop(uploads);
            // Whoever hands in something next hears it when the device is gone.
            let _ = self.hand_in();
        }
    }

    /// Like [`Self::write`], but at this point of `encoder`. So it gets lost only together with
    /// the rest of it.
    pub fn write_within(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        buffer: &wgpu::Buffer,
        bytes: &[u8],
    ) {
        put(&self.device, encoder, buffer, 0, bytes);
    }

    /// Hands in everything that was written, for commands that the caller will submit.
    pub fn hand_in(&self) -> Result<(), Error> {
        self.hand_in_all(&mut self.uploads())
    }

    fn hand_in_all(&self, uploads: &mut Uploads) -> Result<(), Error> {
        let Some(commands) = uploads.record(&self.device) else {
            return Ok(());
        };
        let submission = self.queue.submit([commands]);
        submission.map(drop).ok_or(Error::DeviceLost)
    }

    /// Whether what is written with one of them arrives before the work of the other.
    pub fn is_same(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.uploads, &other.uploads)
    }

    /// Hands in commands, after everything that was written.
    pub fn submit(&self, encoder: wgpu::CommandEncoder) -> Result<wgpu::SubmissionIndex, Error> {
        // Nobody may come in between, or older data could arrive after newer. And it goes apart from
        // the commands, so that it also arrives when these are refused.
        let mut uploads = self.uploads();
        self.hand_in_all(&mut uploads)?;
        let mistakes = self.device.push_error_scope(wgpu::ErrorFilter::Validation);
        let submission = self.queue.submit([encoder.finish()]);
        match pollster::block_on(mistakes.pop()) {
            Some(mistake) => Err(Error::Device(mistake.to_string())),
            None => submission.ok_or(Error::DeviceLost),
        }
    }

    /// Hands in commands and waits until the card has done them.
    pub fn run(&self, mut encoder: wgpu::CommandEncoder) -> Result<(), Error> {
        let letter = Letter::empty(&self.device, &mut encoder);
        self.wait_for(&letter, encoder).map(drop)
    }

    /// How often the card has lost something that was written, for example because it was
    /// restarted. It is written again, but what was drawn in between is wrong.
    pub fn losses(&self) -> u32 {
        self.uploads().losses()
    }

    /// As if the card was restarted before it got to what was written.
    #[cfg(test)]
    pub fn lose_uploads(&self) {
        let nothing = self.uploads().lose(&self.device);
        self.queue.submit([nothing]);
    }

    fn uploads(&self) -> MutexGuard<'_, Uploads> {
        // Whoever panicked in between left the lists whole.
        self.uploads.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Copies a whole buffer back. Waits until the card has finished everything.
    #[cfg(test)]
    pub fn read<T: AnyBitPattern>(&self, buffer: &wgpu::Buffer) -> Result<Vec<T>, Error> {
        self.read_part(buffer, 0..buffer.size())
    }

    /// Copies a part of a buffer back. The range counts bytes.
    pub fn read_part<T: AnyBitPattern>(
        &self,
        buffer: &wgpu::Buffer,
        part: Range<u64>,
    ) -> Result<Vec<T>, Error> {
        self.read_parts(buffer, &[part])
    }

    /// The same for several parts, one behind the other. That takes hardly longer than one.
    pub fn read_parts<T: AnyBitPattern>(
        &self,
        buffer: &wgpu::Buffer,
        parts: &[Range<u64>],
    ) -> Result<Vec<T>, Error> {
        let mut encoder = self.device.create_command_encoder(&Default::default());
        let letter = self.checked("a copy of the picture", || {
            Letter::send_all(&self.device, &mut encoder, buffer, parts)
        })?;
        self.wait_for(&letter, encoder)
    }

    /// Hands in the commands that send a letter, and waits for it.
    fn wait_for<T: AnyBitPattern>(
        &self,
        letter: &Letter<T>,
        encoder: wgpu::CommandEncoder,
    ) -> Result<Vec<T>, Error> {
        let submission = self.submit(encoder)?;
        self.device
            .poll(wgpu::PollType::Wait {
                submission_index: Some(submission),
                timeout: None,
            })
            .map_err(|error| Error::Device(error.to_string()))?;
        letter.read().map_err(|Lost| self.why_work_is_lost())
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

/// Puts bytes into a buffer at this point of `encoder`.
fn put(
    device: &wgpu::Device,
    encoder: &mut wgpu::CommandEncoder,
    to: &wgpu::Buffer,
    offset: u64,
    bytes: &[u8],
) {
    let from = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("upload"),
        size: bytes.len() as u64,
        // The processor writes such memory itself. Any other would be work for the card in a
        // command list of its own, which can get lost alone.
        usage: wgpu::BufferUsages::MAP_WRITE | wgpu::BufferUsages::COPY_SRC,
        mapped_at_creation: true,
    });
    // There is none when the device is gone. Whoever submits `encoder` hears of that.
    if let Ok(mut memory) = from.get_mapped_range_mut(..) {
        memory.copy_from_slice(bytes);
    }
    from.unmap();
    encoder.copy_buffer_to_buffer(&from, 0, to, offset, bytes.len() as u64);
}
