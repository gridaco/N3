//! Shows a USD scene in a window, drawn by the N3 renderer, or makes a film of it.

mod app;
mod arguments;
mod bundle;
mod canvas;
mod card;
mod error;
mod film;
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

use std::process::ExitCode;
use std::time::Instant;

use arguments::{HELP, Wish};
use error::Error;
use film::News;

fn main() -> ExitCode {
    let wish = match arguments::read(lexopt::Parser::from_env()) {
        Ok(wish) => wish,
        Err(error) => {
            eprintln!("{error}\n\n{HELP}");
            return ExitCode::from(2);
        }
    };
    if let Err(error) = bundle::locate() {
        eprintln!("cannot locate the viewer: {error}");
        return ExitCode::FAILURE;
    }
    // The main thread works along instead of only waiting for the others.
    let threads = rayon::ThreadPoolBuilder::new().use_current_thread();
    threads.build_global().expect("nobody has made any yet");
    let done = match wish {
        Wish::Help => {
            print!("{HELP}");
            Ok(())
        }
        Wish::Version => {
            println!("N3 {}", env!("CARGO_PKG_VERSION"));
            Ok(())
        }
        Wish::Window(scene) => window::run(bundle::initial(scene, bundle::samples())),
        Wish::Film(order) => {
            let mut start = Instant::now();
            let mut tell = |news| {
                // How long the looks took says nothing about the pictures.
                if let News::Exposure(_) = news {
                    start = Instant::now();
                }
                tell(news, start);
            };
            film::make(&order, &mut tell).inspect(|()| println!("{}", order.film.display()))
        }
    };
    match done {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("{error}");
            ExitCode::FAILURE
        }
    }
}

/// Says how far a film is. Its first picture was begun at `start`.
fn tell(news: News, start: Instant) {
    match news {
        News::OwnLight => eprintln!("There is no light to show, so the film has a plain one."),
        News::Looks => eprintln!("First a quick look at all of it, to know how bright it is."),
        News::Exposure(stops) => {
            eprintln!("It gets {stops:.1} stops of exposure. `--exposure` sets another.")
        }
        News::Missing(reason) => eprintln!("Not shown: {} ({})", reason.what, reason.place()),
        News::Done(count, all) => {
            let seconds = start.elapsed().as_secs_f64() / f64::from(count) * f64::from(all - count);
            let to_go = match (seconds / 60.0).ceil() {
                0.0 => String::new(),
                1.0 => ", less than a minute to go".to_owned(),
                minutes => format!(", about {minutes} minutes to go"),
            };
            eprintln!("{count} of {all} pictures{to_go}");
        }
    }
}
