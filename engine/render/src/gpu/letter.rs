use std::marker::PhantomData;
use std::sync::{Arc, OnceLock};

use bytemuck::AnyBitPattern;

use crate::Error;

use super::Gpu;

/// A small value on its way from the graphics card to the processor.
#[derive(Debug)]
pub(crate) struct Letter<T> {
    readable: wgpu::Buffer,
    arrived: Arc<OnceLock<bool>>,
    content: PhantomData<T>,
}

impl<T: AnyBitPattern> Letter<T> {
    /// Copies the start of `from` at this point of `encoder`, once it is submitted.
    pub fn send(gpu: &Gpu, encoder: &mut wgpu::CommandEncoder, from: &wgpu::Buffer) -> Self {
        let size = size_of::<T>() as u64;
        let readable = gpu.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("letter"),
            size,
            usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        encoder.copy_buffer_to_buffer(from, 0, &readable, 0, size);
        let arrived = Arc::new(OnceLock::new());
        let answer = arrived.clone();
        encoder.map_buffer_on_submit(&readable, wgpu::MapMode::Read, .., move |mapped| {
            // The first answer counts, and there is only one.
            let _ = answer.set(mapped.is_ok());
        });
        Self {
            readable,
            arrived,
            content: PhantomData,
        }
    }

    /// The value, or `None` while it is still on its way. It can only arrive while the
    /// device is polled.
    pub fn open(&self) -> Result<Option<T>, Error> {
        match self.arrived.get() {
            None => Ok(None),
            Some(false) => Err(Error::LostWork),
            Some(true) => {
                let bytes = self
                    .readable
                    .get_mapped_range(..)
                    .map_err(|_| Error::LostWork)?;
                Ok(Some(bytemuck::pod_read_unaligned(&bytes)))
            }
        }
    }
}
