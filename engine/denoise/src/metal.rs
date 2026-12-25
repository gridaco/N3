//! What we need from Metal, the graphics interface that wgpu uses on a Mac.
//!
//! Both libraries speak Metal. And only Metal says how a piece of work ended: wgpu never
//! hears that the card has lost something (gfx-rs/wgpu#9545).

use std::fmt;
use std::ops::Deref;

use objc2::rc::Retained;
use objc2::runtime::ProtocolObject;
use objc2_metal::{
    MTLBuffer, MTLCommandBuffer, MTLCommandBufferError, MTLCommandBufferStatus, MTLCommandQueue,
    MTLComputePipelineState, MTLDevice, MTLResourceOptions,
};
use wgpu::hal::api::Metal;

use crate::Error;

pub(crate) type Device = ProtocolObject<dyn MTLDevice>;
pub(crate) type Queue = ProtocolObject<dyn MTLCommandQueue>;
pub(crate) type Commands = ProtocolObject<dyn MTLCommandBuffer>;
pub(crate) type Buffer = ProtocolObject<dyn MTLBuffer>;
pub(crate) type Program = ProtocolObject<dyn MTLComputePipelineState>;

/// Metal's name for the caller's device.
pub(crate) fn device_of(device: &wgpu::Device) -> Result<Retained<Device>, Error> {
    // SAFETY: we only take a second hold on it.
    let metal = unsafe { device.as_hal::<Metal>() };
    match metal {
        Some(metal) => Ok(metal.raw_device().clone()),
        None => Err(Error::Unsupported("the device does not use Metal".into())),
    }
}

/// Memory that the processor and the card share.
pub(crate) struct Memory(Retained<Buffer>);

// SAFETY: every thread may use Metal's buffers. Who reads and who writes, and when, is up to
// those who use the memory, also when all of them are on one thread.
unsafe impl Send for Memory {}
// SAFETY: as above.
unsafe impl Sync for Memory {}

impl Memory {
    pub fn new(device: &Device, size: usize, what: &'static str) -> Result<Self, Error> {
        if size > device.maxBufferLength() {
            return Err(Error::OutOfMemory { what });
        }
        device
            .newBufferWithLength_options(size, MTLResourceOptions::StorageModeShared)
            .map(Self)
            .ok_or(Error::OutOfMemory { what })
    }
}

impl Deref for Memory {
    type Target = Buffer;

    fn deref(&self) -> &Buffer {
        &self.0
    }
}

/// Work for the card that was not recorded through wgpu, so somebody can ask how it ended.
#[derive(Clone)]
pub(crate) struct Handed(Retained<Commands>);

// SAFETY: recording commands is for one thread at a time, but we are done with that. Waiting
// for the end and asking how it was is allowed from everywhere.
unsafe impl Send for Handed {}

impl fmt::Debug for Handed {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Handed({:?})", self.0.status())
    }
}

impl Handed {
    pub fn new(commands: Retained<Commands>) -> Self {
        Self(commands)
    }

    /// Waits until the card is done with it, and says how it ended.
    pub fn end(&self) -> Result<(), Error> {
        // Nobody would ever wake us from waiting for work that was not handed in.
        if self.0.status() >= MTLCommandBufferStatus::Committed {
            self.0.waitUntilCompleted();
        }
        how_it_ended(self.0.status(), self.0.error().map(|error| error.code()))
    }
}

/// Everything that is not completed is lost. A card that is restarted says so with one of many
/// numbers, and which one it is makes no difference to us.
fn how_it_ended(status: MTLCommandBufferStatus, error: Option<isize>) -> Result<(), Error> {
    const FULL: isize = MTLCommandBufferError::OutOfMemory.0 as isize;
    match (status, error) {
        (MTLCommandBufferStatus::Completed, None) => Ok(()),
        (_, Some(FULL)) => Err(Error::OutOfMemory {
            what: "the picture without noise",
        }),
        _ => Err(Error::LostWork),
    }
}

/// Records into `encoder` without wgpu's help. Nothing else may be recorded into it.
pub(crate) fn record<T>(
    encoder: &mut wgpu::CommandEncoder,
    commands: impl FnOnce(&Commands) -> T,
) -> Result<(Handed, T), Error> {
    // SAFETY: the encoder is only used like this, and wgpu ends and hands in the commands.
    let recorded = unsafe {
        encoder.as_hal_mut::<Metal, _, _>(|encoder| {
            let raw = encoder?.raw_command_buffer()?;
            let kept = objc2::Message::retain(raw);
            Some((Handed::new(kept), commands(raw)))
        })
    };
    // Only a device that is gone does not give any.
    recorded.ok_or(Error::DeviceLost)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_completed_work_counts() {
        use MTLCommandBufferStatus as Status;
        let ended = |status, error: Option<MTLCommandBufferError>| {
            how_it_ended(status, error.map(|error| error.0 as isize))
        };
        assert!(ended(Status::Completed, None).is_ok());
        for status in [
            Status::NotEnqueued,
            Status::Enqueued,
            Status::Committed,
            Status::Scheduled,
            Status::Error,
        ] {
            assert!(matches!(ended(status, None), Err(Error::LostWork)));
        }
        let timeout = ended(Status::Error, Some(MTLCommandBufferError::Timeout));
        assert!(matches!(timeout, Err(Error::LostWork)));
        let full = ended(Status::Error, Some(MTLCommandBufferError::OutOfMemory));
        assert!(matches!(full, Err(Error::OutOfMemory { .. })));
    }
}
