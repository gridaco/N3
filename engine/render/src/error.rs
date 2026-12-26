use std::borrow::Cow;

/// Why the renderer could not do what was asked.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum Error {
    #[error(transparent)]
    Scene(#[from] SceneError),
    #[error("a picture needs at least one pixel")]
    NoPixels,
    #[error("the camera is squeezed flat, or has a number that is not finite or too large")]
    NoCamera,
    /// The scene or the picture does not fit into the graphics card's memory, or is
    /// larger than what the device was opened for.
    #[error("the graphics card has no room for {what}")]
    OutOfMemory { what: &'static str },
    /// Some pixels of the picture still wait for their first sample, so there is nothing to
    /// read yet. Go on drawing, and ask again.
    #[error("the picture is not drawn yet")]
    NotDrawnYet,
    /// The graphics card dropped work it had accepted, for example because it was
    /// restarted. Ask again: nothing is missing in the scene, and the picture starts over.
    #[error("the graphics card lost work it had accepted")]
    LostWork,
    /// The caller closed the device, or the card failed for good. Open another one and
    /// make everything again.
    #[error("the graphics device is gone")]
    DeviceLost,
    /// The device cannot run the renderer, or something that it has to work with is not as it should
    /// be: a texture of the caller that somebody has destroyed, or a mistake of the renderer.
    #[error("the graphics device refused: {0}")]
    Device(String),
    /// Scenes and pictures belong to the renderer that made them.
    #[error("the scene or the picture is from another renderer")]
    OtherRenderer,
}

/// Why a change to the scene was refused.
#[derive(Debug, Clone, PartialEq, thiserror::Error)]
#[non_exhaustive]
pub enum SceneError {
    #[error("the shape has no triangles")]
    Empty,
    #[error("triangle {triangle} names a point the shape does not have")]
    NoSuchPoint { triangle: usize },
    #[error("the shape has {expected} places for {what}, but {found} were given")]
    WrongCount {
        what: Cow<'static, str>,
        expected: usize,
        found: usize,
    },
    #[error("{what} contain a number that is not finite or too large")]
    NotFinite { what: Cow<'static, str> },
    #[error(
        "the transform squeezes the object flat, or has a number that is not finite or too large"
    )]
    Flattened,
    #[error("the light's sides do not stand at a right angle, or have no length")]
    NotARectangle,
    #[error("{what} has to be {allowed}")]
    OutOfRange {
        what: &'static str,
        allowed: &'static str,
    },
    #[error("a step of the network uses one that comes later, or one that is not there")]
    NoSuchStep,
    #[error("the network has too many steps, or needs too many results at a time")]
    NetworkTooLarge,
    #[error("shaders cannot read textures of the format {0:?} as fractions")]
    Format(wgpu::TextureFormat),
    #[error("a texture of this size and format has {expected} bytes, but {found} were given")]
    WrongSize { expected: u64, found: u64 },
    #[error("the scene cannot use this texture: {0}")]
    WrongTexture(&'static str),
    #[error("a scene has room for {0}")]
    TooMany(&'static str),
    #[error("the scene has no such {0}, or not any more")]
    Unknown(&'static str),
    #[error("something in the scene still uses the {0}")]
    InUse(&'static str),
}
