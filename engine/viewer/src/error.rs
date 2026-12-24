/// Why something did not work, in words for the person at the window.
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
}
