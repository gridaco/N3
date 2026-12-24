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
    assert_eq!(notes, [("Curves are not drawn.", 1)]);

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
