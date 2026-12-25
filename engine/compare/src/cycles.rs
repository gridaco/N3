//! Draws USD scenes with the pinned Blender and keeps every picture it made.
//!
//! The Cycles scene itself is built by the Python package in `cycles/`, which runs
//! inside Blender. This side decides what to draw, whether that was drawn before, and
//! reads the result.

use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::atomic::{AtomicU32, Ordering};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::picture::Channels;
use crate::{Error, Picture};

/// The same version as in `get_blender.py`.
const VERSION: &str = "5.3.1";

/// What someone wants to see. The scene decides what is left open.
#[derive(Clone, Debug)]
pub struct Request {
    pub scene: PathBuf,
    /// The USD path of a camera.
    pub camera: Option<String>,
    pub size: Option<[u32; 2]>,
    /// A moment of an animated scene. Without one, its first.
    pub frame: Option<f64>,
    /// Where to look from when the scene has no camera.
    pub angle: Angle,
    pub samples: u32,
    pub bounces: u32,
}

/// Where a camera stands that is added to a scene without one. It always sees everything.
#[derive(Clone, Copy, Debug, Default, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Angle {
    /// From above, over one corner.
    #[default]
    Corner,
    /// Straight at it, for pictures and signs.
    Front,
}

impl Request {
    pub fn new(scene: impl Into<PathBuf>) -> Self {
        Self {
            scene: scene.into(),
            camera: None,
            size: None,
            frame: None,
            angle: Angle::default(),
            samples: 256,
            bounces: 16,
        }
    }
}

/// One view of a scene, with nothing left open. Every renderer gets the same one.
#[derive(Clone, Debug)]
pub struct View {
    /// What people call the scene: its file name without the ending.
    pub name: String,
    /// The USD file to draw. For a scene without a camera or a light this is a small
    /// file that adds them, so use this path and not the one that was asked for.
    pub scene: PathBuf,
    /// The USD path of the camera.
    pub camera: String,
    pub size: [u32; 2],
    pub frame: f64,
    /// Paths of light through each pixel.
    pub samples: u32,
    /// How often light may change direction on its way from a light to the camera,
    /// besides at the surface the camera sees.
    pub bounces: u32,
    files: Vec<Fingerprint>,
    missing: Vec<String>,
}

impl View {
    /// Fails when a file is no longer what it was when the view was opened.
    fn check_files(&self) -> Result<(), Error> {
        for file in &self.files {
            if file.sha256 != sha256(&file.path)? {
                return Err(Error::SceneChanged(file.path.clone()));
            }
        }
        Ok(())
    }
}

#[cfg(test)]
impl View {
    /// A view of nothing, for tests that make up the pictures.
    pub(crate) fn made_up(size: [u32; 2]) -> Self {
        Self {
            name: "made-up".into(),
            scene: PathBuf::new(),
            camera: "/Camera".into(),
            size,
            frame: 0.0,
            samples: 256,
            bounces: 16,
            files: Vec::new(),
            missing: Vec::new(),
        }
    }
}

/// A file that has a say in the picture, and what was in it.
#[derive(Clone, Debug, PartialEq, Serialize)]
struct Fingerprint {
    path: PathBuf,
    sha256: String,
}

/// Everything about a drawing that only Cycles needs to know.
#[derive(Clone, Copy, Debug)]
pub struct How {
    pub seed: u32,
    pub look: Look,
    pub filter: Filter,
    /// Whether the camera sees the lights themselves. In USD it does.
    pub lights_in_view: bool,
}

impl How {
    pub fn new(look: Look, seed: u32) -> Self {
        Self {
            seed,
            look,
            filter: Filter::BlackmanHarris,
            lights_in_view: look != Look::Draft,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Look {
    /// Without the shortcuts that bend the light.
    Fair,
    /// Blender's usual settings: noise removed, very bright light cut, few bounces.
    Artist,
    /// Not Cycles but EEVEE, Blender's fast renderer. It guesses light instead of
    /// following it, and it would count a light twice that the camera sees.
    Draft,
}

/// How the light around a pixel's middle is weighed.
#[derive(Clone, Copy, Debug, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Filter {
    /// 1.5 pixels wide. What Blender and our renderer use.
    BlackmanHarris,
    /// Exactly one pixel, all of it equally. What the pictures of others use.
    Box,
}

/// What Cycles drew, and what each pixel shows.
#[derive(Clone, Debug)]
pub struct Drawing {
    pub picture: Picture,
    /// For each pixel 0 for the background, or the position in `objects`, counted from 1.
    pub shown: Vec<u32>,
    /// Meters from the camera to what each pixel shows; infinite for the background.
    pub distance: Vec<f32>,
    pub objects: Vec<Object>,
    /// Where the drawing does not follow the scene.
    pub notes: Vec<Note>,
    /// Where the files are.
    pub folder: PathBuf,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Object {
    /// The USD path. For copies the instancer's path and an index, then the path inside.
    pub path: String,
    pub kind: Kind,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    /// No highlight at all.
    Matte,
    /// Anything with a highlight, also metal.
    Shiny,
    Glass,
    /// A light that the camera sees.
    Light,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Note {
    /// One plain sentence.
    pub text: String,
    /// The USD paths it is about.
    pub paths: Vec<String>,
}

/// The pinned Blender, and the folder that keeps its pictures.
pub struct Cycles {
    blender: PathBuf,
    python: PathBuf,
    scripts: PathBuf,
    cache: PathBuf,
    /// How many processor cores a drawing may use. They do not change the picture.
    pub threads: u32,
    /// Called with one line before something that can take minutes.
    pub on_wait: fn(&str),
}

impl Cycles {
    /// The Blender that `get_blender.py` fetched, and the cache next to it.
    pub fn pinned() -> Result<Self, Error> {
        let compare = Path::new(env!("CARGO_MANIFEST_DIR"));
        let cache = compare.join("../../.cache/engine");
        let app = cache.join(format!("blender-{VERSION}/Blender.app/Contents"));
        let app = app.canonicalize().map_err(|_| Error::NoBlender(VERSION))?;
        Ok(Self {
            blender: app.join("MacOS/Blender"),
            python: app.join("Resources/5.3/python/bin/python3.13"),
            scripts: compare.join("cycles"),
            cache: cache
                .canonicalize()
                .map_err(|why| Error::file(&cache, why))?,
            threads: 2,
            on_wait: |_| {},
        })
    }

    /// The folder for everything this tool makes. Git ignores it.
    pub fn cache(&self) -> &Path {
        &self.cache
    }

    /// Settles what the request leaves open and finds every file that has a say.
    pub fn open(&self, request: &Request) -> Result<View, Error> {
        #[derive(Serialize)]
        struct Question<'a> {
            scene: &'a Path,
            camera: &'a Option<String>,
            size: Option<[u32; 2]>,
            frame: Option<f64>,
            view: Angle,
            folder: PathBuf,
        }
        #[derive(Deserialize)]
        struct Answer {
            scene: PathBuf,
            camera: String,
            size: [u32; 2],
            frame: f64,
            files: Vec<PathBuf>,
            missing: Vec<String>,
        }
        let scene = request
            .scene
            .canonicalize()
            .map_err(|why| Error::file(&request.scene, why))?;
        let question = serde_json::to_string(&Question {
            scene: &scene,
            camera: &request.camera,
            size: request.size,
            frame: request.frame,
            view: request.angle,
            folder: self.cache.join("scenes"),
        })
        .expect("plain data can always be written");
        let mut command = quiet(&self.python);
        // -I and -B: nothing from the user's Python, and no files left between the sources.
        command
            .args(["-I", "-B"])
            .arg(self.scripts.join("inputs.py"));
        let output = run(command.arg(question))?;
        if !output.status.success() {
            return Err(Error::Scene(last_words(&output.stderr)));
        }
        let answer: Answer =
            serde_json::from_slice(&output.stdout).map_err(|why| Error::Scene(why.to_string()))?;
        Ok(View {
            name: stem(&scene),
            scene: answer.scene,
            camera: answer.camera,
            size: answer.size,
            frame: answer.frame,
            samples: request.samples,
            bounces: request.bounces,
            files: fingerprints(answer.files)?,
            missing: answer.missing,
        })
    }

    /// The picture Cycles makes of a view. One that was made before comes from the
    /// cache, unless a file of the scene, a setting, Blender or our scripts changed.
    pub fn draw(&self, view: &View, how: How) -> Result<Drawing, Error> {
        view.check_files()?;
        let request = self.request(view, how)?;
        let key = &hex(&Sha256::digest(&request))[..16];
        let folder = self.cache.join(format!("cycles/{}-{key}", view.name));
        if !folder.exists() {
            let (who, look) = match how.look {
                Look::Fair => ("Cycles", ""),
                Look::Artist => ("Cycles", ", Blender's usual settings"),
                Look::Draft => ("EEVEE", ""),
            };
            (self.on_wait)(&format!(
                "{who} draws {}: {} samples, seed {}{look} ...",
                view.name, view.samples, how.seed
            ));
            let unfinished = self.run_blender(&request, &folder)?;
            // Somebody may have edited a file after the check above and before Blender read
            // it. Then this is a picture of something else and must not get the name.
            let certain = view.check_files().and_then(|()| {
                let same = self.request(view, how)? == request;
                let changed = || Error::SceneChanged(self.scripts.clone());
                same.then_some(()).ok_or_else(changed)
            });
            if let Err(changed) = certain {
                fs::remove_dir_all(&unfinished).ok();
                return Err(changed);
            }
            keep(&unfinished, &folder)?;
        }
        Drawing::read(folder)
    }

    /// Everything that decides how the picture looks, as one text. Its hash is the
    /// picture's name in the cache, so whatever is not in here must not matter.
    fn request(&self, view: &View, how: How) -> Result<String, Error> {
        #[derive(Serialize)]
        struct Everything<'a> {
            scene: &'a Path,
            frame: f64,
            camera: &'a str,
            size: [u32; 2],
            samples: u32,
            seed: u32,
            look: Look,
            /// Blender's usual settings bring their own limit.
            bounces: Option<u32>,
            filter: Filter,
            lights_in_view: bool,
            blender: &'a str,
            files: &'a [Fingerprint],
            missing: &'a [String],
            scripts: Vec<Fingerprint>,
        }
        let listing = fs::read_dir(&self.scripts).map_err(|why| Error::file(&self.scripts, why))?;
        let scripts = listing
            .filter_map(|entry| Some(entry.ok()?.path()))
            // `inputs.py` settles the view, and the view is in the request.
            .filter(|path| {
                path.extension().is_some_and(|e| e == "py") && !path.ends_with("inputs.py")
            });
        let mut scripts = fingerprints(scripts.collect())?;
        for script in &mut scripts {
            // Only the name: the same scripts in another copy of the repository draw the same.
            script.path = script.path.file_name().unwrap_or_default().into();
        }
        let everything = Everything {
            scene: &view.scene,
            frame: view.frame,
            camera: &view.camera,
            size: view.size,
            samples: view.samples,
            seed: how.seed,
            look: how.look,
            bounces: (how.look == Look::Fair).then_some(view.bounces),
            filter: how.filter,
            lights_in_view: how.lights_in_view,
            blender: VERSION,
            files: &view.files,
            missing: &view.missing,
            scripts,
        };
        Ok(serde_json::to_string_pretty(&everything).expect("plain data can always be written"))
    }

    /// Draws into a folder of its own next to `folder` and returns where that is.
    fn run_blender(&self, request: &str, folder: &Path) -> Result<PathBuf, Error> {
        static STARTED: AtomicU32 = AtomicU32::new(0);
        let (process, start) = (std::process::id(), STARTED.fetch_add(1, Ordering::Relaxed));
        let unfinished = folder.with_extension(format!("unfinished-{process}-{start}"));
        let write = |name: &str, content: &[u8]| {
            let path = unfinished.join(name);
            fs::write(&path, content).map_err(|why| Error::file(&path, why))
        };
        fs::create_dir_all(&unfinished).map_err(|why| Error::file(&unfinished, why))?;
        write("request.json", request.as_bytes())?;
        let mut command = quiet(&self.blender);
        command
            .args(["-b", "--factory-startup", "--disable-autoexec"])
            .args(["-t", &self.threads.to_string()])
            .args(["--python-exit-code", "1", "-P"])
            .arg(self.scripts.join("draw.py"))
            .arg("--")
            .arg(unfinished.join("request.json"))
            .arg(&unfinished);
        let output = run(&mut command)?;
        let said = [output.stdout, output.stderr].concat();
        write("log.txt", &said)?;
        if !output.status.success() || !unfinished.join("picture.json").exists() {
            let failed = folder.with_extension("failed");
            fs::remove_dir_all(&failed).ok();
            fs::rename(&unfinished, &failed).map_err(|why| Error::file(&failed, why))?;
            return Err(Error::Drawing {
                why: last_words(&said),
                log: failed.join("log.txt"),
            });
        }
        Ok(unfinished)
    }
}

/// Gives a finished drawing its final name, so a folder with that name is always complete.
fn keep(unfinished: &Path, folder: &Path) -> Result<(), Error> {
    match fs::rename(unfinished, folder) {
        // Somebody else drew the same picture in the meantime.
        Err(_) if folder.exists() => {
            fs::remove_dir_all(unfinished).map_err(|why| Error::file(unfinished, why))
        }
        done => done.map_err(|why| Error::file(folder, why)),
    }
}

impl Drawing {
    fn read(folder: PathBuf) -> Result<Self, Error> {
        #[derive(Deserialize)]
        struct Facts {
            blender: String,
            objects: Vec<Object>,
            notes: Vec<Note>,
        }
        let path = folder.join("picture.json");
        let text = fs::read(&path).map_err(|why| Error::file(&path, why))?;
        let facts: Facts = serde_json::from_slice(&text).map_err(|why| Error::file(&path, why))?;
        if facts.blender != VERSION {
            let found = facts.blender;
            return Err(Error::file(
                &path,
                format!("Blender {found} drew it, not {VERSION}"),
            ));
        }
        let channels = Channels::read(&folder.join("picture.exr"))?;
        Ok(Self {
            picture: channels.picture()?,
            shown: channels.numbers("object")?,
            distance: channels.lengths("distance")?.collect(),
            objects: facts.objects,
            notes: facts.notes,
            folder,
        })
    }
}

/// A program that sees nothing of the caller's settings, so they cannot change a picture.
fn quiet(program: &Path) -> Command {
    let mut command = Command::new(program);
    command.env_clear();
    for name in ["HOME", "TMPDIR"] {
        if let Some(value) = std::env::var_os(name) {
            command.env(name, value);
        }
    }
    command
}

fn run(command: &mut Command) -> Result<Output, Error> {
    let program = PathBuf::from(command.get_program());
    command.output().map_err(|why| Error::file(&program, why))
}

/// What went wrong, from everything a program said: its last line about an error.
fn last_words(said: &[u8]) -> String {
    let said = String::from_utf8_lossy(said);
    let mut lines = said.lines().map(str::trim).rev();
    // Blender ends with a line that only says that a script failed.
    let found = lines.find(|line| line.contains("Error") && !line.contains("script failed"));
    let line = found.unwrap_or("it does not say why");
    // USD writes: Error in 'place in its source' ... : 'what happened'
    match line.rsplit_once(" : ") {
        Some((_, what)) if line.starts_with("Error in ") => what.trim_matches('\'').to_owned(),
        _ => line.to_owned(),
    }
}

fn stem(path: &Path) -> String {
    let stem = path.file_stem().unwrap_or_default();
    stem.to_string_lossy().into_owned()
}

fn fingerprints(mut paths: Vec<PathBuf>) -> Result<Vec<Fingerprint>, Error> {
    paths.sort();
    let fingerprint = |path: PathBuf| {
        let sha256 = sha256(&path)?;
        Ok(Fingerprint { path, sha256 })
    };
    paths.into_iter().map(fingerprint).collect()
}

fn sha256(path: &Path) -> Result<String, Error> {
    let mut hash = Sha256::new();
    let mut file = fs::File::open(path).map_err(|why| Error::file(path, why))?;
    let mut block = vec![0; 1 << 20];
    loop {
        let filled = file
            .read(&mut block)
            .map_err(|why| Error::file(path, why))?;
        if filled == 0 {
            return Ok(hex(&hash.finalize()));
        }
        hash.update(&block[..filled]);
    }
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn both_sides_name_the_same_blender() {
        let script = include_str!("../get_blender.py");
        assert!(script.contains(&format!("VERSION = \"{VERSION}\"")));
    }

    /// A picture is kept under the hash of its request.
    #[test]
    fn whatever_changes_a_picture_changes_its_request() {
        let cycles = Cycles {
            blender: PathBuf::new(),
            python: PathBuf::new(),
            scripts: Path::new(env!("CARGO_MANIFEST_DIR")).join("cycles"),
            cache: PathBuf::new(),
            threads: 1,
            on_wait: |_| {},
        };
        let mut view = View::made_up([64, 48]);
        view.files = vec![Fingerprint {
            path: "/scene.usda".into(),
            sha256: "as it was".into(),
        }];
        let how = How::new(Look::Fair, 0);
        let request = |view: &View, how| cycles.request(view, how).unwrap();
        let first = request(&view, how);
        assert_eq!(request(&view, how), first);
        let changes: [fn(&mut View, &mut How); 12] = [
            |view, _| view.files[0].sha256 = "as it is now".into(),
            |view, _| view.files.clear(),
            |view, _| view.missing.push("/picture.png".into()),
            |view, _| view.frame = 2.0,
            |view, _| view.camera = "/Other".into(),
            |view, _| view.size = [48, 64],
            |view, _| view.samples += 1,
            |view, _| view.bounces += 1,
            |_, how| how.seed += 1,
            |_, how| how.look = Look::Artist,
            |_, how| how.filter = Filter::Box,
            |_, how| how.lights_in_view = false,
        ];
        for (i, change) in changes.iter().enumerate() {
            let (mut view, mut how) = (view.clone(), how);
            change(&mut view, &mut how);
            assert_ne!(request(&view, how), first, "change {i}");
        }
    }

    #[test]
    fn the_last_words_say_what_went_wrong() {
        let blender = b"Traceback:\nValueError: no such camera\nError: script failed, file: 'x'\n";
        assert_eq!(last_words(blender), "ValueError: no such camera");
        let usd = b"\tError in 'Open' at line 3 in file x.cpp : 'Failed to open layer @a.usd@'\n";
        assert_eq!(last_words(usd), "Failed to open layer @a.usd@");
        assert_eq!(last_words(b""), "it does not say why");
    }
}
