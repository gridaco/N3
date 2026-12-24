//! What several tests need.

use crate::stage::{Error, Stage};

/// Opens a scene that is written down in a test. Every scene has its own name.
pub fn try_to_open_text(name: &str, text: &str) -> Result<Stage, Error> {
    let path = std::env::temp_dir().join(format!("n3-hydra-{}-{name}.usda", std::process::id()));
    std::fs::write(&path, format!("#usda 1.0\n{text}")).unwrap();
    let stage = Stage::open(&path);
    std::fs::remove_file(&path).unwrap();
    stage
}

pub fn open_text(name: &str, text: &str) -> Stage {
    try_to_open_text(name, text).unwrap()
}
