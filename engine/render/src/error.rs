/// Why the renderer could not do what was asked.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error(transparent)]
    Scene(#[from] SceneError),
    /// The scene or the picture does not fit into the graphics card's memory.
    #[error("the graphics card has no room for {what}")]
    OutOfMemory { what: &'static str },
    /// The graphics card dropped work it had accepted. The picture is not finished, and
    /// what it shows cannot be trusted.
    #[error("the graphics card lost work it had accepted")]
    LostWork,
    /// The device cannot run the renderer, or the renderer has a mistake.
    #[error("the graphics device refused: {0}")]
    Device(String),
}

/// Why a change to the scene was refused.
#[derive(Debug, Clone, PartialEq, thiserror::Error)]
pub enum SceneError {
    #[error("the shape has no triangles")]
    Empty,
    #[error("triangle {triangle} names a point the shape does not have")]
    NoSuchPoint { triangle: usize },
    #[error("the shape has {expected} places for {what}, but {found} were given")]
    WrongCount {
        what: &'static str,
        expected: usize,
        found: usize,
    },
    #[error("{what} contain a value that is not a number")]
    NotANumber { what: &'static str },
    #[error("the transform squeezes the object flat, or is not finite")]
    Flattened,
    #[error("the light's sides do not stand at a right angle, or have no length")]
    NotARectangle,
    #[error("{what} has to be {allowed}")]
    OutOfRange {
        what: &'static str,
        allowed: &'static str,
    },
    #[error("the scene has no such {0}, or not any more")]
    Unknown(&'static str),
    #[error("objects still use the {0}")]
    InUse(&'static str),
}
