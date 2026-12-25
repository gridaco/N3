//! Intel's library, loaded while the program runs.

use std::ffi::{CStr, c_char, c_int, c_void};
use std::path::Path;
use std::ptr;

use libloading::Library;

use super::Quality;
use super::sheet::{Grain, Sheet};
use crate::{Error, metal};

/// One of the library's own objects. Whoever makes one releases it.
type Handle = *mut c_void;

macro_rules! functions {
    ($($name:ident($($argument:ty),*) $(-> $answer:ty)?;)*) => {
        /// The functions that we use, as `include/OpenImageDenoise/oidn.h` describes them.
        #[allow(non_snake_case, reason = "these are Intel's names")]
        struct Functions {
            $($name: unsafe extern "C" fn($($argument),*) $(-> $answer)?,)*
        }

        impl Functions {
            /// # Safety
            ///
            /// The library has to be Intel's, with functions of these shapes.
            unsafe fn find(library: &Library) -> Result<Self, libloading::Error> {
                // SAFETY: the caller promises the shapes.
                unsafe { Ok(Self { $($name: *library.get(stringify!($name))?,)* }) }
            }
        }
    };
}

functions! {
    oidnIsMetalDeviceSupported(*const c_void) -> bool;
    oidnNewMetalDevice(*const *const c_void, c_int) -> Handle;
    oidnCommitDevice(Handle);
    oidnSyncDevice(Handle);
    oidnReleaseDevice(Handle);
    oidnGetDeviceError(Handle, *mut *const c_char) -> c_int;
    oidnNewSharedBufferFromMetal(Handle, *const c_void) -> Handle;
    oidnReleaseBuffer(Handle);
    oidnNewFilter(Handle, *const c_char) -> Handle;
    oidnReleaseFilter(Handle);
    oidnSetFilterImage(Handle, *const c_char, Handle, c_int, usize, usize, usize, usize, usize);
    oidnSetFilterBool(Handle, *const c_char, bool);
    oidnSetFilterInt(Handle, *const c_char, c_int);
    oidnCommitFilter(Handle);
    oidnExecuteFilterAsync(Handle);
}

const FAST: c_int = 4;
/// Only this one has a larger network for pictures whose guides can be believed. Ours can,
/// down to a single sample: they have noise at edges, but none from a lens. Cleaning them first
/// makes no difference that anybody could see.
const HIGH: c_int = 6;

/// So many megabytes for one part of the picture, and about as many again for the rest. Large
/// pictures are done in parts then, so that no single piece of work keeps the card from drawing
/// for longer than a frame: 14 ms on an M4 Pro, for 10% more time. Without a limit it is twice
/// as much at 1920×1080, and four times as much for larger pictures.
const MEMORY: c_int = 400;

/// The library with everything it needs to work on one picture after the other. It is used by
/// one thread only, because the library remembers mistakes for each thread.
pub(super) struct Intel {
    call: Functions,
    device: Handle,
    /// Made with the first picture. It keeps what it has learned about the size.
    filter: Handle,
}

impl Intel {
    /// Loads the library, and lets it work in `queue`.
    pub fn open(
        folder: &Path,
        device: &metal::Device,
        queue: &metal::Queue,
    ) -> Result<Self, Error> {
        let file = folder.join("lib/libOpenImageDenoise.dylib");
        if !file.exists() {
            return Err(Error::Missing(folder.into()));
        }
        let broken = |error: libloading::Error| Error::Intel(error.to_string());
        // SAFETY: `get_intel.py` puts Intel's own file there, after checking it.
        let library = unsafe { Library::new(file) }.map_err(broken)?;
        // SAFETY: as above.
        let call = unsafe { Functions::find(&library) }.map_err(broken)?;
        // It has threads and callbacks of its own, so nobody can say when it is safe to unload.
        std::mem::forget(library);

        // SAFETY: both are objects of the kind that the functions ask for.
        unsafe {
            if !(call.oidnIsMetalDeviceSupported)((&raw const *device).cast()) {
                return Err(Error::Unsupported(
                    "Open Image Denoise needs Apple silicon and macOS 13".into(),
                ));
            }
            let queues = [(&raw const *queue).cast()];
            let device = (call.oidnNewMetalDevice)(queues.as_ptr(), 1);
            let intel = Self {
                call,
                device,
                filter: ptr::null_mut(),
            };
            intel.check()?;
            (intel.call.oidnCommitDevice)(device);
            intel.check()?;
            Ok(intel)
        }
    }

    /// Takes the noise out of `color`, and waits until the card has done it.
    pub fn run(
        &mut self,
        [color, surface, normal]: [&Sheet; 3],
        quality: Quality,
    ) -> Result<(), Error> {
        // SAFETY: all handles are from this device. The buffers live as long as the sheets, and
        // the work with them is over at the end.
        unsafe {
            if self.filter.is_null() {
                self.filter = (self.call.oidnNewFilter)(self.device, c"RT".as_ptr());
            }
            let filter = self.filter;
            self.hand_over(c"color", color, Grain::Fine);
            self.hand_over(c"albedo", surface, Grain::Coarse);
            self.hand_over(c"normal", normal, Grain::Coarse);
            // The result has three numbers for each pixel, so alpha stays what it is.
            self.hand_over(c"output", color, Grain::Fine);
            (self.call.oidnSetFilterBool)(filter, c"hdr".as_ptr(), true);
            let (level, believes_guides) = match quality {
                Quality::Fast => (FAST, false),
                Quality::High => (HIGH, true),
            };
            (self.call.oidnSetFilterInt)(filter, c"quality".as_ptr(), level);
            (self.call.oidnSetFilterBool)(filter, c"cleanAux".as_ptr(), believes_guides);
            (self.call.oidnSetFilterInt)(filter, c"maxMemoryMB".as_ptr(), MEMORY);
            (self.call.oidnCommitFilter)(filter);
            (self.call.oidnExecuteFilterAsync)(filter);
            (self.call.oidnSyncDevice)(self.device);
        }
        self.check()
    }

    /// Lets it start afresh with the next picture. When work was lost, nobody knows what is
    /// missing in what it has prepared.
    pub fn forget(&mut self) {
        let filter = std::mem::replace(&mut self.filter, ptr::null_mut());
        // SAFETY: nobody uses the filter any more. Nothing is allowed here.
        unsafe { (self.call.oidnReleaseFilter)(filter) };
    }

    /// Whether the next picture goes faster than the first one, if it has the same size.
    #[cfg(test)]
    pub fn is_prepared(&self) -> bool {
        !self.filter.is_null()
    }

    /// # Safety
    ///
    /// The filter has to be there, and the sheet has to outlive its work.
    unsafe fn hand_over(&self, name: &CStr, sheet: &Sheet, grain: Grain) {
        const FLOAT3: c_int = 3;
        const HALF3: c_int = 259;
        let format = match grain {
            Grain::Fine => FLOAT3,
            Grain::Coarse => HALF3,
        };
        let [width, height] = sheet.whole;
        // SAFETY: the numbers describe the sheet. The filter takes a hold on the buffer, so
        // ours can go.
        unsafe {
            let buffer = (&raw const *sheet.memory).cast();
            let buffer = (self.call.oidnNewSharedBufferFromMetal)(self.device, buffer);
            (self.call.oidnSetFilterImage)(
                self.filter,
                name.as_ptr(),
                buffer,
                format,
                width,
                height,
                0,
                grain.pixel(),
                sheet.row,
            );
            (self.call.oidnReleaseBuffer)(buffer);
        }
    }

    /// The first thing that went wrong on this thread since the last time.
    fn check(&self) -> Result<(), Error> {
        const NONE: c_int = 0;
        const OUT_OF_MEMORY: c_int = 4;
        const UNSUPPORTED: c_int = 5;
        let mut words = ptr::null();
        // SAFETY: without a device it tells what went wrong while making one. The words stay
        // until the next call on this thread.
        let (error, words) = unsafe {
            let error = (self.call.oidnGetDeviceError)(self.device, &raw mut words);
            let words = if words.is_null() {
                c""
            } else {
                CStr::from_ptr(words)
            };
            (error, words.to_string_lossy().into_owned())
        };
        match error {
            NONE => Ok(()),
            OUT_OF_MEMORY => Err(Error::OutOfMemory {
                what: "the picture without noise",
            }),
            UNSUPPORTED => Err(Error::Unsupported(words)),
            _ => Err(Error::Intel(words)),
        }
    }
}

impl Drop for Intel {
    fn drop(&mut self) {
        // SAFETY: nobody uses them any more. Nothing is allowed here.
        unsafe {
            (self.call.oidnReleaseFilter)(self.filter);
            (self.call.oidnReleaseDevice)(self.device);
        }
    }
}
