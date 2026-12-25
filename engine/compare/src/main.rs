//! `n3-compare`: see `HELP`.

use std::path::PathBuf;
use std::process::ExitCode;

use lexopt::prelude::*;
use n3_compare::{
    Angle, Answer, Cycles, Error, Goals, How, Look, Note, OurError, Ours, Picture, Request,
    Verdict, View, compare, compare_with_known, watch,
};

const HELP: &str = "\
Compares our pictures of a USD scene with Cycles.

  n3-compare sheet SCENE [options]    Draw it with both, measure ours and lay out a sheet.
  n3-compare known SCENE --value 0.5  The same for a scene that must have one value everywhere.
  n3-compare draw SCENE [options]     Only draw with Cycles, and say where the picture is.
  n3-compare live SCENE --to FRAME    See what a window shows when everything in the scene
                                      moves to where it is at another frame.

What to draw. The scene decides what is not said:
  --camera PATH              USD path of the camera
  --size WIDTHxHEIGHT        in pixels
  --frame NUMBER             moment of an animated scene
  --front                    stand in front of a scene without a camera, not over its corner
  --samples NUMBER           paths of light through each pixel (256; for a window, those of
                             the finished pictures, 1024)
  --bounces NUMBER           how often light may change direction (16)
  --threads NUMBER           processor cores for Blender (2)

For a sheet, also that of a window:
  --out FOLDER               where sheet.png and numbers.json go (.cache/engine/sheets/SCENE)
  --reference-samples NUMBER for the Cycles picture to match (eight times --samples)

For a drawing:
  --seed NUMBER              other random numbers (0)
  --artist                   Blender's usual settings instead of exact ones
  --draft                    EEVEE, Blender's fast renderer, instead of Cycles

It ends with 0 when a sheet is content, with 1 when something is off or cannot be told, and
with 2 when it could not do what you asked for.
";

fn main() -> ExitCode {
    match run() {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::from(1),
        Err(why) => {
            eprintln!("{why}");
            ExitCode::from(2)
        }
    }
}

/// Whether the sheet is content, if there is one.
fn run() -> Result<bool, Box<dyn std::error::Error>> {
    let mut arguments = lexopt::Parser::from_env();
    let (mut command, mut scene) = (None, None);
    let mut request = Request::new(PathBuf::new());
    let (mut seed, mut look, mut threads) = (0, Look::Fair, 2);
    let (mut reference_samples, mut out) = (None, None);
    let (mut value, mut to, mut samples) = (None, None, None);
    while let Some(argument) = arguments.next()? {
        match argument {
            Long("camera") => request.camera = Some(arguments.value()?.string()?),
            Long("size") => request.size = Some(arguments.value()?.parse_with(size)?),
            Long("frame") => request.frame = Some(arguments.value()?.parse()?),
            Long("front") => request.angle = Angle::Front,
            Long("to") => to = Some(arguments.value()?.parse()?),
            Long("samples") => samples = Some(arguments.value()?.parse()?),
            Long("bounces") => request.bounces = arguments.value()?.parse()?,
            Long("threads") => threads = arguments.value()?.parse()?,
            Long("reference-samples") => reference_samples = Some(arguments.value()?.parse()?),
            Long("out") => out = Some(PathBuf::from(arguments.value()?)),
            Long("value") => value = Some(arguments.value()?.parse()?),
            Long("seed") => seed = arguments.value()?.parse()?,
            Long("artist") => look = Look::Artist,
            Long("draft") => look = Look::Draft,
            Long("help") | Short('h') => {
                print!("{HELP}");
                return Ok(true);
            }
            Value(word) if command.is_none() => command = Some(word.string()?),
            Value(path) if scene.is_none() => scene = Some(PathBuf::from(path)),
            other => return Err(other.unexpected().into()),
        }
    }
    let (Some(command), Some(scene)) = (command, scene) else {
        return Err("say what to do and with which scene; --help explains".into());
    };
    request.scene = scene;
    if command == "live" {
        request.size.get_or_insert([1920, 1080]);
        request.samples = 1024;
    }
    request.samples = samples.unwrap_or(request.samples);
    let mut cycles = Cycles::pinned()?;
    cycles.threads = threads;
    cycles.on_wait = |line| eprintln!("{line}");
    let view = cycles.open(&request)?;
    let out = out.unwrap_or_else(|| cycles.cache().join("sheets").join(&view.name));
    let mut leaves_out = Vec::new();
    let ours = |view: &View| -> Result<Picture, OurError> {
        let drawing = Ours::open()?.draw(view)?;
        eprintln!(
            "Ours: {} samples in {:.1} seconds.",
            view.samples, drawing.seconds
        );
        for Note { text, paths } in &drawing.leaves_out {
            eprintln!("Ours leaves out: {text} ({} of them)", paths.len());
        }
        leaves_out = drawing.leaves_out;
        Ok(drawing.picture)
    };
    let Answer {
        verdict,
        headline,
        reasons,
    } = match command.as_str() {
        "sheet" => {
            let many = reference_samples.unwrap_or(view.samples * 8);
            let mut comparison = compare(&cycles, &view, many, Goals::FINISHED, ours)?;
            comparison.numbers.ours_leaves_out = leaves_out;
            comparison.write(&out)?;
            comparison.answer()
        }
        "known" => {
            let value = value.ok_or("say what every pixel must be, like --value 0.5")?;
            let mut known = compare_with_known(&cycles, &view, value, Goals::FINISHED, ours)?;
            known.numbers.ours_leaves_out = leaves_out;
            known.write(&out)?;
            known.answer()
        }
        "live" => {
            let to = to.ok_or("say where everything goes, like --to 24")?;
            let mut last = view.clone();
            last.frame = to;
            last.samples = 64; // Blender's own choice for EEVEE
            let draft = cycles.draw(&last, How::new(Look::Draft, seed))?;
            let mut ours = Ours::open().map_err(Error::Ours)?;
            let live = watch(&mut ours, &view, to)?;
            live.write(&draft, &out)?;
            live.answer()
        }
        "draw" => {
            let drawing = cycles.draw(&view, How::new(look, seed))?;
            println!("{}", drawing.folder.display());
            return Ok(true);
        }
        other => return Err(format!("{other} is nothing this can do; --help explains").into()),
    };
    println!("{}", out.join("sheet.png").display());
    eprintln!("{headline}");
    for reason in reasons {
        eprintln!("{reason}");
    }
    Ok(verdict == Verdict::Good)
}

fn size(text: &str) -> Result<[u32; 2], String> {
    let parts = text.split_once('x');
    let parts = parts.and_then(|(w, h)| Some([w.parse().ok()?, h.parse().ok()?]));
    parts.ok_or_else(|| "write the size like 960x540".to_owned())
}
