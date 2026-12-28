//! Replay the inspector guide. With N3_INSPECTOR_CAPTURE, keep the actual offscreen
//! window as a still and a 60 Hz RGB stream, including every intermediate frame.

use super::*;

const WINDOW: UVec2 = uvec2(1280, 760);

fn snapshot(window: &TestWindow, directory: &Option<PathBuf>, name: &str) {
    if let Some(directory) = directory {
        let frame = window.target.read();
        image::save_buffer(
            directory.join(name),
            bytemuck::cast_slice(&frame),
            WINDOW.x,
            WINDOW.y,
            image::ExtendedColorType::Rgb8,
        )
        .unwrap();
    }
}

#[test]
fn inspect_room_moving() {
    let capture = std::env::var_os("N3_INSPECTOR_CAPTURE").map(PathBuf::from);
    // Exercise the same two files in the checkout or beside a moved executable.
    crate::bundle::locate().unwrap();
    let scenes = crate::bundle::samples().unwrap_or_else(|| fixture("n3"));
    let mut window = TestWindow::open(scenes.join("artwork.usda").to_str().unwrap());
    window.app.samples = Some(scenes);
    window.target = Target::new(WINDOW);
    window.settle(16);
    window.text("artwork.usda");
    if let Some(folder) = &capture {
        std::fs::create_dir_all(folder).unwrap();
        window.recording = Some(std::fs::File::create(folder.join("guide.rgb")).unwrap());
        window.frames(48);
    }
    snapshot(&window, &capture, "artwork.png");
    window.click(window.text("Room Moving"));
    window.frames(2);
    window.settle(16);
    window.text("room-moves.usda");
    window.click(window.text("ShortBox"));
    window.settle(24);
    assert_eq!(selected(&window), Some(BOX));
    window.text("0.6000 m");
    if capture.is_some() {
        window.frames(48);
    }
    snapshot(&window, &capture, "inspector.png");
    let from = window.middle_of(BOX);
    window.click(window.text("Play"));
    window.frames(36);
    window.click(window.text("Pause"));
    window.settle(8);
    assert!(window.middle_of(BOX).x < from.x);
    if capture.is_some() {
        window.frames(36);
    }
    let rail = window.text("Play") + vec2(140.0, 0.0);
    window.drag(rail, vec2(900.0, 0.0));
    window.settle(24);
    window.text("-0.2000 m");
    assert_eq!(window.app.world.as_ref().unwrap().frame(), Some(24.0));
    assert_eq!(selected(&window), Some(BOX));
    assert!(window.app.world.as_ref().unwrap().missing().is_empty());
    assert!(window.app.can_render());
    if capture.is_some() {
        window.frames(60);
    }
    snapshot(&window, &capture, "last.png");
}

#[test]
fn inspect_a_strand() {
    let capture = std::env::var_os("N3_INSPECTOR_CAPTURE").map(PathBuf::from);
    let mut window = TestWindow::open(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../hydra/src/stage/tests/brush.usda"
    ));
    window.target = Target::new(WINDOW);
    window.settle(16);
    let at = window.middle_of("/World/Strand");
    let strip = window.middle_of("/World/Ribbon");
    assert!(at.x < strip.x);
    window.click(at);
    window.settle(8);
    assert_eq!(selected(&window), Some("/World/Strand"));
    window.text("BasisCurves");
    assert!(!window.app.selected.as_ref().unwrap().parts.is_empty());
    assert!(window.app.can_render());
    snapshot(&window, &capture, "strand.png");
    window.dropped = Some(fixture(CORNER));
    window.frames(2);
    window.settle(1);
    window.text("Its basis curves are left out: there are no widths.");
    window.text("/Corner/Hair");
    window.click(window.text("Show all"));
    window.settle(4);
    window.click(window.text("Hair"));
    window.settle(4);
    assert_eq!(selected(&window), Some("/Corner/Hair"));
    assert!(window.app.selected.as_ref().unwrap().parts.is_empty());
    window.text("BasisCurves");
    window.text("curveVertexCounts");
    snapshot(&window, &capture, "unsupported.png");
}

/// Open only study layers that were explicitly prepared. Exercise the
/// inspector's production picking and report in addition to the live API.
#[test]
#[ignore = "needs a local run from just engine strands"]
fn inspect_study() {
    let root = PathBuf::from(std::env::var_os("N3_CALLER").unwrap())
        .join(std::env::var_os("N3_STRANDS_STUDY").unwrap());
    let fur = "/root/highland_cattle_surface/Fur___Highland_Cattle/Curves";
    let cases: [(&str, &[&str], &str); 6] = [
        ("fern_02", &["/fern_02/fern_02_b/Plane_024"], ""),
        (
            "potted_plant_02",
            &["/potted_plant_02/potted_plant_02_leaves/Circle_001"],
            "",
        ),
        (
            "dandelion_01",
            &["/dandelion_01/dandelion_01_a_LOD0/Plane_023"],
            "Its subsurface material needs a closed surface.",
        ),
        (
            "ship_pinnace",
            &[
                "/ship_pinnace/rig_ship_pinnace/cur_anchor_rope_L/BezierCurve",
                "/ship_pinnace/rig_ship_pinnace/cur_anchor_rope_R/BezierCurve_001",
            ],
            "It does not say which bones hold it",
        ),
        ("blend-fur", &[fur], ""),
        ("blend-fur/fiber", &[fur], ""),
    ];
    let mut count = 0;
    for (name, paths, warning) in cases {
        let folder = root.join(name);
        if !folder.is_dir() {
            continue;
        }
        eprintln!("Opening {name}");
        let file = folder.join("scene.usdc");
        let mut window = TestWindow::open(file.to_str().unwrap());
        window.target = Target::new(WINDOW);
        window.settle(8);
        if warning.is_empty() {
            window.text("No rendering issues reported.");
        } else {
            window.text("Not shown");
            window.text(warning);
        }
        for (index, &path) in paths.iter().enumerate() {
            let at = window.middle_of(path);
            window.click(at);
            window.settle(8);
            assert_eq!(selected(&window), Some(path));
            assert!(!window.app.selected.as_ref().unwrap().parts.is_empty());
            snapshot(
                &window,
                &Some(folder.clone()),
                &format!("inspector-{index}.png"),
            );
            count += 1;
        }
    }
    assert_ne!(count, 0, "no study layers in {}", root.display());
}
