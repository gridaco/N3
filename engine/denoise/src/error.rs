use std::path::PathBuf;

/// Why the noise is still there.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// Nobody has fetched Intel's library, or it is somewhere else.
    #[error("there is no Open Image Denoise in {0}; run `python3 engine/denoise/get_intel.py`")]
    Missing(PathBuf),
    /// This Mac, or its macOS, cannot do it. Asking again does not help.
    #[error("this computer cannot do it: {0}")]
    Unsupported(String),
    #[error("a picture cannot have {} by {} pixels", .0[0], .0[1])]
    Size([u32; 2]),
    #[error("{} by {} pixels cannot become {} by {}", .from[0], .from[1], .to[0], .to[1])]
    Enlargement { from: [u32; 2], to: [u32; 2] },
    /// One picture at a time.
    #[error("the picture before this one is not finished yet")]
    Busy,
    /// The picture does not fit into the graphics card's memory.
    #[error("the graphics card has no room for {what}")]
    OutOfMemory { what: &'static str },
    /// The graphics card dropped work it had accepted, for example because it was
    /// restarted. Start again.
    #[error("the graphics card lost work it had accepted")]
    LostWork,
    /// The caller has left out some pixels, for example because its own picture was not finished
    /// yet. Start again when it is.
    #[error("the picture was not painted everywhere")]
    NotPainted,
    /// The caller closed the device, or the card failed for good. Open another one and
    /// everything of ours again.
    #[error("the graphics device is gone")]
    DeviceLost,
    /// The device refused something: the caller's painting or ours has a mistake.
    #[error("the graphics device refused: {0}")]
    Device(String),
    /// Intel's library is broken, or we use it wrongly.
    #[error("Open Image Denoise refused: {0}")]
    Intel(String),
}
