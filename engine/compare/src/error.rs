use std::path::{Path, PathBuf};

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("Blender {0} is not here yet; run `python3 engine/compare/get_blender.py`")]
    NoBlender(&'static str),
    #[error("cannot use {path}: {why}")]
    File { path: PathBuf, why: String },
    #[error("the scene cannot be opened: {0}")]
    Scene(String),
    #[error("{0} changed while it was being compared; start again")]
    SceneChanged(PathBuf),
    #[error("Cycles could not draw the scene: {why} (everything it said is in {log})")]
    Drawing { why: String, log: PathBuf },
    #[error("a picture of {size:?} pixels needs {wanted} of them, not {found}")]
    PixelCount {
        size: [u32; 2],
        wanted: usize,
        found: usize,
    },
    #[error("the pixel at column {column}, row {row} is not a number")]
    NotANumber { column: usize, row: usize },
    #[error("our picture is {ours:?} pixels large, but {asked:?} were asked for")]
    Size { ours: [u32; 2], asked: [u32; 2] },
    #[error("our picture could not be made: {0}")]
    Ours(Box<dyn std::error::Error + Send + Sync>),
}

impl Error {
    pub(crate) fn file(path: &Path, why: impl ToString) -> Self {
        Self::File {
            path: path.to_owned(),
            why: why.to_string(),
        }
    }
}
