//! Where the pictures of a film go: into a video, or as files into a folder.

use std::ffi::OsString;
use std::fs::{self, File};
use std::io::{ErrorKind, Write};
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
    /// It gets its name when it is whole. An older film stays until then. This one is beside it,
    /// and stays there when it cannot become whole.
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

    /// There will be no more pictures, for this reason. Those that there are stay.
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
        fs::create_dir_all(path).map_err(failed)?;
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
        let unfinished = new_file_beside(film)?;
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
            // It takes hours to make a long film, and a video that is not closed properly cannot be
            // played. This way it can be, up to its last second, even when the disk is full or the
            // computer goes out. When it is finished, it is a video like any other.
            .args(["-movflags", "+hybrid_fragmented"])
            .args(["-frag_duration", "1000000", "-flush_packets", "1"])
            // Otherwise it would begin two pictures late.
            .args(["-use_editlist", "1"])
            .args(["-f", "mp4"])
            .arg(output)
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .spawn();
        let ffmpeg = ffmpeg.map_err(|why| {
            // It is empty, and nobody will need it.
            let _ = fs::remove_file(&unfinished);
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

    /// Ends it as it is. Returns whether there is something of it, and leaves nothing behind
    /// otherwise.
    fn leave(&mut self) -> bool {
        if self.has_pictures {
            // When `ffmpeg` itself has given up, it has already said so.
            let _ = self.close();
        } else {
            let _ = self.ffmpeg.kill();
            let _ = self.ffmpeg.wait();
        }
        let is_there = fs::metadata(&self.unfinished).is_ok_and(|file| file.len() > 0);
        if !is_there {
            let _ = fs::remove_file(&self.unfinished);
        }
        is_there
    }

    fn stop(mut self, why: Error) -> Error {
        if !self.leave() {
            return why;
        }
        Error::Unfinished {
            why: Box::new(why),
            is_called: std::mem::take(&mut self.unfinished),
        }
    }

    fn finish(mut self) -> Result<(), Error> {
        if let Err(why) = self.close() {
            return Err(self.stop(why));
        }
        // From here on, somebody else can have a file with this name.
        let is_called = std::mem::take(&mut self.unfinished);
        fs::rename(&is_called, &self.film).map_err(|why| Error::Name {
            film: self.film.clone(),
            is_called,
            why: why.to_string(),
        })
    }
}

impl Drop for Video {
    /// Also after a mistake in this program, what there is of a film stays.
    fn drop(&mut self) {
        self.leave();
    }
}

/// Makes a file with a name that nothing has yet. What is left of an older film stays.
fn new_file_beside(film: &Path) -> Result<PathBuf, Error> {
    let mut number = 1;
    loop {
        let path = film.with_extension(match number {
            1 => "unfinished.mp4".to_owned(),
            _ => format!("unfinished-{number}.mp4"),
        });
        match File::create_new(&path) {
            Ok(_) => return Ok(path),
            Err(why) if why.kind() == ErrorKind::AlreadyExists => number += 1,
            Err(why) => return Err(Error::file(film, why)),
        }
    }
}

#[cfg(test)]
mod tests {
    use glam::uvec2;

    use super::*;
    use crate::film::tests::{Temporary, has_ffmpeg, read_video};

    /// As it does when the disk is full.
    #[test]
    fn what_there_is_can_be_played_when_the_video_program_gives_up() {
        if !has_ffmpeg() {
            return;
        }
        let folder = Temporary::new("gives-up");
        let mut video = Video::open(&folder.0.join("film.mp4"), uvec2(32, 18), 10.0).unwrap();
        let picture = [0; 4 * 32 * 18];
        // It writes one second after the other, but thinks about each picture for a while.
        let has_a_second = (0..10_000).any(|_| {
            video.add(&picture).unwrap();
            fs::metadata(&video.unfinished).unwrap().len() > 500
        });
        assert!(has_a_second);
        video.ffmpeg.kill().unwrap();
        // The next ones may still find room on their way to it.
        let why = (0..10_000).find_map(|_| video.add(&picture).err());
        let error = video.stop(why.unwrap());
        let there = folder.0.join("film.unfinished.mp4");
        let said = format!(
            "`ffmpeg` has given up. What there is of the film is in `{}`",
            there.display()
        );
        assert_eq!(error.to_string(), said);
        assert!(read_video(&there).len() >= 10 * picture.len());
    }
}
