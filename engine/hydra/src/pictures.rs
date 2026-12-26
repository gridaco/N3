//! The pictures of materials and skies, from their files to the target.

mod blocks;
mod file;
mod pixels;
mod tiles;

use std::collections::{HashMap, HashSet};
use std::sync::{Arc, mpsc};
use std::thread;

use glam::UVec2;
use n3_render::Error;
use n3_render::wgpu::TextureFormat;

use self::file::Raw;
use self::pixels::Meaning;
pub use self::pixels::Pixels;
use crate::bridge;
use crate::material::{Colors, File, Picture, Tiles};
use crate::shared::remove_all;
use crate::target::{Target, if_there, refused};

/// Every graphics device takes pictures with this many pixels in each direction, and the
/// renderer does not ask for one that takes more.
const MOST_PIXELS: u32 = 8192;

/// Pictures go to the graphics card as they are, as long as all of them together take no more bytes
/// than this. From then on, colors with 8 bits take a quarter: see [`blocks`]. Hardly anybody sees
/// the difference, but scenes that need no more memory have none at all.
const ROOM: u64 = 2 << 30;

/// So many files are read at the same time. Together with those who compress them, that is less than
/// what computers have today, and leaves something for other programs.
const READERS: usize = 3;

/// Every picture is in the target once, however many materials and skies use it.
pub struct Pictures<T: Target> {
    /// The same picture can be here several times, because what its numbers mean can be
    /// said in several ways.
    known: HashMap<Key, usize>,
    all: HashMap<usize, Entry<T>>,
    /// How many there have been.
    count: usize,
    /// Nothing uses these any more, but they may still be in the target.
    retired: Vec<T::Picture>,
    /// How many bytes they may take before new ones are compressed.
    room: u64,
}

/// A file, and how it is read.
#[derive(Clone, PartialEq, Eq, Hash)]
struct Key {
    path: Arc<str>,
    /// What the numbers in it mean.
    colors: Colors,
    /// Gray becomes a color when its pixels have no room for so many numbers. The network of a
    /// material can do that by itself, and gray takes a quarter of the memory. But a sky shows
    /// three numbers of each pixel, and beyond the edges of a gray picture there is no color.
    room: usize,
}

struct Entry<T: Target> {
    /// Its name in the target and what it is like, or why it cannot be read. Trying again would
    /// take as long as the first time.
    shown: Result<(T::Picture, Picture), String>,
    /// What is not shown of it.
    missing: Vec<String>,
    /// How much memory it takes in the target.
    bytes: u64,
    /// Materials and skies.
    users: usize,
}

impl<T: Target> Entry<T> {
    fn id(&self) -> Option<T::Picture> {
        self.shown.as_ref().ok().map(|(id, _)| *id)
    }
}

impl<T: Target> Default for Pictures<T> {
    fn default() -> Self {
        Self {
            known: HashMap::new(),
            all: HashMap::new(),
            count: 0,
            retired: Vec::new(),
            room: ROOM,
        }
    }
}

impl<T: Target> Pictures<T> {
    /// Its name in the target, if it is there.
    pub fn id(&self, picture: usize) -> Option<T::Picture> {
        self.all[&picture].id()
    }

    pub fn ids(&self, used: &[usize]) -> Vec<T::Picture> {
        used.iter()
            .filter_map(|&picture| self.id(picture))
            .collect()
    }

    /// One more material or sky uses these.
    pub fn take(&mut self, used: &[usize]) {
        for picture in used {
            self.entry(*picture).users += 1;
        }
    }

    /// One less uses these.
    pub fn release(&mut self, used: &[usize]) {
        for picture in used {
            self.entry(*picture).users -= 1;
        }
    }

    fn entry(&mut self, picture: usize) -> &mut Entry<T> {
        self.all
            .get_mut(&picture)
            .expect("pictures stay as long as something uses them")
    }

    /// Reads pictures that will be asked for soon, several at the same time. Whoever asks for them then
    /// finds them here.
    pub fn read_ahead(&mut self, wishes: Wishes, target: &mut T) -> Result<(), Error> {
        let mut seen = HashSet::new();
        let is_new = |key: &Key| !self.known.contains_key(key) && seen.insert(key.clone());
        let keys: Vec<Key> = wishes.0.into_iter().filter(is_new).collect();
        thread::scope(|scope| {
            // Every reader has its own share, and waits with each picture until it is its turn. So only a
            // few of them are in memory, and the target gets them in the same order every time.
            let readers = (0..READERS).map(|first| {
                let (send, receive) = mpsc::sync_channel(0);
                let mut share = keys.iter().skip(first).step_by(READERS);
                // Nobody listens any more when the target has failed.
                scope.spawn(move || share.all(|key| send.send(read(key)).is_ok()));
                receive
            });
            let readers: Vec<_> = readers.collect();
            for (key, reader) in keys.iter().zip(readers.iter().cycle()) {
                let read = reader.recv().expect("readers do not stop before the end");
                // Whoever asks for it hears why it is refused.
                let _ = self.keep(key.clone(), read, target)?;
            }
            Ok(())
        })
    }

    /// Passes a picture on, and remembers what came of it.
    fn keep(
        &mut self,
        key: Key,
        read: Result<Read, String>,
        target: &mut T,
    ) -> Result<Result<usize, String>, Error> {
        let path = &key.path;
        let picture = self.count;
        let (shown, missing, bytes) = match read {
            Ok(read) => {
                // Somebody else may have asked for it in another way.
                let same = Key {
                    path: path.clone(),
                    colors: read.colors,
                    room: if read.was_gray { 3 } else { 1 },
                };
                if let Some(&known) = self.known.get(&same) {
                    self.known.insert(key, known);
                    return Ok(Ok(known));
                }
                let pixels = self.fitting(read.pixels, read.about.channels, target);
                let bytes = pixels.bytes.len() as u64;
                let id = match refused(target.add_picture(pixels))? {
                    Ok(id) => id,
                    // There may be room the next time.
                    Err(why) => return Ok(Err(format!("Its picture {path} is left out. {why}"))),
                };
                self.known.insert(same, picture);
                (Ok((id, read.about)), read.missing, bytes)
            }
            Err(why) => {
                let what = format!("Its picture {path} cannot be read: {why}.");
                (Err(what), Vec::new(), 0)
            }
        };
        let entry = Entry {
            shown,
            missing,
            bytes,
            users: 0,
        };
        self.all.insert(picture, entry);
        self.known.insert(key, picture);
        self.count += 1;
        Ok(Ok(picture))
    }

    /// Compresses a picture when there is no room for it as it is. Only solid ones can be.
    fn fitting(&self, pixels: Pixels, channels: usize, target: &T) -> Pixels {
        let taken: u64 = self.all.values().map(|entry| entry.bytes).sum();
        let fits = taken + pixels.bytes.len() as u64 <= self.room;
        let format = match pixels.format {
            TextureFormat::Rgba8Unorm => TextureFormat::Bc7RgbaUnorm,
            TextureFormat::Rgba8UnormSrgb => TextureFormat::Bc7RgbaUnormSrgb,
            _ => return pixels,
        };
        if fits || channels == 4 || !blocks::is_whole(pixels.size) || !target.takes(format) {
            return pixels;
        }
        let bytes = blocks::compressed(pixels.size, &pixels.bytes, blocks::THREADS);
        Pixels {
            format,
            bytes,
            ..pixels
        }
    }

    /// Takes away what nothing uses any more.
    pub fn sweep(&mut self, target: &mut T) -> Result<(), Error> {
        let before = self.all.len();
        let unused = self.all.extract_if(|_, entry| entry.users == 0);
        self.retired
            .extend(unused.filter_map(|(_, entry)| entry.id()));
        if self.all.len() < before {
            self.known
                .retain(|_, picture| self.all.contains_key(picture));
        }
        remove_all(&mut self.retired, |id| target.remove_picture(id))
    }

    /// Takes everything away, as far as it is there.
    pub fn clear(&self, target: &mut T) -> Result<(), Error> {
        let all = self.all.values().filter_map(Entry::id);
        for id in all.chain(self.retired.iter().copied()) {
            if_there(target.remove_picture(id))?;
        }
        Ok(())
    }
}

/// Finds the pictures of one material or sky.
pub struct Finder<'a, T: Target> {
    pictures: &'a mut Pictures<T>,
    target: &'a mut T,
    /// Those that it asked for, by the numbers that [`Pictures`] knows them by.
    pub used: Vec<usize>,
    /// What is not shown of them.
    pub missing: Vec<String>,
    /// Why nothing more can go to the target.
    pub failed: Option<Error>,
}

impl<'a, T: Target> Finder<'a, T> {
    pub fn new(pictures: &'a mut Pictures<T>, target: &'a mut T) -> Self {
        Self {
            pictures,
            target,
            used: Vec::new(),
            missing: Vec::new(),
            failed: None,
        }
    }

    /// Reads a picture and remembers what came of it.
    fn load(&mut self, key: Key) -> Result<usize, String> {
        let read = read(&key);
        self.pictures
            .keep(key, read, self.target)
            .unwrap_or_else(|error| {
                self.failed = Some(error);
                Err(String::new())
            })
    }
}

impl<T: Target> crate::material::Pictures for Finder<'_, T> {
    fn find(&mut self, file: &File, colors: Colors, room: usize) -> Result<Picture, String> {
        if !file.is_found {
            return Err(format!("Its picture {} was not found.", file.path));
        }
        let key = Key {
            path: file.path.clone(),
            colors,
            room,
        };
        let known = self.pictures.known.get(&key).copied();
        let picture = match known {
            Some(known) => known,
            None => self.load(key)?,
        };
        let all = &self.pictures.all;
        if !self.used.contains(&picture) {
            self.used.push(picture);
            // The same file can be here in several ways, and lacks the same in all of them.
            for what in &all[&picture].missing {
                if !self.missing.contains(what) {
                    self.missing.push(what.clone());
                }
            }
        }
        let (_, about) = all[&picture].shown.as_ref().map_err(String::clone)?;
        // Those that are not there have no place in the material's list.
        let before = self.used.iter().take_while(|&&used| used != picture);
        let number = before.filter(|used| all[used].shown.is_ok()).count();
        Ok(Picture {
            number: number as u32,
            ..*about
        })
    }
}

/// Notes which pictures a material will ask for.
#[derive(Default)]
pub struct Wishes(Vec<Key>);

impl crate::material::Pictures for Wishes {
    fn find(&mut self, file: &File, colors: Colors, room: usize) -> Result<Picture, String> {
        if file.is_found {
            self.0.push(Key {
                path: file.path.clone(),
                colors,
                room,
            });
        }
        // Nobody will see what comes of this one.
        Ok(Picture {
            number: 0,
            size: UVec2::ONE,
            channels: 4,
            tiles: None,
        })
    }
}

/// A picture on its way to the target.
struct Read {
    pixels: Pixels,
    about: Picture,
    /// What its numbers mean, after a look into the file.
    colors: Colors,
    /// It has colors only because somebody asked for them.
    was_gray: bool,
    missing: Vec<String>,
}

fn read(key: &Key) -> Result<Read, String> {
    if key.path.contains("<UDIM>") {
        read_tiles(key)
    } else {
        read_one(key)
    }
}

fn open(path: &str) -> Result<Raw, String> {
    let file = bridge::open_file(path).map_err(|error| error.to_string())?;
    let raw = file::read(file.bytes(), path)?;
    if raw.size.min_element() == 0 {
        return Err("it has no pixels".to_owned());
    }
    Ok(raw)
}

/// What the numbers mean in a file that has to know by itself. This is USD's rule.
fn known_colors(colors: &Colors, raw: &Raw) -> Colors {
    match colors {
        Colors::Auto => {
            let is_color = raw.channels >= 3 && matches!(raw.numbers, file::Numbers::Bytes(_));
            if raw.is_srgb.unwrap_or(is_color) {
                Colors::Srgb
            } else {
                Colors::Plain
            }
        }
        known => known.clone(),
    }
}

fn meaning(colors: &Colors) -> Meaning<'_> {
    match colors {
        Colors::Plain | Colors::Auto => Meaning::Plain,
        Colors::Srgb => Meaning::Srgb,
        Colors::Named(space) => Meaning::Space(space),
    }
}

fn read_one(key: &Key) -> Result<Read, String> {
    let path = &key.path;
    let raw = open(path)?;
    let colors = known_colors(&key.colors, &raw);
    let size = raw.size;
    let raw = raw.resized(fitting(size), meaning(&colors));
    let mut read = finish(key, raw, colors);
    if read.about.size != size {
        read.missing.push(format!(
            "Its picture {path} is {} x {} pixels large. The graphics card gets it with {} x {}.",
            size.x, size.y, read.about.size.x, read.about.size.y
        ));
    }
    Ok(read)
}

/// The largest size with the same proportions that the graphics card takes.
fn fitting(size: UVec2) -> UVec2 {
    let largest = size.max_element();
    if largest <= MOST_PIXELS {
        return size;
    }
    let share = f64::from(MOST_PIXELS) / f64::from(largest);
    (size.as_dvec2() * share).round().as_uvec2().max(UVec2::ONE)
}

fn read_tiles(key: &Key) -> Result<Read, String> {
    let path = &key.path;
    let tiles = bridge::tiles(path).map_err(|error| error.to_string())?;
    let tiles: Vec<_> = tiles
        .into_iter()
        .filter_map(|tile| Some((tiles::place(&tile.number)?, tile.path)))
        .collect();
    let places: Vec<UVec2> = tiles.iter().map(|(place, _)| *place).collect();
    // The first one decides for all, because they belong together.
    let mut known = None;
    let mut largest = UVec2::ONE;
    let joined = tiles::join(&places, MOST_PIXELS, |tile| {
        let raw = open(&tiles[tile].1).map_err(|why| format!("{why} ({})", tiles[tile].1))?;
        largest = largest.max(raw.size);
        let colors = known.get_or_insert_with(|| known_colors(&key.colors, &raw));
        let is_srgb = *colors == Colors::Srgb;
        Ok((
            raw,
            if is_srgb {
                Meaning::Srgb
            } else {
                Meaning::Plain
            },
        ))
    })?;
    let mut read = finish(key, joined.raw, known.unwrap_or(Colors::Plain));
    read.about.tiles = Some(Tiles {
        first: joined.first,
        count: joined.count,
    });
    let size = read.about.size / joined.count;
    if size.cmplt(largest).any() {
        read.missing.push(format!(
            "The tiles of its picture {path} are up to {} x {} pixels large. The graphics card gets them with {} x {}.",
            largest.x, largest.y, size.x, size.y
        ));
    }
    Ok(read)
}

fn finish(key: &Key, mut raw: Raw, colors: Colors) -> Read {
    let path = &key.path;
    let mut missing = Vec::new();
    if !raw.unused.is_empty() {
        let unused = raw.unused.join(", ");
        missing.push(format!(
            "Its picture {path} has channels that are not shown: {unused}."
        ));
    }
    let was_gray = raw.channels < key.room;
    if was_gray {
        raw = raw.in_color();
    }
    let raw = raw.without_idle_alpha();
    let about = Picture {
        number: 0,
        size: raw.size,
        channels: raw.channels,
        tiles: None,
    };
    let (pixels, wrong) = raw.pixels(meaning(&colors));
    let wrong = wrong.into_iter();
    missing.extend(wrong.map(|what| format!("Its picture {path}: {what}")));
    Read {
        pixels,
        about,
        missing,
        colors,
        was_gray,
    }
}

#[cfg(test)]
mod tests {
    use image::ExtendedColorType;

    use super::file::Numbers;
    use super::*;
    use crate::material::Pictures as _;
    use crate::target::Plain;

    /// Writes pictures with 8 bits, and says where they are.
    fn written(name: &str, pictures: &[(&str, [u32; 2], &[u8])]) -> String {
        let folder = format!("n3-hydra-{}-{name}", std::process::id());
        let folder = std::env::temp_dir().join(folder);
        std::fs::create_dir_all(&folder).unwrap();
        for (name, [width, height], pixels) in pictures {
            let color = match pixels.len() / (width * height) as usize {
                1 => ExtendedColorType::L8,
                2 => ExtendedColorType::La8,
                4 => ExtendedColorType::Rgba8,
                _ => ExtendedColorType::Rgb8,
            };
            image::save_buffer(folder.join(name), pixels, *width, *height, color).unwrap();
        }
        folder.display().to_string()
    }

    fn read(path: String, colors: Colors, room: usize) -> Read {
        let key = Key {
            path: path.into(),
            colors,
            room,
        };
        super::read(&key).unwrap()
    }

    /// A picture for a material.
    fn file(path: String) -> File {
        File {
            path: path.into(),
            is_found: true,
            color_space: "".into(),
        }
    }

    /// The first tile says for all of them what the numbers mean.
    #[test]
    fn tiles_are_one_picture() {
        let folder = written(
            "tiles",
            &[
                ("a.1001.png", [1, 1], &[255, 0, 0]),
                ("a.1002.png", [1, 1], &[64]),
            ],
        );
        let all = read(format!("{folder}/a.<UDIM>.png"), Colors::Auto, 1);
        std::fs::remove_dir_all(folder).unwrap();
        assert_eq!(all.colors, Colors::Srgb);
        assert_eq!(all.pixels.format, TextureFormat::Rgba8UnormSrgb);
        assert_eq!(all.pixels.bytes, [255, 0, 0, 255, 64, 64, 64, 255]);
        assert_eq!(all.missing, [""; 0]);
    }

    #[test]
    fn gray_becomes_a_color_when_it_needs_room() {
        let folder = written("room", &[("a.png", [1, 1], &[64, 128])]);
        let with = |room| {
            let read = read(format!("{folder}/a.png"), Colors::Auto, room);
            (read.pixels.format, read.pixels.bytes, read.about.channels)
        };
        let two = (TextureFormat::Rg8Unorm, vec![64, 128], 2);
        assert_eq!((with(1), with(2)), (two.clone(), two));
        let four = (TextureFormat::Rgba8Unorm, vec![64, 64, 64, 128], 4);
        assert_eq!(with(3), four);
        std::fs::remove_dir_all(&folder).unwrap();
    }

    /// Once, also when a material reads the same file in several ways.
    #[test]
    fn what_is_not_shown_of_a_picture_is_said() {
        let folder = written(
            "missing",
            &[
                ("a.png", [1, 1], &[255, 0, 0]),
                ("long.png", [10_000, 1], &[7; 10_000]),
                ("b.1001.png", [5000, 1], &[7; 5000]),
                ("b.1002.png", [4, 1], &[7; 4]),
            ],
        );
        for (name, colors, what) in [
            (
                "long.png",
                [Colors::Plain, Colors::Srgb],
                "Its picture long.png is 10000 x 1 pixels large. The graphics card gets it with 8192 x 1.",
            ),
            (
                "b.<UDIM>.png",
                [Colors::Plain, Colors::Srgb],
                "The tiles of its picture b.<UDIM>.png are up to 5000 x 1 pixels large. The graphics card gets them with 4096 x 1.",
            ),
            (
                "a.png",
                [Colors::Plain, Colors::Named("crayons".into())],
                "Its picture a.png: Its color space `crayons` is unknown. The colors are used as linear Rec. 709.",
            ),
        ] {
            let (mut pictures, mut target) = (Pictures::default(), Plain::default());
            let mut finder = Finder::new(&mut pictures, &mut target);
            let file = file(format!("{folder}/{name}"));
            for colors in colors {
                finder.find(&file, colors, 1).unwrap();
            }
            assert_eq!(finder.used, [0, 1]);
            let missing = finder.missing.iter();
            let missing: Vec<_> = missing
                .map(|what| what.replace(&format!("{folder}/"), ""))
                .collect();
            assert_eq!(missing, [what]);
        }
        std::fs::remove_dir_all(folder).unwrap();
    }

    /// A material names its pictures by their place among those that the target has.
    #[test]
    fn only_pictures_that_are_shown_have_a_place() {
        let folder = written(
            "places",
            &[("a.png", [1, 1], &[1]), ("b.png", [1, 1], &[2])],
        );
        std::fs::write(format!("{folder}/broken.png"), "not a picture").unwrap();
        let (mut pictures, mut target) = (Pictures::default(), Plain::default());
        let mut finder = Finder::new(&mut pictures, &mut target);
        let all = ["broken.png", "a.png", "b.png", "a.png"].map(|name| {
            let found = finder.find(&file(format!("{folder}/{name}")), Colors::Plain, 1);
            found.ok().map(|picture| picture.number)
        });
        std::fs::remove_dir_all(&folder).unwrap();
        assert_eq!(all, [None, Some(0), Some(1), Some(0)]);
        let used = finder.used;
        assert_eq!((used.len(), pictures.ids(&used)), (3, vec![0, 1]));
    }

    /// Whoever leaves open how a picture is meant gets the same one as those who say it.
    #[test]
    fn a_picture_is_there_once_for_each_meaning() {
        let folder = written("meanings", &[("a.png", [1, 1], &[1, 2, 3])]);
        let file = file(format!("{folder}/a.png"));
        for (first, second) in [(Colors::Auto, Colors::Srgb), (Colors::Srgb, Colors::Auto)] {
            let (mut pictures, mut target) = (Pictures::default(), Plain::default());
            let mut finder = Finder::new(&mut pictures, &mut target);
            let both = [first, second, Colors::Plain].map(|colors| {
                let found = finder.find(&file, colors, 1);
                found.unwrap().number
            });
            assert_eq!(both, [0, 0, 1]);
            assert_eq!(target.pictures.len(), 2);
        }
        std::fs::remove_dir_all(&folder).unwrap();
    }

    /// The target gets them in the order in which somebody asked, although several are read at once.
    #[test]
    fn pictures_can_be_read_ahead() {
        let colors: Vec<[u8; 3]> = (0..10).map(|n| [n, 2 * n, 100]).collect();
        let names: Vec<String> = (0..10).map(|n| format!("{n}.png")).collect();
        let files = names.iter().zip(&colors);
        let files: Vec<_> = files
            .map(|(name, color)| (&**name, [1, 1], &color[..]))
            .collect();
        let folder = written("ahead", &files);
        std::fs::write(format!("{folder}/broken.png"), "no picture").unwrap();
        let file = |name: &str| file(format!("{folder}/{name}"));

        let mut wishes = Wishes::default();
        let twice = names.iter().chain(&names[2..5]);
        for name in twice.map(|name| &**name).chain(["broken.png"]) {
            wishes.find(&file(name), Colors::Plain, 1).unwrap();
        }
        let (mut pictures, mut target) = (Pictures::default(), Plain::default());
        pictures.read_ahead(wishes, &mut target).unwrap();
        let there = target.pictures.iter().flatten();
        let there: Vec<u8> = there.map(|picture| picture.bytes[0]).collect();
        assert_eq!(there, Vec::from_iter(0..10));

        // Nothing is read a second time.
        std::fs::remove_dir_all(&folder).unwrap();
        let mut finder = Finder::new(&mut pictures, &mut target);
        for name in &names {
            finder.find(&file(name), Colors::Plain, 1).unwrap();
        }
        assert_eq!(finder.used, Vec::from_iter(0..10));
        let why = finder.find(&file("broken.png"), Colors::Plain, 1);
        assert!(why.unwrap_err().contains("cannot be read"));

        // Those that nobody takes go away again.
        pictures.take(&[7]);
        pictures.sweep(&mut target).unwrap();
        let left = target.pictures.iter().map(Option::is_some);
        assert_eq!(
            left.collect::<Vec<_>>(),
            (0..10).map(|n| n == 7).collect::<Vec<_>>()
        );
    }

    /// Colors take a quarter as soon as there are too many bytes, until there is room again.
    #[test]
    fn when_there_is_no_room_pictures_are_compressed() {
        let color = [200, 100, 50].repeat(64);
        let see_through = [200, 100, 50, 7].repeat(64);
        let folder = written(
            "no-room",
            &[
                ("first.png", [8, 8], &color),
                ("second.png", [8, 8], &color),
                ("third.png", [8, 8], &color),
                ("see-through.png", [8, 8], &see_through),
                ("no-whole-blocks.png", [6, 8], &color[..144]),
                ("gray.png", [16, 12], &color),
            ],
        );
        let mut pictures = Pictures {
            room: 2 * 256 + 100,
            ..Pictures::default()
        };
        let mut target = Plain::default();
        let load = |pictures: &mut Pictures<Plain>, target: &mut Plain, name: &str| {
            let mut finder = Finder::new(pictures, target);
            let found = finder.find(&file(format!("{folder}/{name}")), Colors::Plain, 1);
            assert_eq!(finder.missing, [""; 0]);
            let used = finder.used;
            pictures.take(&used);
            let there = target.pictures[pictures.id(used[0]).unwrap()].as_ref();
            let there = there.unwrap();
            assert_eq!(found.unwrap().size, there.size);
            (used, there.format, there.bytes.len())
        };
        let plain = TextureFormat::Rgba8Unorm;
        let mut all = Vec::new();
        for (name, format, bytes) in [
            ("first.png", plain, 256),
            ("second.png", plain, 256),
            ("third.png", TextureFormat::Bc7RgbaUnorm, 64),
            // The others cannot be compressed.
            ("see-through.png", plain, 256),
            ("no-whole-blocks.png", plain, 192),
            ("gray.png", TextureFormat::R8Unorm, 192),
        ] {
            let (used, found, size) = load(&mut pictures, &mut target, name);
            assert_eq!((found, size), (format, bytes), "{name}");
            all.extend(used);
        }
        pictures.release(&all);
        pictures.sweep(&mut target).unwrap();
        assert_eq!(load(&mut pictures, &mut target, "third.png").1, plain);
        std::fs::remove_dir_all(&folder).unwrap();
    }

    #[test]
    fn large_pictures_keep_their_proportions() {
        for (size, expected) in [
            ([8192, 3], [8192, 3]),
            ([16384, 4096], [8192, 2048]),
            ([3000, 10000], [2458, 8192]),
            // Very long ones still have a height.
            ([100_000, 3], [8192, 1]),
        ] {
            assert_eq!(fitting(size.into()), expected.into());
        }
    }

    #[test]
    fn files_know_what_they_mean() {
        let meaning = |channels, numbers, is_srgb| {
            let raw = Raw {
                size: UVec2::ONE,
                channels,
                numbers,
                is_srgb,
                unused: Vec::new(),
            };
            known_colors(&Colors::Auto, &raw)
        };
        let bytes = |channels, is_srgb| {
            let numbers = Numbers::Bytes(vec![0; channels]);
            meaning(channels, numbers, is_srgb)
        };
        // Colors with 8 bits are made for screens. Gray is more often a number.
        assert_eq!(bytes(3, None), Colors::Srgb);
        assert_eq!(bytes(4, None), Colors::Srgb);
        assert_eq!(bytes(1, None), Colors::Plain);
        assert_eq!(bytes(2, None), Colors::Plain);
        assert_eq!(meaning(3, Numbers::Shorts(vec![0; 3]), None), Colors::Plain);
        assert_eq!(
            meaning(3, Numbers::Floats(vec![0.0; 3]), None),
            Colors::Plain
        );
        // What the file says about itself counts more.
        assert_eq!(bytes(1, Some(true)), Colors::Srgb);
        assert_eq!(bytes(3, Some(false)), Colors::Plain);
    }
}
