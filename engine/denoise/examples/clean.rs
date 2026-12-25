//! Takes the noise out of pictures from files, writes the results and prints the times.
//!
//! ```sh
//! cargo run --release -p n3-denoise --example clean -- still [--again TIMES] [--fast] IN OUT
//! cargo run --release -p n3-denoise --example clean -- moving [--again TIMES] [--larger TIMES] IN OUT
//! ```
//!
//! `IN` is a folder with a PFM file for every layer of every picture: `0.color.pfm`,
//! `0.surface.pfm`, `0.normal.pfm`, `1.color.pfm` and so on. Pictures in motion also have
//! `mirror`, `roughness`, `depth` and `motion`, and there is a file `places.txt`. It has a line
//! for each picture that says where in the pixels the camera looked: two numbers from -0.5 to
//! 0.5, to the right and down.
//!
//! The results are `OUT/0.pfm`, `OUT/1.pfm`. To measure, `--again` works on the same picture
//! several times in a row: on each one that stands still, or on the last one in motion.

use std::collections::HashMap;
use std::error::Error;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};
use std::{fs, thread};

use n3_denoise::{Frame, Layer, Moving, Quality, Still};
use objc2_metal::MTLDevice;

use self::testing::{Gpu, Loaded, Picture, intel};

#[path = "../src/testing.rs"]
#[allow(dead_code, reason = "the tests need more of it")]
mod testing;

type Answer<T> = Result<T, Box<dyn Error>>;

fn main() -> Answer<()> {
    let mut quality = Quality::High;
    let mut again = 1;
    let mut larger = 2.0;
    let mut names = Vec::<PathBuf>::new();
    let mut words = lexopt::Parser::from_env();
    while let Some(word) = words.next()? {
        match word {
            lexopt::Arg::Long("fast") => quality = Quality::Fast,
            lexopt::Arg::Long("again") => again = words.value()?.to_string_lossy().parse()?,
            lexopt::Arg::Long("larger") => larger = words.value()?.to_string_lossy().parse()?,
            lexopt::Arg::Value(name) => names.push(name.into()),
            _ => return Err(word.unexpected().into()),
        }
    }
    let [mode, from, to] = &names[..] else {
        return Err("say `still` or `moving`, a folder to read and one to write".into());
    };
    fs::create_dir_all(to)?;
    let folder = Folder {
        gpu: Gpu::open(),
        from,
        to,
    };
    match mode.to_str() {
        Some("still") => still(&folder, quality, again),
        Some("moving") => moving(&folder, larger, again),
        _ => Err("say `still` or `moving` first".into()),
    }
}

fn still(folder: &Folder, quality: Quality, again: u32) -> Answer<()> {
    let gpu = &folder.gpu;
    let began = Instant::now();
    let mut still = Still::open(&gpu.device, &gpu.queue, &intel())?;
    println!("opened in {:.0} ms", milliseconds(began));
    let layers = [Layer::Color, Layer::SurfaceColor, Layer::Normal];
    for number in 0.. {
        let Some(mut pictures) = folder.pictures(number, &layers)? else {
            break;
        };
        let size = pictures[&Layer::Color].picture.size;
        for time in 0..=again {
            let began = Instant::now();
            still.start(size, quality, |layer, encoder, view, format| {
                let picture = pictures.get_mut(&layer).expect("it is one of the three");
                picture.loaded(gpu, format).paint(encoder, view);
            })?;
            let waited = milliseconds(began);
            while still.is_busy() {
                thread::sleep(Duration::from_micros(200));
            }
            let clean = still.finished()?.expect("it was started");
            if time == 0 {
                // Loading the pictures counts here, and what both sides prepare for a new size.
                folder.save(number, clean)?;
            } else {
                tell(number, began, waited);
            }
        }
        folder.tell_memory(&pictures);
    }
    Ok(())
}

fn moving(folder: &Folder, larger: f32, again: u32) -> Answer<()> {
    let gpu = &folder.gpu;
    let places = fs::read_to_string(folder.from.join("places.txt"))?;
    let mut moving = Moving::new(&gpu.device, &gpu.queue)?;
    let layers = [
        Layer::Color,
        Layer::SurfaceColor,
        Layer::MirrorColor,
        Layer::Normal,
        Layer::Roughness,
        Layer::Depth,
        Layer::Motion,
    ];
    for (number, place) in places.lines().enumerate() {
        let Some(mut pictures) = folder.pictures(number, &layers)? else {
            break;
        };
        let from = pictures[&Layer::Color].picture.size;
        let (right, down) = place.split_once(' ').ok_or("a place has two numbers")?;
        let frame = Frame {
            from,
            to: from.map(|side| (side as f32 * larger) as u32),
            place_in_pixel: [right.parse()?, down.parse()?],
            is_cut: number == 0,
        };
        let mut show = || {
            let clean = moving.next(frame, |layer, encoder, view, format| {
                let picture = pictures.get_mut(&layer).expect("it is one of the seven");
                picture.loaded(gpu, format).paint(encoder, view);
            })?;
            let clean = clean.cloned();
            let waited = Instant::now();
            moving.wait()?;
            Ok::<_, n3_denoise::Error>((clean, waited))
        };
        let began = Instant::now();
        let mut shown = show()?.0;
        if shown.is_none() {
            println!("ready after {:.0} ms", milliseconds(began));
            shown = show()?.0;
        }
        folder.save(number, &shown.expect("it is ready"))?;
        if number + 1 == places.lines().count() {
            for _ in 0..again {
                let began = Instant::now();
                let (_, waited) = show()?;
                tell(number, began, 1000.0 * (waited - began).as_secs_f64());
            }
            folder.tell_memory(&pictures);
        }
    }
    Ok(())
}

fn milliseconds(since: Instant) -> f64 {
    1000.0 * since.elapsed().as_secs_f64()
}

fn tell(number: usize, began: Instant, waited: f64) {
    let all = milliseconds(began);
    println!("{number}: {all:.1} ms, of which the caller waited {waited:.2} ms");
}

/// A picture from a file, and as soon as somebody knows the format, on the card.
struct Sheet {
    picture: Picture,
    loaded: Option<Loaded>,
}

impl Sheet {
    fn loaded(&mut self, gpu: &Gpu, format: wgpu::TextureFormat) -> &Loaded {
        self.loaded
            .get_or_insert_with(|| gpu.load(&self.picture, format))
    }
}

struct Folder<'a> {
    gpu: Gpu,
    from: &'a Path,
    to: &'a Path,
}

impl Folder<'_> {
    /// The layers of a picture, or nothing after the last one.
    fn pictures(&self, number: usize, layers: &[Layer]) -> Answer<Option<HashMap<Layer, Sheet>>> {
        let mut pictures = HashMap::new();
        for &layer in layers {
            let name = match layer {
                Layer::Color => "color",
                Layer::SurfaceColor => "surface",
                Layer::MirrorColor => "mirror",
                Layer::Normal => "normal",
                Layer::Roughness => "roughness",
                Layer::Depth => "depth",
                Layer::Motion => "motion",
            };
            let path = self.from.join(format!("{number}.{name}.pfm"));
            if layer == Layer::Color && !path.exists() {
                return Ok(None);
            }
            let picture = load(&path)?;
            let loaded = None;
            pictures.insert(layer, Sheet { picture, loaded });
        }
        Ok(Some(pictures))
    }

    fn save(&self, number: usize, texture: &wgpu::Texture) -> Answer<()> {
        let path = self.to.join(format!("{number}.pfm"));
        save(&path, &self.gpu.read(texture))
    }

    /// What the noise removal needs, without the pictures that were loaded for it.
    fn tell_memory(&self, pictures: &HashMap<Layer, Sheet>) {
        // SAFETY: this only asks for a number.
        let metal = unsafe { self.gpu.device.as_hal::<wgpu::hal::api::Metal>() };
        let bytes = metal.map_or(0, |metal| metal.raw_device().currentAllocatedSize());
        let ours = pictures
            .values()
            .map(|sheet| 16 * sheet.picture.pixels.len());
        println!("{} MB of memory", bytes.saturating_sub(ours.sum()) >> 20);
    }
}

/// Reads a PFM file: one or three numbers for each pixel, row by row from the bottom.
fn load(path: &Path) -> Answer<Picture> {
    let bytes = fs::read(path).map_err(|error| format!("{}: {error}", path.display()))?;
    let mut parts = bytes.splitn(4, |byte| *byte == b'\n');
    let mut line = || Some(str::from_utf8(parts.next()?).ok()?.trim());
    let (Some(kind @ ("PF" | "Pf")), Some(size), Some("-1.0")) = (line(), line(), line()) else {
        return Err(format!("{} is not a PFM file of this kind", path.display()).into());
    };
    let (width, height) = size.split_once(' ').ok_or("there is no size")?;
    let size = [width.parse()?, height.parse()?];
    let numbers: Vec<f32> = bytemuck::pod_collect_to_vec(parts.next().unwrap_or_default());
    let count = if kind == "PF" { 3 } else { 1 };
    if numbers.len() != count * size[0] as usize * size[1] as usize {
        return Err(format!("{} is cut off", path.display()).into());
    }
    Ok(Picture::new(size, |x, y| {
        let first = count * ((size[1] - 1 - y) * size[0] + x) as usize;
        let [r, g, b] = [0, 1, 2].map(|part| numbers[first + part % count]);
        [r, g, b, 1.0]
    }))
}

fn save(path: &Path, picture: &Picture) -> Answer<()> {
    let [width, height] = picture.size;
    let mut bytes = format!("PF\n{width} {height}\n-1.0\n").into_bytes();
    for y in (0..height).rev() {
        for x in 0..width {
            bytes.extend_from_slice(bytemuck::cast_slice(&picture.at(x, y)[..3]));
        }
    }
    Ok(fs::write(path, bytes)?)
}
