//! Takes the noise out of pictures from files, writes the results and prints the times.
//!
//! ```sh
//! cargo run --release -p n3-denoise --example clean -- [--fast] [--again TIMES] IN OUT
//! ```
//!
//! `IN` is a folder with a PFM file for every layer of every picture: `0.color.pfm`,
//! `0.surface.pfm`, `0.normal.pfm`, `1.color.pfm` and so on. The results are `OUT/0.pfm`,
//! `OUT/1.pfm`.

use std::collections::HashMap;
use std::error::Error;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};
use std::{fs, thread};

use n3_denoise::{Layer, Quality, Still};
use objc2_metal::MTLDevice;

use self::testing::{Gpu, Picture, intel};

#[path = "../src/testing.rs"]
#[allow(dead_code, reason = "the tests need more of it")]
mod testing;

type Answer<T> = Result<T, Box<dyn Error>>;

fn main() -> Answer<()> {
    let mut quality = Quality::High;
    let mut again = 1;
    let mut folders = Vec::<PathBuf>::new();
    let mut words = lexopt::Parser::from_env();
    while let Some(word) = words.next()? {
        match word {
            lexopt::Arg::Long("fast") => quality = Quality::Fast,
            lexopt::Arg::Long("again") => again = words.value()?.to_string_lossy().parse()?,
            lexopt::Arg::Value(folder) => folders.push(folder.into()),
            _ => return Err(word.unexpected().into()),
        }
    }
    let [from, to] = &folders[..] else {
        return Err("name a folder to read and one to write".into());
    };
    fs::create_dir_all(to)?;
    let gpu = Gpu::open();
    let began = Instant::now();
    let mut still = Still::open(&gpu.device, &gpu.queue, &intel())?;
    println!("opened in {:.0} ms", milliseconds(began));

    for number in 0.. {
        let file = |layer: &str| from.join(format!("{number}.{layer}.pfm"));
        if !file("color").exists() {
            break;
        }
        let mut layers = HashMap::new();
        for (layer, name) in [
            (Layer::Color, "color"),
            (Layer::SurfaceColor, "surface"),
            (Layer::Normal, "normal"),
        ] {
            layers.insert(layer, (load(&file(name))?, None));
        }
        let size = layers[&Layer::Color].0.size;
        for time in 0..=again {
            let began = Instant::now();
            still.start(size, quality, |layer, encoder, view, format| {
                let (picture, loaded) = layers.get_mut(&layer).expect("it is one of the three");
                let loaded = loaded.get_or_insert_with(|| gpu.load(picture, format));
                loaded.paint(encoder, view);
            })?;
            let started = milliseconds(began);
            while still.is_busy() {
                thread::sleep(Duration::from_micros(200));
            }
            let clean = still.finished()?.expect("it was started");
            if time == 0 {
                // Loading the pictures counts here, and what both sides prepare for a new size.
                save(&to.join(format!("{number}.pfm")), &gpu.read(clean))?;
                continue;
            }
            println!(
                "{number}: {:.1} ms, of which the caller waited {started:.2} ms",
                milliseconds(began)
            );
        }
        // SAFETY: this only asks for a number.
        let metal = unsafe { gpu.device.as_hal::<wgpu::hal::api::Metal>() };
        let bytes = metal.map_or(0, |metal| metal.raw_device().currentAllocatedSize());
        let ours: usize = layers
            .values()
            .map(|(picture, _)| 16 * picture.pixels.len())
            .sum();
        println!("{number}: {} MB of memory", (bytes - ours) >> 20);
    }
    Ok(())
}

fn milliseconds(since: Instant) -> f64 {
    1000.0 * since.elapsed().as_secs_f64()
}

/// Reads a PFM file: three numbers for each pixel, row by row from the bottom.
fn load(path: &Path) -> Answer<Picture> {
    let bytes = fs::read(path).map_err(|error| format!("{}: {error}", path.display()))?;
    let mut parts = bytes.splitn(4, |byte| *byte == b'\n');
    let mut line = || Some(str::from_utf8(parts.next()?).ok()?.trim());
    let (Some("PF"), Some(size), Some("-1.0")) = (line(), line(), line()) else {
        return Err(format!("{} is not a PFM file of this kind", path.display()).into());
    };
    let (width, height) = size.split_once(' ').ok_or("there is no size")?;
    let size = [width.parse()?, height.parse()?];
    let numbers: Vec<[f32; 3]> = bytemuck::pod_collect_to_vec(parts.next().unwrap_or_default());
    if numbers.len() != size[0] as usize * size[1] as usize {
        return Err(format!("{} is cut off", path.display()).into());
    }
    Ok(Picture::new(size, |x, y| {
        let [r, g, b] = numbers[((size[1] - 1 - y) * size[0] + x) as usize];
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
