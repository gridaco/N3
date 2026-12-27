//! Where the pictures of a film go: into a video, or as files into a folder.

use std::ffi::OsString;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};

use glam::UVec2;
use image::{ImageBuffer, RgbImage};

use crate::Error;

#[derive(Debug)]
pub enum Reel {
    Video(Video),
    Folder(Folder),
}

/// The program `ffmpeg` writes it.
#[derive(Debug)]
pub struct Video {
    ffmpeg: Child,
    /// It gets its name when it is whole. An older film stays until then. Whoever stops the program
    /// finds this one beside it.
    unfinished: PathBuf,
    film: PathBuf,
    has_pictures: bool,
}

#[derive(Debug)]
pub struct Folder {
    path: PathBuf,
    size: UVec2,
    /// How many pictures are in it.
    count: u32,
}

impl Reel {
    /// `film` ends in `.mp4`, or it is a folder that is empty or not there yet.
    pub fn open(film: &Path, size: UVec2, pictures_a_second: f64) -> Result<Self, Error> {
        let ending = film.extension().map(|ending| ending.to_string_lossy());
        match ending.as_deref() {
            Some("mp4") => Video::open(film, size, pictures_a_second).map(Self::Video),
            // Whoever writes this wants another kind of video, and not a folder with such a name.
            Some(ending) if is_a_kind_of_file(ending) => Err(Error::Ending(film.to_owned())),
            _ => Folder::open(film, size).map(Self::Folder),
        }
    }

    /// Four bytes for every pixel, of which the last one says nothing.
    pub fn add(&mut self, picture: &[u8]) -> Result<(), Error> {
        match self {
            Self::Video(video) => video.add(picture),
            Self::Folder(folder) => folder.add(picture),
        }
    }

    pub fn finish(self) -> Result<(), Error> {
        match self {
            Self::Video(video) => video.finish(),
            Self::Folder(_) => Ok(()),
        }
    }

    /// There will be no more pictures, for this reason. It can have taken hours to make those that
    /// there are, so they stay.
    pub fn stop(self, why: Error) -> Error {
        match self {
            Self::Video(video) => video.stop(why),
            Self::Folder(_) => why,
        }
    }
}

/// The names of folders can have dots as well, as in `take 1.5`.
fn is_a_kind_of_file(ending: &str) -> bool {
    ending.chars().all(char::is_alphanumeric) && ending.chars().any(char::is_alphabetic)
}

impl Folder {
    fn open(path: &Path, size: UVec2) -> Result<Self, Error> {
        let failed = |why| Error::file(path, why);
        std::fs::create_dir_all(path).map_err(failed)?;
        // Otherwise the end of an older and longer film would become the end of this one.
        for entry in path.read_dir().map_err(failed)? {
            let name = entry.map_err(failed)?.file_name();
            // The Finder leaves its hidden notes in every folder that somebody looks at.
            if !name.as_encoded_bytes().starts_with(b".") {
                return Err(Error::NotEmpty(path.to_owned()));
            }
        }
        Ok(Self {
            path: path.to_owned(),
            size,
            count: 0,
        })
    }

    fn add(&mut self, picture: &[u8]) -> Result<(), Error> {
        self.count += 1;
        let path = self.path.join(format!("{:04}.png", self.count));
        let pixels = picture.as_chunks::<4>().0.iter();
        let colors = pixels.flat_map(|[red, green, blue, _]| [*red, *green, *blue]);
        let picture: Option<RgbImage> =
            ImageBuffer::from_raw(self.size.x, self.size.y, colors.collect());
        let picture = picture.expect("three for each pixel");
        let saved = picture.save(&path);
        saved.map_err(|why| Error::file(&path, why))
    }
}

impl Video {
    fn open(film: &Path, size: UVec2, pictures_a_second: f64) -> Result<Self, Error> {
        // Videos keep the color of four pixels together.
        if size % 2 != UVec2::ZERO {
            return Err(Error::OddSize(size));
        }
        let unfinished = film.with_extension("unfinished.mp4");
        // A folder that is not there, or one that nobody may write to, is found before `ffmpeg`
        // has to say it.
        std::fs::File::create(&unfinished).map_err(|why| Error::file(film, why))?;
        // Without the first word, it would take `12:30.mp4` for an address.
        let mut output = OsString::from("file:");
        output.push(&unfinished);
        let ffmpeg = Command::new("ffmpeg")
            .args(["-hide_banner", "-loglevel", "error", "-y"])
            .args(["-f", "rawvideo", "-pix_fmt", "rgb0"])
            .args(["-s", &format!("{}x{}", size.x, size.y)])
            .args(["-r", &pictures_a_second.to_string(), "-i", "-"])
            // So little is lost that nobody sees it.
            .args(["-c:v", "libx264", "-preset", "slow", "-crf", "14"])
            // Every program can play this. The last line says what the colors are, and otherwise some
            // programs guess and show them too pale. As options for the video, `ffmpeg` ignores it.
            .args([
                "-vf",
                "scale=out_color_matrix=bt709:out_range=tv,format=yuv420p,\
                 setparams=range=tv:colorspace=bt709:color_primaries=bt709:color_trc=iec61966-2-1",
            ])
            .args(["-movflags", "+faststart", "-f", "mp4"])
            .arg(output)
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .spawn();
        let ffmpeg = ffmpeg.map_err(|why| {
            // It is empty, and nobody will need it.
            let _ = std::fs::remove_file(&unfinished);
            Error::NoVideo {
                film: film.to_owned(),
                why: why.to_string(),
            }
        })?;
        Ok(Self {
            ffmpeg,
            unfinished,
            film: film.to_owned(),
            has_pictures: false,
        })
    }

    fn add(&mut self, picture: &[u8]) -> Result<(), Error> {
        let input = self.ffmpeg.stdin.as_mut().expect("it was asked for");
        // It has already said on the terminal why it takes no more.
        input.write_all(picture).map_err(|_| Error::Video)?;
        self.has_pictures = true;
        Ok(())
    }

    /// Waits until everybody can play what there is.
    fn close(&mut self) -> Result<(), Error> {
        // That is how it learns that there are no more pictures.
        drop(self.ffmpeg.stdin.take());
        let ended = self.ffmpeg.wait().map_err(|_| Error::Video)?;
        ended.success().then_some(()).ok_or(Error::Video)
    }

    fn stop(mut self, why: Error) -> Error {
        if !self.has_pictures || self.close().is_err() {
            return why;
        }
        Error::Unfinished {
            why: Box::new(why),
            // This way it does not get lost with this.
            is_called: std::mem::take(&mut self.unfinished),
        }
    }

    fn finish(mut self) -> Result<(), Error> {
        self.close()?;
        std::fs::rename(&self.unfinished, &self.film).map_err(|why| Error::Name {
            film: self.film.clone(),
            // This way it does not get lost with this.
            is_called: std::mem::take(&mut self.unfinished),
            why: why.to_string(),
        })
    }
}

impl Drop for Video {
    /// What is left of a film that did not get finished.
    fn drop(&mut self) {
        // All of this fails after a finished film, because there is nothing left with this name.
        let _ = self.ffmpeg.kill();
        let _ = self.ffmpeg.wait();
        let _ = std::fs::remove_file(&self.unfinished);
    }
}
