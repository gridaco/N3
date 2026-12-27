//! Shows a USD scene in a window, drawn by the N3 renderer.

mod app;
mod canvas;
mod error;
mod grab;
mod hands;
mod interface;
mod moves;
mod panel;
mod player;
#[cfg(test)]
mod testing;
mod theme;
mod view;
mod window;
mod world;

use std::path::PathBuf;
use std::process::ExitCode;

use lexopt::Arg;

use error::Error;

const HELP: &str = "\
Shows a USD scene in a window.

Usage: n3-viewer [SCENE]

Without a scene the window is empty. Drop a file on it, or open one there.
";

fn main() -> ExitCode {
    let scene = match arguments() {
        Ok(Some(scene)) => scene,
        Ok(None) => {
            print!("{HELP}");
            return ExitCode::SUCCESS;
        }
        Err(error) => {
            eprintln!("{error}\n\n{HELP}");
            return ExitCode::from(2);
        }
    };
    // The main thread works along instead of only waiting for the others.
    let threads = rayon::ThreadPoolBuilder::new().use_current_thread();
    threads.build_global().expect("nobody has made any yet");
    match window::run(scene) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("{error}");
            ExitCode::FAILURE
        }
    }
}

/// The scene to open first. `None` when somebody asks for help.
fn arguments() -> Result<Option<Option<PathBuf>>, lexopt::Error> {
    let mut scene = None;
    let mut arguments = lexopt::Parser::from_env();
    while let Some(argument) = arguments.next()? {
        match argument {
            Arg::Short('h') | Arg::Long("help") => return Ok(None),
            Arg::Value(path) if scene.is_none() => scene = Some(PathBuf::from(path)),
            _ => return Err(argument.unexpected()),
        }
    }
    Ok(Some(scene))
}
