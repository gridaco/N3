use std::fmt::Display;
use std::path::{Path, PathBuf};

use glam::UVec2;

/// Why something did not work, in words for the person at the window or the one who wants a film.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error(transparent)]
    Read(#[from] n3_hydra::Error),
    #[error(transparent)]
    Draw(#[from] n3_render::Error),
    #[error("cannot open a window: {0}")]
    Window(String),
    #[error("this computer has no graphics card the renderer can use: {0}")]
    NoCard(String),
    #[error("the noise cannot be taken out: {0}")]
    Noise(#[from] n3_live::NoiseError),
    #[error("there is no camera `{path}` in the file; it has {}", list(others))]
    NoCamera { path: String, others: Vec<String> },
    #[error("the camera `{camera}` has no picture at frame {frame}")]
    NoPicture { camera: String, frame: f64 },
    #[error("there is nothing to see in the file")]
    NothingToSee,
    #[error("the file does not say that anything moves; --from and --to say which frames to show")]
    NothingMoves,
    #[error("from frame {first} to {last} would be {count} pictures")]
    Times { first: f64, last: f64, count: f64 },
    #[error("a video needs an even number of pixels, not {} by {}", .0.x, .0.y)]
    OddSize(UVec2),
    #[error("`{}` should end in `.mp4`, or in nothing: then it is a folder for numbered pictures", .0.display())]
    Ending(PathBuf),
    #[error("there is already something in the folder `{}`", .0.display())]
    NotEmpty(PathBuf),
    #[error("cannot write `{}`: {why}", path.display())]
    File { path: PathBuf, why: String },
    #[error(
        "the film is finished, but it cannot be called `{}`: {why}. It is in `{}`",
        film.display(),
        is_called.display()
    )]
    Name {
        film: PathBuf,
        is_called: PathBuf,
        why: String,
    },
    #[error("{why}. What there is of the film is in `{}`", is_called.display())]
    Unfinished { why: Box<Error>, is_called: PathBuf },
    #[error(
        "cannot make `{}`: a video needs the program `ffmpeg`, and that does not start: {why}. \
         `brew install ffmpeg` gets it. Without it, name a folder, for numbered pictures",
        film.display()
    )]
    NoVideo { film: PathBuf, why: String },
    #[error("`ffmpeg` has given up")]
    Video,
}

impl Error {
    pub fn file(path: &Path, why: impl Display) -> Self {
        Self::File {
            path: path.to_owned(),
            why: why.to_string(),
        }
    }
}

fn list(names: &[String]) -> String {
    match names {
        [] => "none".to_owned(),
        names => names.join(", "),
    }
}
