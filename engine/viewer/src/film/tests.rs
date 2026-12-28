use std::path::Path;

use glam::uvec2;

use super::*;
use crate::testing::{DAWN, fixture, gpu};

/// Somebody who only says what is to be filmed.
pub fn order() -> Order {
    Order {
        scene: Path::new(env!("CARGO_MANIFEST_DIR")).join("src/film/tests/passing.usda"),
        film: PathBuf::new(),
        camera: None,
        size: Some(uvec2(32, 18)),
        first_frame: None,
        last_frame: None,
        pictures_a_second: None,
        shutter: None,
        samples: 256,
        exposure: Some(0.0),
    }
}

/// A folder of its own for each test, which is gone afterwards.
pub struct Temporary(pub PathBuf);

impl Temporary {
    pub fn new(name: &str) -> Self {
        let name = format!("n3-film-{name}-{}", std::process::id());
        let path = std::env::temp_dir().join(name);
        std::fs::create_dir(&path).unwrap();
        Self(path)
    }
}

impl Drop for Temporary {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Where the light of a row of pixels is: how much there is, its middle, and how far it is spread
/// around that, as the mean of the squares.
fn spread(picture: &[u8], width: u32) -> [f64; 3] {
    let light = |value: u8| {
        let value = f64::from(value) / 255.0;
        if value <= 0.04045 {
            value / 12.92
        } else {
            ((value + 0.055) / 1.055).powf(2.4)
        }
    };
    let row = &picture.as_chunks::<4>().0[(9 * width) as usize..][..width as usize];
    let places = (0..width).map(|x| f64::from(x) + 0.5);
    let lit = || places.clone().zip(row.iter().map(|pixel| light(pixel[1])));
    let sum: f64 = lit().map(|(_, light)| light).sum();
    let middle = lit().map(|(x, light)| x * light).sum::<f64>() / sum;
    let spread = lit().map(|(x, light)| (x - middle).powi(2) * light);
    [sum, middle, spread.sum::<f64>() / sum]
}

#[test]
fn what_moves_is_blurred_as_far_as_it_goes_while_the_shutter_is_open() {
    let (device, queue) = gpu();
    let shown = |camera: &str, shutter, number| {
        let order = Order {
            camera: Some(camera.into()),
            shutter,
            ..order()
        };
        let mut studio = Studio::open(&order, device, queue).unwrap();
        spread(&studio.picture(number, 0.0).unwrap(), 32)
    };
    let sharp = shown("/Side", Some(0.0), 1);
    for (camera, shutter, number, middle, way) in [
        ("/Side", Some(0.0), 0, 8.0, 0.0),
        ("/Side", Some(0.0), 2, 24.0, 0.0),
        // Half of the 8 pixels, unless somebody says more.
        ("/Side", None, 1, 16.0, 4.0),
        ("/Side", Some(1.0), 1, 16.0, 8.0),
        // This one's shutter opens at the frame and closes at the next one, but it goes along.
        ("/Along", None, 0, 16.0, 0.0),
    ] {
        let [sum, at, spread] = shown(camera, shutter, number);
        let what = format!("{camera} {shutter:?} {number}: {sum} at {at}, {spread}");
        // 10 pixels with half the light, however they are spread.
        assert!((sum - 5.0).abs() < 0.1, "{what}");
        assert!((at - middle).abs() < 0.05, "{what}");
        // Anything that moves evenly spreads by a twelfth of the square of its way.
        assert!(
            (spread - sharp[2] - way * way / 12.0).abs() < 0.15,
            "{what}"
        );
    }
}

#[test]
fn a_film_has_all_its_pictures() {
    let folder = Temporary::new("pictures");
    let order = Order {
        film: folder.0.join("film"),
        ..order()
    };
    let mut news = Vec::new();
    // It takes the only camera that there is first.
    make(&order, &mut |what| news.push(what)).unwrap();
    assert_eq!(news, [1, 2, 3].map(|count| News::Done(count, 3)));
    for (number, middle) in [(1, 8.0), (2, 16.0), (3, 24.0)] {
        let picture = order.film.join(format!("{number:04}.png"));
        let picture = image::open(picture).unwrap().into_rgba8();
        assert_eq!(picture.dimensions(), (32, 18));
        // At the ends nothing moves before the first frame and after the last one.
        let [_, at, _] = spread(picture.as_raw(), 32);
        assert!((at - middle).abs() < 0.6, "{number}: {at}");
    }
    assert_eq!(order.film.read_dir().unwrap().count(), 3);

    // Nobody loses a film by making another one.
    let again = make(&order, &mut |_| panic!("there is nothing to tell"));
    assert!(matches!(again, Err(Error::NotEmpty(_))), "{again:?}");
}

/// What comes later is no secret either.
#[test]
fn a_film_tells_once_what_it_does_not_show() {
    let folder = Temporary::new("news");
    let order = Order {
        scene: DAWN.into(),
        film: folder.0.join("film"),
        samples: 1,
        ..order()
    };
    let mut news = Vec::new();
    make(&order, &mut |what| news.push(what)).unwrap();
    assert_eq!(news, [1, 2, 3].map(|count| News::Done(count, 3)));

    // Remove only the widths. Hold the last frame for one more picture to check that
    // the warning arrives when the strand appears and does not repeat.
    let scene = folder.0.join("no-widths.usda");
    let dawn = std::fs::read_to_string(DAWN).unwrap();
    let widths = "float[] widths = [0.1, 0.1]";
    assert!(dawn.contains(widths));
    std::fs::write(&scene, dawn.replace(widths, "")).unwrap();
    let without = Order {
        scene,
        film: folder.0.join("without"),
        last_frame: Some(3.0),
        ..order
    };
    news.clear();
    make(&without, &mut |what| news.push(what)).unwrap();
    let [
        News::Done(1, 4),
        News::Done(2, 4),
        News::Missing(reason),
        News::Done(3, 4),
        News::Done(4, 4),
    ] = &news[..]
    else {
        panic!("{news:?}");
    };
    assert_eq!(reason.place(), "/Hair");
    assert_eq!(
        reason.what,
        "Its basis curves are left out: there are no widths."
    );
}

/// The scene of [`order`], but its first camera only has a picture in the middle one of its frames.
fn with_a_blind_camera(folder: &Temporary) -> PathBuf {
    let text = std::fs::read_to_string(order().scene).unwrap();
    let sees = "float horizontalAperture = 16";
    assert!(text.contains(sees));
    let blinks = "float horizontalAperture.timeSamples = { 0: 0, 1: 16, 2: 0 }";
    let scene = folder.0.join("blind.usda");
    std::fs::write(&scene, text.replacen(sees, blinks, 1)).unwrap();
    scene
}

#[test]
fn the_first_frame_of_the_film_counts_and_not_that_of_the_file() {
    let folder = Temporary::new("later");
    let scene = with_a_blind_camera(&folder);
    let (device, queue) = gpu();
    for (first_frame, right) in [(None, "/Along"), (Some(1.0), "/Side")] {
        let order = Order {
            scene: scene.clone(),
            first_frame,
            ..order()
        };
        let studio = Studio::open(&order, device, queue).unwrap();
        assert!(matches!(studio.view, Looks::Through(camera) if camera == right));
    }
}

#[test]
fn a_film_that_has_to_stop_keeps_its_pictures() {
    if !has_ffmpeg() {
        return;
    }
    let folder = Temporary::new("stops");
    let order = Order {
        scene: with_a_blind_camera(&folder),
        film: folder.0.join("film.mp4"),
        first_frame: Some(1.0),
        shutter: Some(0.0),
        samples: 1,
        ..order()
    };
    let mut news = Vec::new();
    let error = make(&order, &mut |what| news.push(what)).unwrap_err();
    assert_eq!(news, [News::Done(1, 2)]);
    let there = folder.0.join("film.unfinished.mp4");
    let said = format!(
        "the camera `/Side` has no picture at frame 2. What there is of the film is in `{}`",
        there.display()
    );
    assert_eq!(error.to_string(), said);
    assert_eq!(read_video(&there).len(), 4 * 32 * 18);
    assert!(!order.film.exists());
}

/// Nobody knows in the first picture what comes.
#[test]
fn the_bright_pictures_decide_how_bright_a_film_is() {
    let folder = Temporary::new("exposure");
    let dawn = std::fs::read_to_string(DAWN).unwrap();
    let (device, queue) = gpu();
    // The wall gives back all light, and 0.8 is almost white.
    for (light, last_frame, right) in [
        ("1: 0, 2: 0.05", 2, 4.0),
        ("0: 0.1, 19: 0.1, 20: 0.4, 40: 0.4", 40, 1.0),
        // This is a flash.
        ("0: 0.4, 29: 0.4, 30: 9, 31: 0.4, 40: 0.4", 40, 1.0),
        ("0: 0, 40: 0", 40, 0.0),
    ] {
        let scene = folder.0.join("light.usda");
        let changed = [
            ("1: 0,\n        2: 0.05,", light.to_owned()),
            ("endTimeCode = 2", format!("endTimeCode = {last_frame}")),
        ];
        let text = changed.iter().fold(dawn.clone(), |text, (old, new)| {
            assert!(text.contains(old), "{old}");
            text.replace(old, new)
        });
        std::fs::write(&scene, text).unwrap();
        let order = Order {
            scene,
            exposure: None,
            ..order()
        };
        let mut studio = Studio::open(&order, device, queue).unwrap();
        assert_eq!(studio.exposure, None);
        let exposure = studio.fitting_exposure().unwrap();
        assert!((exposure - right).abs() < 0.11, "{light}: {exposure}");
    }
}

/// The tubes of this one are so thin that they count for more in a small picture.
#[test]
fn a_large_film_is_as_bright_as_a_small_one() {
    let (device, queue) = gpu();
    let [small, large] = [uvec2(480, 270), uvec2(1920, 1080)].map(|size| {
        let order = Order {
            scene: fixture("n3/neon.usda"),
            size: Some(size),
            first_frame: Some(1.0),
            last_frame: Some(1.0),
            exposure: None,
            ..order()
        };
        let mut studio = Studio::open(&order, device, queue).unwrap();
        studio.fitting_exposure().unwrap()
    });
    assert_eq!(small, large);
}

#[test]
fn a_film_is_as_bright_as_somebody_wants() {
    let folder = Temporary::new("bright");
    let films = [None, Some(3.0)].map(|exposure| {
        let order = Order {
            scene: DAWN.into(),
            film: folder.0.join(format!("{exposure:?}")),
            shutter: Some(0.0),
            samples: 4,
            exposure,
            ..order()
        };
        let mut told = None;
        let mut tell = |news| {
            if let News::Exposure(exposure) = news {
                told = Some(exposure);
            }
        };
        make(&order, &mut tell).unwrap();
        let brightest = [1, 2, 3].map(|number| {
            let picture = order.film.join(format!("{number:04}.png"));
            let picture = image::open(picture).unwrap().into_rgba8();
            picture.pixels().map(|pixel| pixel[1]).max().unwrap()
        });
        (told, brightest)
    });
    // Half a step up or down is there against visible steps.
    for (_, brightest) in &films {
        assert!(
            brightest[..2].iter().all(|green| *green <= 1),
            "{brightest:?}"
        );
    }
    let [(fitting, [.., white]), (nothing, [.., gray])] = films;
    assert!((fitting.unwrap() - 4.0_f32).abs() < 0.11, "{fitting:?}");
    assert_eq!(nothing, None);
    assert!((225..240).contains(&white), "{white}");
    // Half as much light.
    assert!((165..180).contains(&gray), "{gray}");
}

/// Not every computer can make videos, but everyone gets to know it.
#[test]
fn a_video_is_there_when_it_is_whole() {
    let folder = Temporary::new("video");
    let film = folder.0.join("film.mp4");
    std::fs::write(&film, "an older one").unwrap();
    let size = uvec2(32, 18);
    let reel = Reel::open(&film, size, 10.0);
    if !has_ffmpeg() {
        let why = reel.unwrap_err().to_string();
        assert!(why.contains("brew install ffmpeg"), "{why}");
        assert_eq!(std::fs::read(&film).unwrap(), b"an older one");
        assert_eq!(folder.0.read_dir().unwrap().count(), 1);
        return;
    }
    // Somebody stopped before the first picture, so everything is as before.
    drop(reel);
    assert_eq!(std::fs::read(&film).unwrap(), b"an older one");
    assert_eq!(folder.0.read_dir().unwrap().count(), 1);

    let mut reel = Reel::open(&film, size, 10.0).unwrap();
    let [red, blue] = [[255, 0, 0, 0], [0, 0, 255, 0]].map(|color: [u8; 4]| color.repeat(32 * 18));
    for picture in [&red, &red, &blue] {
        reel.add(picture).unwrap();
    }
    reel.finish().unwrap();
    assert_eq!(folder.0.read_dir().unwrap().count(), 1);
    let shown = read_video(&film);
    let shown = shown.as_chunks::<4>().0;
    assert_eq!(shown.len(), 3 * 32 * 18);
    let colors = std::process::Command::new("ffprobe")
        .args(["-v", "error", "-of", "csv=p=0", "-show_entries"])
        .arg("stream=color_range,color_space,color_transfer,color_primaries")
        .arg(&film)
        .output()
        .unwrap();
    let colors = String::from_utf8(colors.stdout).unwrap();
    assert_eq!(colors.trim(), "tv,bt709,iec61966-2-1,bt709");
    for (picture, right) in shown.chunks(32 * 18).zip([&red, &red, &blue]) {
        for (shown, right) in picture.iter().zip(right.as_chunks::<4>().0) {
            let is_close = (0..3).all(|i| shown[i].abs_diff(right[i]) <= 6);
            assert!(is_close, "{shown:?}, not {right:?}");
        }
    }
}

#[test]
fn what_cannot_be_written_is_known_before_the_first_picture() {
    let folder = Temporary::new("nowhere");
    let size = uvec2(32, 18);
    let ending = Reel::open(&folder.0.join("film.gif"), size, 10.0);
    assert!(matches!(ending, Err(Error::Ending(_))));
    let odd = Reel::open(&folder.0.join("film.mp4"), uvec2(31, 18), 10.0);
    assert!(matches!(odd, Err(Error::OddSize(_))));
    let nowhere = Reel::open(&folder.0.join("no/film.mp4"), size, 10.0);
    assert!(matches!(nowhere, Err(Error::File { .. })));
    assert_eq!(folder.0.read_dir().unwrap().count(), 0);
}

#[test]
fn a_folder_can_have_a_dot_in_its_name() {
    let folder = Temporary::new("dots");
    for name in ["take", "take 1.5", "take 1.5 (dark)"] {
        let mut reel = Reel::open(&folder.0.join(name), uvec2(32, 18), 10.0).unwrap();
        reel.add(&[0; 4 * 32 * 18]).unwrap();
        reel.finish().unwrap();
        assert!(folder.0.join(name).join("0001.png").exists(), "{name}");
    }
}

/// It can have taken hours, and whoever starts it again does not think of what is left of it.
#[test]
fn a_film_that_did_not_get_finished_stays_when_somebody_makes_it_again() {
    if !has_ffmpeg() {
        return;
    }
    let folder = Temporary::new("again");
    let film = folder.0.join("film.mp4");
    let make = |pictures| {
        let mut reel = Reel::open(&film, uvec2(32, 18), 10.0).unwrap();
        for _ in 0..pictures {
            reel.add(&[0; 4 * 32 * 18]).unwrap();
        }
        reel
    };
    // The first one stops, the second one is forgotten, as after a mistake in this program.
    let Error::Unfinished { is_called, .. } = make(3).stop(Error::NothingToSee) else {
        panic!("there are three pictures");
    };
    drop(make(2));
    make(1).finish().unwrap();
    let mut there: Vec<_> = (folder.0.read_dir().unwrap())
        .map(|file| file.unwrap().path())
        .collect();
    there.sort();
    let second = folder.0.join("film.unfinished-2.mp4");
    assert_eq!(there, [film, second, is_called]);
    let pictures = (there.iter()).map(|video| read_video(video).len() / (4 * 32 * 18));
    assert_eq!(pictures.collect::<Vec<_>>(), [1, 2, 3]);
}

/// The hours that it took are not lost because of its name.
#[test]
fn a_film_that_cannot_get_its_name_stays() {
    if !has_ffmpeg() {
        return;
    }
    let folder = Temporary::new("name");
    let film = folder.0.join("film.mp4");
    let mut reel = Reel::open(&film, uvec2(32, 18), 10.0).unwrap();
    reel.add(&[0; 4 * 32 * 18]).unwrap();
    // Meanwhile somebody has made a folder with this name.
    std::fs::create_dir(&film).unwrap();
    let Err(Error::Name { is_called, .. }) = reel.finish() else {
        panic!("a folder is no film");
    };
    assert_eq!(is_called, folder.0.join("film.unfinished.mp4"));
    assert!(is_called.metadata().unwrap().len() > 0);
}

#[test]
fn a_folder_that_looks_empty_is_empty() {
    let folder = Temporary::new("hidden");
    let open = || Reel::open(&folder.0, uvec2(32, 18), 10.0);
    std::fs::write(folder.0.join(".DS_Store"), "a note").unwrap();
    open().unwrap();
    std::fs::write(folder.0.join("0001.png"), "a picture").unwrap();
    assert!(matches!(open(), Err(Error::NotEmpty(_))));
}

/// All pictures of a video, four bytes for each pixel.
pub fn read_video(video: &Path) -> Vec<u8> {
    let read = std::process::Command::new("ffmpeg")
        .args(["-v", "error", "-i"])
        .arg(video)
        .args(["-f", "rawvideo", "-pix_fmt", "rgb0", "-"])
        .output()
        .unwrap();
    assert!(read.status.success(), "{read:?}");
    read.stdout
}

pub fn has_ffmpeg() -> bool {
    let version = std::process::Command::new("ffmpeg")
        .arg("-version")
        .output();
    version.is_ok()
}

#[test]
fn a_camera_that_is_not_there_is_answered_with_those_that_are() {
    let order = Order {
        camera: Some("/Front".into()),
        ..order()
    };
    let (device, queue) = gpu();
    let refused = Studio::open(&order, device, queue).err().unwrap();
    let said = "there is no camera `/Front` in the file; it has /Side, /Along";
    assert_eq!(refused.to_string(), said);
}

/// Wherever it goes until the end.
#[test]
fn without_a_camera_everything_is_in_the_film() {
    let (device, queue) = gpu();
    let mut studio = Studio::open(&order(), device, queue).unwrap();
    let all = everything(&mut studio.world, &studio.times).unwrap();
    assert!(
        all.low.abs_diff_eq(glam::dvec3(-0.65, -0.25, 0.0), 1e-6),
        "{all:?}"
    );
    assert!(
        all.high.abs_diff_eq(glam::dvec3(0.65, 0.25, 0.0), 1e-6),
        "{all:?}"
    );
    studio.view = Looks::From(View::of_everything(all));
    let lit = |picture: Vec<u8>| {
        picture
            .as_chunks::<4>()
            .0
            .iter()
            .filter(|p| p[1] > 40)
            .count()
    };
    let [first, last] = [0, 2].map(|number| lit(studio.picture(number, 0.0).unwrap()));
    assert!(
        first > 10 && first.abs_diff(last) < first / 2,
        "{first} {last}"
    );
}
