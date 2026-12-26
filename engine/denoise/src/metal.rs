//! What we need from Metal, the graphics interface that wgpu uses on a Mac.
//!
//! Both libraries speak Metal. And only Metal says how a piece of work ended: wgpu never
//! hears that the card has lost something (gfx-rs/wgpu#9545).

use std::fmt;
use std::ops::Deref;

use objc2::rc::{Retained, autoreleasepool};
use objc2::runtime::ProtocolObject;
use objc2_foundation::{NSError, NSString};
use objc2_metal::{
    MTLBuffer, MTLCommandBuffer, MTLCommandBufferError, MTLCommandBufferStatus, MTLCommandQueue,
    MTLComputeCommandEncoder, MTLComputePipelineState, MTLDevice, MTLLibrary, MTLResourceOptions,
    MTLSize, MTLTexture, MTLTextureType,
};
use wgpu::hal;
use wgpu::hal::api::Metal;

use crate::Error;

pub(crate) type Device = ProtocolObject<dyn MTLDevice>;
pub(crate) type Queue = ProtocolObject<dyn MTLCommandQueue>;
pub(crate) type Commands = ProtocolObject<dyn MTLCommandBuffer>;
pub(crate) type Pass = ProtocolObject<dyn MTLComputeCommandEncoder>;
pub(crate) type Buffer = ProtocolObject<dyn MTLBuffer>;
pub(crate) type Program = ProtocolObject<dyn MTLComputePipelineState>;
pub(crate) type Texture = ProtocolObject<dyn MTLTexture>;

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

    /// Whether [`Self::end`] would have to wait.
    pub fn is_over(&self) -> bool {
        self.0.status() >= MTLCommandBufferStatus::Completed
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

/// Has the caller paint between two pieces of work of ours, all of it in the caller's queue.
///
/// Neither wgpu nor Metal keeps alive what the two pieces use. Whoever calls this has to, until
/// both have ended. After an error they have.
pub(crate) fn around(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    before: impl FnOnce(&Commands),
    paint: impl FnOnce(&mut wgpu::CommandEncoder),
    after: impl FnOnce(&Commands),
) -> Result<[Handed; 2], Error> {
    let memory = device.push_error_scope(wgpu::ErrorFilter::OutOfMemory);
    let validation = device.push_error_scope(wgpu::ErrorFilter::Validation);
    // What Metal records itself and what wgpu records must not share an encoder.
    let [mut first, mut painting, mut last] = [(); 3].map(|()| {
        device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("picture with noise"),
        })
    });
    let handed = record(&mut first, before).and_then(|before| {
        paint(&mut painting);
        Ok([before, record(&mut last, after)?])
    });
    let submitted = queue.submit([first.finish(), painting.finish(), last.finish()]);

    let refused = pollster::block_on(validation.pop());
    let full = pollster::block_on(memory.pop());
    let handed = handed?;
    let error = match (refused, full, submitted) {
        (Some(error), ..) => Error::Device(error.to_string()),
        (_, Some(_), _) => Error::OutOfMemory {
            what: "the picture",
        },
        (.., None) => Error::DeviceLost,
        (.., Some(_)) => return Ok(handed),
    };
    for handed in handed {
        let _ = handed.end();
    }
    Err(error)
}

/// Records into `encoder` without wgpu's help. Nothing else may be recorded into it.
fn record(
    encoder: &mut wgpu::CommandEncoder,
    commands: impl FnOnce(&Commands),
) -> Result<Handed, Error> {
    // SAFETY: the encoder is only used like this, and wgpu ends and hands in the commands.
    let recorded = unsafe {
        encoder.as_hal_mut::<Metal, _, _>(|encoder| {
            let raw = encoder?.raw_command_buffer()?;
            // Apple's code leaves things in a pool. The caller's thread may have none, and then
            // they would stay there forever.
            autoreleasepool(|_| commands(raw));
            Some(Handed::new(objc2::Message::retain(raw)))
        })
    };
    // Only a device that is gone does not give any.
    recorded.ok_or(Error::DeviceLost)
}

/// Compiles programs for the card. The answer finds each of them by its name.
pub(crate) fn compile(
    device: &Device,
    source: &str,
) -> Result<impl Fn(&str) -> Result<Retained<Program>, Error>, Error> {
    let refused =
        |error: Retained<NSError>| Error::Device(error.localizedDescription().to_string());
    let library = device
        .newLibraryWithSource_options_error(&NSString::from_str(source), None)
        .map_err(refused)?;
    Ok(move |name: &str| {
        let function = library
            .newFunctionWithName(&NSString::from_str(name))
            .ok_or_else(|| Error::Device(format!("nobody has written {name}")))?;
        library
            .device()
            .newComputePipelineStateWithFunction_error(&function)
            .map_err(refused)
    })
}

/// Runs `program` once for each place of a picture.
pub(crate) fn dispatch(pass: &Pass, program: &Program, [width, height]: [usize; 2]) {
    let size = |width, height| MTLSize {
        width,
        height,
        depth: 1,
    };
    let across = program.threadExecutionWidth();
    pass.setComputePipelineState(program);
    pass.dispatchThreads_threadsPerThreadgroup(
        size(width, height),
        size(across, program.maxTotalThreadsPerThreadgroup() / across),
    );
}

/// Lets wgpu use a texture of ours, which has a single layer without smaller copies.
///
/// It counts as written already. So something has to write to all of it before anybody reads.
pub(crate) fn wrap(
    device: &wgpu::Device,
    raw: Retained<Texture>,
    format: wgpu::TextureFormat,
    usage: wgpu::TextureUsages,
) -> wgpu::Texture {
    let (width, height) = (raw.width() as u32, raw.height() as u32);
    let same = wgpu::TextureDescriptor {
        label: Some("noise removal"),
        size: wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage,
        view_formats: &[],
        texture_binding_view_dimension: None,
    };
    let extent = hal::CopyExtent {
        width,
        height,
        depth: 1,
    };
    let kind = MTLTextureType::Type2D;
    // SAFETY: the texture is from this device and has the shape that we say.
    unsafe {
        let raw = hal::metal::Device::texture_from_raw(raw, format, kind, 1, 1, extent, None);
        device.create_texture_from_hal::<Metal>(raw, &same, wgpu::TextureUses::UNINITIALIZED, true)
    }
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
