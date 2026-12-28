//! What Cycles writes down besides light, on scenes whose answers are known by hand, and
//! when a picture comes from the cache.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::sync::atomic::{AtomicUsize, Ordering};

use n3_compare::{Cycles, Error, How, Look, Request};

/// How often Blender had to start.
static DRAWN: AtomicUsize = AtomicUsize::new(0);
/// The file that holds the shapes of the scene.
static SHAPES: OnceLock<PathBuf> = OnceLock::new();

/// The scene only names the file with the shapes, so a change there must be noticed too.
const SCENE: &str = "#usda 1.0
(
    metersPerUnit = 0.01
    subLayers = [@./copies.usda@]
    upAxis = \"Y\"
)
";

fn resize_boxes(from: &str, to: &str) {
    let shapes = SHAPES.get().unwrap();
    let text = fs::read_to_string(shapes).unwrap();
    assert!(text.contains(from));
    fs::write(shapes, text.replace(from, to)).unwrap();
}

#[test]
#[ignore = "draws with Blender, a few seconds"]
fn objects_distances_and_the_cache() {
    let mut cycles = Cycles::pinned().unwrap();
    cycles.on_wait = |_| {
        DRAWN.fetch_add(1, Ordering::Relaxed);
    };
    let folder = Scratch::new("drawing");
    let shapes = SHAPES.get_or_init(|| folder.0.join("copies.usda"));
    fs::copy(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/copies.usda"),
        shapes,
    )
    .unwrap();
    let scene = folder.0.join("scene.usda");
    fs::write(&scene, SCENE).unwrap();
    let request = Request {
        size: Some([160, 80]),
        samples: 1,
        ..Request::new(&scene)
    };
    let how = How::new(Look::Fair, 0);
    let view = cycles.open(&request).unwrap();
    assert_eq!(
        view.camera, "/Scene/Camera",
        "the only camera is the one that is meant"
    );
    let drawing = cycles.draw(&view, how).unwrap();

    for row in 0..4 {
        for column in 0..8 {
            // Copy (0, 0) is in the lower left corner. Every copy has 20 by 20 pixels.
            let middle = (70 - 20 * row) * 160 + 10 + 20 * column;
            let shown = drawing.shown[middle];
            if row == 2 {
                assert_eq!(shown, 0, "row 2 is hidden");
                assert_eq!(drawing.distance[middle], f32::INFINITY);
                continue;
            }
            let object = &drawing.objects[shown as usize - 1];
            assert_eq!(object.path, format!("/Scene/Rows[{row}][{column}]"));
            // The camera is 10 units away and everything is 0.3 units deep. A ball curves
            // away a little even half a pixel beside its middle.
            let distance = f64::from(drawing.distance[middle]);
            assert!(
                (distance - 0.097).abs() < 0.000_03,
                "{distance} m to {}",
                object.path
            );
        }
    }
    let gap = 70 * 160 + 20;
    assert_eq!(drawing.shown[gap], 0, "nothing between two copies");
    let notes: Vec<_> = drawing
        .notes
        .iter()
        .map(|n| (n.text.as_str(), n.paths.len()))
        .collect();
    assert_eq!(notes, [("The widths do not match the curves.", 1)]);

    // The same request again comes from the cache, another one does not.
    let drawn = || DRAWN.load(Ordering::Relaxed);
    let before = drawn();
    let same = cycles.draw(&cycles.open(&request).unwrap(), how).unwrap();
    assert_eq!((same.folder, drawn()), (drawing.folder.clone(), before));
    let other = cycles.draw(&view, How::new(Look::Fair, 1)).unwrap();
    assert_ne!(other.folder, drawing.folder);

    // A scene that changed is never compared with what it was before.
    resize_boxes("size = 0.6", "size = 0.5");
    assert!(matches!(
        cycles.draw(&view, how),
        Err(Error::SceneChanged(_))
    ));
    let view = cycles.open(&request).unwrap();
    let changed = cycles.draw(&view, how).unwrap();
    assert_ne!(changed.folder, drawing.folder);

    // Nor is a picture kept when the scene changes just before Blender reads it.
    cycles.on_wait = |_| resize_boxes("size = 0.5", "size = 0.4");
    let late = How::new(Look::Fair, 2);
    assert!(matches!(
        cycles.draw(&view, late),
        Err(Error::SceneChanged(_))
    ));
    resize_boxes("size = 0.4", "size = 0.5");
    cycles.on_wait = |_| {
        DRAWN.fetch_add(1, Ordering::Relaxed);
    };
    let before = drawn();
    let again = cycles.draw(&view, late).unwrap();
    assert_eq!(
        drawn(),
        before + 1,
        "the picture of the other scene was kept"
    );

    for drawing in [drawing, other, changed, again] {
        fs::remove_dir_all(drawing.folder).unwrap(); // its scene is gone after this test
    }
}

/// Each line of this test stands for a rule of USD that the scene reading once had wrong.
#[test]
#[ignore = "draws with Blender, a few seconds"]
fn planes_faces_prototypes_and_the_space_of_the_camera() {
    let cycles = Cycles::pinned().unwrap();
    let scene = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/shapes.usda");
    let view = cycles.open(&Request {
        size: Some([160, 80]),
        samples: 16,
        ..Request::new(scene)
    });
    let drawing = cycles
        .draw(&view.unwrap(), How::new(Look::Fair, 0))
        .unwrap();
    let at = |x: f64, y: f64| (40.0 - 20.0 * y) as usize * 160 + (80.0 + 20.0 * x) as usize;
    let shows = |x, y| match drawing.shown[at(x, y)] {
        0 => "nothing",
        number => &drawing.objects[number as usize - 1].path,
    };

    for (x, name) in [(-2.5, "PlaneX"), (0.0, "PlaneY"), (2.5, "PlaneZ")] {
        let path = format!("/Scene/{name}");
        assert_eq!(shows(x - 0.7, 1.2), path, "the width of {name} runs across");
        assert_eq!(shows(x, 1.6), "nothing", "the length of {name} runs up");
        let distance = drawing.distance[at(x, 1.2)];
        assert!((distance - 0.1).abs() < 1e-5, "{distance} m to {name}");
    }

    let unseen = [(-1.0, "too near"), (0.0, "too far"), (1.0, "a guide")];
    for (x, why) in unseen {
        assert_eq!(shows(x, 0.0), "nothing", "it is {why}");
        // The sky has a brightness of one, and one step of exposure doubles it.
        assert_eq!(drawing.picture.pixels()[at(x, 0.0)], [2.0; 3]);
    }

    for (x, name) in [(-3.0, "ColorPerFace"), (0.0, "ColorPerCorner")] {
        let halves = [x + 0.5, x + 1.5].map(|x| {
            assert_eq!(shows(x, -1.2), format!("/Scene/{name}"));
            drawing.picture.pixels()[at(x, -1.2)].map(|light| light > 0.1)
        });
        let (red, blue) = ([true, false, false], [false, false, true]);
        assert_eq!(halves, [red, blue], "each face of {name} has its own color");
    }
    assert_eq!(shows(3.0, -1.2), "/Scene/Copies[0]");

    let notes: Vec<_> = drawing.notes.iter().map(|n| n.text.as_str()).collect();
    assert_eq!(
        notes,
        ["Some materials cannot be read; their shapes have their plain display color."]
    );
}

#[test]
#[ignore = "draws the USD brush with Blender"]
fn an_unsupported_mixture_uses_the_authored_preview() {
    let cycles = Cycles::pinned().unwrap();
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../hydra/src/stage/tests/brush.usda");
    let request = Request {
        size: Some([96, 96]),
        samples: 16,
        ..Request::new(path)
    };
    let view = cycles.open(&request).unwrap();
    let drawing = cycles.draw(&view, How::new(Look::Fair, 0)).unwrap();
    assert!(drawing.notes.iter().any(|n| {
        n.text == "An unsupported MaterialX surface uses its USD preview."
            && n.paths == ["/World/Brush"]
    }));
    // Both the round strand and the ribbon use the same blue fallback.
    let mut widths = vec![];
    for path in ["/World/Ribbon", "/World/Strand"] {
        let row = 48 * 96..49 * 96;
        let covered: Vec<_> = row
            .filter(|&i| {
                let id = drawing.shown[i];
                id != 0 && drawing.objects[id as usize - 1].path == path
            })
            .collect();
        assert!(!covered.is_empty(), "{path}");
        let [red, green, blue] = drawing.picture.pixels()[covered[covered.len() / 2]];
        assert!(
            blue > 0.8 && red < 0.2 && green < 0.2,
            "{path}: {red} {green} {blue}"
        );
        widths.push(covered.len());
    }
    // The silhouette of the round wire and the edges of the reference
    // ribbon have the same separation, to the nearest pixel at either edge.
    assert!(widths[0].abs_diff(widths[1]) <= 2, "{widths:?}");
}

/// Whoever compares pictures must know where Cycles does not draw what the scene says. There is
/// one thing in the scene for each sentence.
#[test]
#[ignore = "draws with Blender, a few seconds"]
fn what_cycles_cannot_draw_is_told() {
    let cycles = Cycles::pinned().unwrap();
    let scene = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/not-drawn.usda");
    let view = cycles.open(&Request {
        size: Some([8, 8]),
        samples: 1,
        ..Request::new(scene)
    });
    let drawing = cycles
        .draw(&view.unwrap(), How::new(Look::Fair, 0))
        .unwrap();
    let expected = [
        ("SunInView", "The sun shines but its disc is not drawn"),
        ("WiderThanHalfTheSky", "A distant light wider than half"),
        ("Oval", "A round light that is stretched to an oval"),
        ("Slanted", "A light that is stretched out of its shape"),
        ("ShowsAPicture", "A light that shows a picture shines"),
        ("ForSome", "The light setting “diffuse” is left out"),
        ("ForSome", "A light that is meant for some objects only"),
        ("Portal", "Lights of the kind PortalLight give no light"),
        ("SkyInACube", "A sky picture that is not a latitude and"),
        ("EachItsWarmth/Lamp", "A light that comes in copies"),
        ("SeeThrough", "See-through shapes without a material"),
        ("Crayons", "Colors in a color space that nobody knows"),
        ("Hair", "The widths do not match the curves"),
        ("Dust", "Points are not drawn"),
        ("TooFewCorners", "A shape whose faces and points do not fit"),
        ("CornerTwice", "A shape with broken faces"),
        ("RoundedLikeTriangles", "Shapes smoothed by the rule for"),
        ("RounderTriangles", "Triangles that ask for more smoothing"),
        ("WrongNumbers", "Normals whose number does not fit"),
        ("WrongNumbers", "Colors or picture places whose number"),
        ("NinePictures", "Blender holds at most eight sets"),
        ("Model", "A model that is meant to be shown as cards"),
        ("EachItsWarmth", "Values that each copy brings for itself"),
        ("Bottom", "Copies that are more than 7 instancers deep"),
        ("Stretched", "What the camera cuts away with extra planes"),
        ("Stretched", "A camera that is mirrored or stretched"),
    ];
    for (thing, sentence) in expected {
        let mut notes = drawing.notes.iter();
        let note = notes.find(|note| note.text.starts_with(sentence));
        let paths = &note.unwrap_or_else(|| panic!("{sentence} ...")).paths;
        assert_eq!(paths.len(), 1, "{sentence}: {paths:?}");
        assert!(paths[0].ends_with(thing), "{sentence}: {paths:?}");
    }
    assert_eq!(drawing.notes.len(), expected.len(), "{:#?}", drawing.notes);
}

/// A folder that lasts as long as the test.
struct Scratch(PathBuf);

impl Scratch {
    fn new(name: &str) -> Self {
        let path = std::env::temp_dir().join(format!("n3-compare-{name}-{}", std::process::id()));
        fs::create_dir_all(&path).unwrap();
        Self(path)
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).ok();
    }
}

#[test]
#[ignore = "draws the two nonabsorbing materials with Blender"]
fn a_white_strand_and_leaf_return_the_whole_sky() {
    let cycles = Cycles::pinned().unwrap();
    let path =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../hydra/src/stage/tests/white-fiber.usda");
    let request = Request {
        size: Some([96, 96]),
        samples: 512,
        bounces: 16,
        ..Request::new(path)
    };
    let view = cycles.open(&request).unwrap();
    let drawing = cycles.draw(&view, How::new(Look::Fair, 0)).unwrap();
    assert!(drawing.notes.is_empty(), "{:?}", drawing.notes);
    for path in ["/World/Ribbon", "/World/Strand"] {
        let mut sum = [0.; 3];
        let mut count = 0;
        for (index, &seen) in drawing.shown.iter().enumerate() {
            if seen != 0 && drawing.objects[seen as usize - 1].path == path {
                for (channel, value) in sum.iter_mut().zip(drawing.picture.pixels()[index]) {
                    *channel += f64::from(value);
                }
                count += 1;
            }
        }
        assert!(count > 0, "{path}");
        let mean = sum.map(|c| c / f64::from(count));
        // Cycles also samples the dome as a direct light. Allow 1% for
        // sampling noise on the few hundred pixels across each shape.
        assert!(
            mean.iter().all(|v| (v - 1.).abs() < 0.01),
            "{path}: {mean:?}"
        );
    }
}
