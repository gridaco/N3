use std::path::Path;

use glam::uvec2;

use super::*;
use crate::testing::{DAWN, gpu};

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
struct Temporary(PathBuf);

impl Temporary {
    fn new(name: &str) -> Self {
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
        spread(&studio.picture(number).unwrap(), 32)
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
    let [
        News::Done(1, 3),
        News::Done(2, 3),
        News::Missing(reason),
        News::Done(3, 3),
    ] = &news[..]
    else {
        panic!("{news:?}");
    };
    assert_eq!(reason.place(), "/Hair");
}

#[test]
fn a_film_that_begins_in_the_dark_gets_its_exposure_with_the_light() {
    let order = Order {
        scene: DAWN.into(),
        shutter: Some(0.0),
        samples: 4,
        exposure: None,
        ..order()
    };
    let (device, queue) = gpu();
    let mut studio = Studio::open(&order, device, queue).unwrap();
    let mut brightest = |number| {
        let picture = studio.picture(number).unwrap();
        let pixels = picture.as_chunks::<4>().0.iter();
        (pixels.map(|pixel| pixel[1]).max().unwrap(), studio.exposure)
    };
    // Half a step up or down is there against visible steps.
    for number in [0, 1] {
        let (green, exposure) = brightest(number);
        assert!(green <= 1 && exposure.is_none(), "{green} {exposure:?}");
    }
    // The wall gives back all light, and now that is 0.05. 16 times as much is almost white.
    let (green, exposure) = brightest(2);
    assert!((225..240).contains(&green), "{green}");
    assert!((exposure.unwrap() - 4.0).abs() < 0.2, "{exposure:?}");
    // From now on it stays the same.
    assert_eq!(brightest(1).1, exposure);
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
    let mut reel = reel.unwrap();
    let [red, blue] = [[255, 0, 0, 0], [0, 0, 255, 0]].map(|color: [u8; 4]| color.repeat(32 * 18));
    reel.add(&red).unwrap();
    drop(reel);
    // Somebody stopped, so everything is as before.
    assert_eq!(std::fs::read(&film).unwrap(), b"an older one");
    assert_eq!(folder.0.read_dir().unwrap().count(), 1);

    let mut reel = Reel::open(&film, size, 10.0).unwrap();
    for picture in [&red, &red, &blue] {
        reel.add(picture).unwrap();
    }
    reel.finish().unwrap();
    assert_eq!(folder.0.read_dir().unwrap().count(), 1);
    let read = std::process::Command::new("ffmpeg")
        .args(["-v", "error", "-i"])
        .arg(&film)
        .args(["-f", "rawvideo", "-pix_fmt", "rgb0", "-"])
        .output()
        .unwrap();
    assert!(read.status.success(), "{read:?}");
    let shown = read.stdout.as_chunks::<4>().0;
    assert_eq!(shown.len(), 3 * 32 * 18);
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

fn has_ffmpeg() -> bool {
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
    let [first, last] = [0, 2].map(|number| lit(studio.picture(number).unwrap()));
    assert!(
        first > 10 && first.abs_diff(last) < first / 2,
        "{first} {last}"
    );
}
