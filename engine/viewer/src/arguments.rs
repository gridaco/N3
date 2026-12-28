//! What somebody wrote on the command line.

use std::path::PathBuf;

use glam::{UVec2, uvec2};
use lexopt::prelude::*;
use n3_render::Picture;

use crate::film::Order;

pub const HELP: &str = "\
Shows a USD scene in a window, or makes a film of it.

  n3-viewer --version                      Print the viewer version.
  n3-viewer [SCENE]                        The app opens Artwork by default. The source viewer
                                           starts empty. Drop a file or open one there.
  n3-viewer film SCENE [FILM] [options]    FILM ends in `.mp4`, for which this needs `ffmpeg`, or
                                           it is an empty folder, which gets numbered pictures.
                                           Without a name it is a video called like the scene. An
                                           older one with that name is replaced at the end.

For a film. The scene decides what is not said:
  --camera PATH          USD path of the camera. A scene without one is seen as a whole
  --size WIDTHxHEIGHT    in pixels (1920x1080)
  --from FRAME           the first frame
  --to FRAME             the last one
  --fps NUMBER           pictures a second
  --shutter PART         how much of the time between two pictures the shutter is open, from 0,
                         where everything is sharp, to 1 (0.5)
  --samples NUMBER       paths of light through each pixel (64). Each has a moment of its own, so
                         something thin and very fast needs more, or it shows that many times
  --exposure STOPS       how much brighter, as in the window (what suits its bright pictures, unless
                         the camera has its own)
";

/// How many paths of light are enough for a film, because the noise is taken out.
const SAMPLES: u32 = 64;

#[derive(Debug, PartialEq)]
pub enum Wish {
    Help,
    Version,
    Window(Option<PathBuf>),
    Film(Order),
}

pub fn read(mut arguments: lexopt::Parser) -> Result<Wish, lexopt::Error> {
    let mut scene = None;
    while let Some(argument) = arguments.next()? {
        match argument {
            Short('h') | Long("help") => return Ok(Wish::Help),
            Short('V') | Long("version") => return Ok(Wish::Version),
            Value(word) if scene.is_none() && word == "film" => return film(arguments),
            Value(path) if scene.is_none() => scene = Some(PathBuf::from(path)),
            _ => return Err(argument.unexpected()),
        }
    }
    Ok(Wish::Window(scene))
}

fn film(mut arguments: lexopt::Parser) -> Result<Wish, lexopt::Error> {
    let (mut scene, mut film) = (None, None);
    let mut order = Order {
        scene: PathBuf::new(),
        film: PathBuf::new(),
        camera: None,
        size: None,
        first_frame: None,
        last_frame: None,
        pictures_a_second: None,
        shutter: None,
        samples: SAMPLES,
        exposure: None,
    };
    while let Some(argument) = arguments.next()? {
        match argument {
            Short('h') | Long("help") => return Ok(Wish::Help),
            Long("camera") => order.camera = Some(arguments.value()?.string()?),
            Long("size") => order.size = Some(arguments.value()?.parse_with(size)?),
            Long("from") => order.first_frame = Some(arguments.value()?.parse_with(number)?),
            Long("to") => order.last_frame = Some(arguments.value()?.parse_with(number)?),
            Long("fps") => order.pictures_a_second = Some(arguments.value()?.parse_with(speed)?),
            Long("shutter") => order.shutter = Some(arguments.value()?.parse_with(part)?),
            Long("samples") => order.samples = arguments.value()?.parse_with(samples)?,
            Long("exposure") => {
                order.exposure = Some(arguments.value()?.parse_with(number)? as f32)
            }
            Value(path) if scene.is_none() => scene = Some(PathBuf::from(path)),
            Value(path) if film.is_none() => film = Some(PathBuf::from(path)),
            _ => return Err(argument.unexpected()),
        }
    }
    order.scene = scene.ok_or("a film needs a scene")?;
    order.film = film.unwrap_or_else(|| {
        let name = order.scene.file_name().unwrap_or(order.scene.as_os_str());
        PathBuf::from(name).with_extension("mp4")
    });
    Ok(Wish::Film(order))
}

fn size(text: &str) -> Result<UVec2, &'static str> {
    let sides = text.split_once('x');
    let sides = sides.and_then(|(x, y)| Some(uvec2(x.parse().ok()?, y.parse().ok()?)));
    sides
        .filter(|size| size.min_element() > 0)
        .ok_or("it should look like 1920x1080")
}

fn number(text: &str) -> Result<f64, &'static str> {
    let number = text.parse().ok();
    number
        .filter(|number: &f64| number.is_finite())
        .ok_or("it should be a number")
}

fn speed(text: &str) -> Result<f64, &'static str> {
    let speed = number(text).ok().filter(|speed| *speed > 0.0);
    speed.ok_or("it should be a number above zero")
}

fn part(text: &str) -> Result<f64, &'static str> {
    let part = number(text).ok().filter(|part| (0.0..=1.0).contains(part));
    part.ok_or("it should be a number from 0 to 1")
}

fn samples(text: &str) -> Result<u32, String> {
    let some = 1..=Picture::MOST_SAMPLES;
    let count = text.parse().ok().filter(|count| some.contains(count));
    count.ok_or_else(|| format!("it should be a whole number from 1 to {}", some.end()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wish(words: &[&str]) -> Result<Wish, String> {
        let program = std::iter::once(&"n3-viewer").chain(words);
        read(lexopt::Parser::from_iter(program)).map_err(|error| error.to_string())
    }

    #[test]
    fn a_window_needs_no_scene() {
        assert_eq!(wish(&[]), Ok(Wish::Window(None)));
        let scene = PathBuf::from("room.usda");
        assert_eq!(wish(&["room.usda"]), Ok(Wish::Window(Some(scene))));
        assert!(wish(&["room.usda", "film"]).is_err());
        assert_eq!(wish(&["--help"]), Ok(Wish::Help));
        assert_eq!(wish(&["--version"]), Ok(Wish::Version));
        assert_eq!(wish(&["-V"]), Ok(Wish::Version));
        assert_eq!(wish(&["film", "a.usda", "-h"]), Ok(Wish::Help));
    }

    #[test]
    fn a_film_leaves_open_what_nobody_says() {
        let Ok(Wish::Film(order)) = wish(&["film", "scenes/bird.usdz"]) else {
            panic!("a scene is enough");
        };
        assert_eq!(order.scene, PathBuf::from("scenes/bird.usdz"));
        // Not beside the scene, but where the person is.
        assert_eq!(order.film, PathBuf::from("bird.mp4"));
        assert_eq!((order.size, order.shutter, order.samples), (None, None, 64));

        let all = "film bird.usda pictures --camera /Near --size 640x480 --from -3 --to 9.5 \
                   --fps 25 --shutter 1 --samples 8 --exposure -0.5";
        let words: Vec<_> = all.split_whitespace().collect();
        let right = Order {
            scene: "bird.usda".into(),
            film: "pictures".into(),
            camera: Some("/Near".into()),
            size: Some(uvec2(640, 480)),
            first_frame: Some(-3.0),
            last_frame: Some(9.5),
            pictures_a_second: Some(25.0),
            shutter: Some(1.0),
            samples: 8,
            exposure: Some(-0.5),
        };
        assert_eq!(wish(&words), Ok(Wish::Film(right)));
    }

    #[test]
    fn what_makes_no_sense_is_refused() {
        for wrong in [
            "",
            "a.usda b.mp4 c.mp4",
            "a.usda --size 1920",
            "a.usda --size 0x10",
            "a.usda --fps 0",
            "a.usda --fps inf",
            "a.usda --shutter 1.5",
            "a.usda --samples 0",
            "a.usda --samples 65536",
            "a.usda --from soon",
            "a.usda --loud",
        ] {
            let words: Vec<_> = std::iter::once("film")
                .chain(wrong.split_whitespace())
                .collect();
            assert!(wish(&words).is_err(), "{wrong}");
        }
    }
}
