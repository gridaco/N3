//! The viewer runs both from Cargo and from a Mac app that can move or be renamed.

use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use n3_live::CleanPicture;

static CONTENTS: OnceLock<PathBuf> = OnceLock::new();
pub const SCENES: [(&str, &str); 2] = [
    ("Artwork", "artwork.usda"),
    ("Room Moving", "room-moves.usda"),
];

/// Decide by location. Even if a file is missing, a broken app must not use the build tree.
fn contents(executable: &Path) -> Option<&Path> {
    let folder = executable.parent()?;
    let contents = folder.parent()?;
    (folder.ends_with("MacOS") && contents.ends_with("Contents")).then_some(contents)
}

pub fn locate() -> std::io::Result<()> {
    let executable = std::env::current_exe()?;
    if let Some(folder) = contents(&executable) {
        CONTENTS.set(folder.to_owned()).expect("only at startup");
    }
    Ok(())
}

pub fn intel() -> PathBuf {
    CONTENTS
        .get()
        .map_or_else(CleanPicture::intel, |folder| folder.join("Frameworks/oidn"))
}

pub fn samples() -> Option<PathBuf> {
    CONTENTS.get().map(|folder| folder.join("Resources/Scenes"))
}

pub fn initial(file: Option<PathBuf>, folder: Option<PathBuf>) -> Option<PathBuf> {
    file.or_else(|| folder.map(|folder| folder.join(SCENES[0].1)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_an_app_opened_without_a_file_starts_with_artwork() {
        let app = Path::new("/Somewhere Else/My Viewer.app/Contents");
        assert_eq!(contents(&app.join("MacOS/n3-viewer")), Some(app));
        assert_eq!(contents(Path::new("/target/release/n3-viewer")), None);
        let folder = app.join("Resources/Scenes");
        assert_eq!(initial(None, None), None);
        assert_eq!(
            initial(None, Some(folder.clone())),
            Some(folder.join("artwork.usda"))
        );
        let own = PathBuf::from("my own.usda");
        assert_eq!(initial(Some(own.clone()), Some(folder)), Some(own));
    }
}
