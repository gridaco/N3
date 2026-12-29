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
fn follow_the_light_through_glass() {
    let capture = std::env::var_os("N3_INSPECTOR_CAPTURE").map(PathBuf::from);
    for (scene, camera, name) in [
        ("n3/drink-moves.usda", "/World/Camera", "drink"),
        ("n3/glass-moves.usda", "/Glass/Camera", "glass"),
    ] {
        let mut window = TestWindow::open(scene);
        if let Some(folder) = &capture {
            std::fs::create_dir_all(folder).unwrap();
            window.target = Target::new(WINDOW);
        }
        window.settle(4);
        let view = |window: &TestWindow| {
            let size = window.app.canvas.as_ref().unwrap().size();
            window.app.view.camera(size)
        };
        let first = view(&window);
        assert_eq!(window.app.camera.as_deref(), Some(camera));
        if name == "drink" {
            let lens = first.lens.unwrap();
            assert!((lens.radius - 0.0125).abs() < 1e-6);
            assert!((lens.focus - 0.41).abs() < 1e-6);
        }
        // Play also changes the controls at the edge of the window. Count
        // only pixels of the scene when checking for a new picture.
        let picture = |window: &TestWindow| {
            let [left, top, width, height] = window.app.area.map(|v| v as usize);
            window
                .target
                .read()
                .chunks_exact(window.target.view.texture().width() as usize)
                .skip(top)
                .take(height)
                .flat_map(|row| &row[left..left + width])
                .copied()
                .collect::<Vec<_>>()
        };
        let start = picture(&window);
        window.click(window.text("Play"));
        let mut changed = false;
        for _ in 0..26 {
            window.frame([]);
            let now = view(&window);
            assert_eq!(now.lens, first.lens);
            let canvas = window.app.canvas.as_ref().unwrap();
            if !changed && now != first && canvas.shows(&now) && !canvas.is_sharp() {
                assert_ne!(picture(&window), start);
                changed = true;
            }
        }
        assert!(
            changed,
            "the window never showed a quick picture of {scene}"
        );
        snapshot(&window, &capture, &format!("{name}-moving.png"));
        window.click(window.text("Pause"));
        let stopped = window.app.player.as_ref().unwrap().frame();
        assert!((8.0..18.0).contains(&stopped), "{stopped}");
        window.settle(8);
        window.text("Play");
        assert_eq!(window.app.world.as_ref().unwrap().frame(), Some(stopped));
        assert_eq!(window.app.camera.as_deref(), Some(camera));
        let last = view(&window);
        assert_eq!(last.lens, first.lens);
        assert!(last.to_world.translation.x > first.to_world.translation.x);
        let canvas = window.app.canvas.as_ref().unwrap();
        assert!(canvas.is_sharp() && canvas.shows(&last));
        assert_eq!(canvas.full().unwrap().camera(), &last);
        assert_eq!(canvas.problems().next(), None);
        snapshot(&window, &capture, &format!("{name}-paused.png"));
    }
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

fn turn_at(window: &mut TestWindow, at: egui::Pos2) {
    use crate::view::Axis;
    let angle = window.app.view.angle();
    let expected = Axis::nearest(&window.app.view);
    let scale = window.app.view.pixel(window.app.size());
    window.key(Modifiers::NONE, Key::Period);
    window.frames(3);
    assert_eq!(window.app.nav.plane, Some(expected));
    window.frames(6);
    assert!(window.app.view.parallel());
    assert!((window.app.view.pixel(window.app.size()) / scale - 1.).abs() < 1e-5);
    if window.recording.is_some() {
        window.frames(30)
    }
    window.key(Modifiers::NONE, Key::Num6);
    window.frames(10);
    if window.recording.is_some() {
        window.frames(30)
    }
    assert_eq!(window.app.nav.plane, Some(Axis::Top));
    window.frame([Event::PointerMoved(at), Event::Zoom(1.25)]);
    let pan = |pressed| Event::Key {
        key: Key::Space,
        physical_key: None,
        pressed,
        repeat: false,
        modifiers: Modifiers::NONE,
    };
    window.frame([pan(true)]);
    window.drag(at, vec2(19., -23.));
    window.frame([pan(false)]);
    if window.recording.is_some() {
        window.frames(30)
    }
    let center = window.app.view.center();
    window.key(Modifiers::NONE, Key::Period);
    window.frames(10);
    assert!(angle.dot(window.app.view.angle()).abs() > 1. - 1e-9);
    assert!(!window.app.view.parallel());
    assert!(center.abs_diff_eq(window.app.view.center(), 1e-8));
    assert!((window.app.view.pixel(window.app.size()) / scale - 0.8).abs() < 1e-5);
}

#[test]
fn frame_the_box_and_return_from_above() {
    let mut window = TestWindow::open(ROOM);
    window.target = Target::new(WINDOW);
    window.settle(2);
    let picked = window.middle_of(BOX);
    window.click(picked);
    window.drag(picked, vec2(23., -35.));
    window.key(Modifiers::SHIFT, Key::Num2);
    let target = window.app.view.center();
    assert_eq!(selected(&window), Some(BOX));
    let middle = pos2(620., 380.);
    turn_at(&mut window, middle);
    assert!(!target.abs_diff_eq(window.app.view.center(), 1e-6));
    window.key(Modifiers::SHIFT, Key::Num2);
    assert!(target.abs_diff_eq(window.app.view.center(), 1e-6));
    assert!(window.app.camera.is_none());
    window.settle(2);
    assert_eq!(window.thing_at(middle).as_deref(), Some(BOX));
}

/// The large external fixture is not a dependency of the normal test suite.
#[test]
#[ignore = "just fixtures chess-set"]
fn inspect_a_chess_piece() {
    let capture = std::env::var_os("N3_CHESS_CAPTURE").map(PathBuf::from);
    let mut window = TestWindow::open("n3/chess-set.usda");
    window.target = Target::new(WINDOW);
    window.settle(8);
    assert_eq!(window.app.camera.as_deref(), Some("/Table/Camera"));
    let start = window.app.view.camera(window.app.size());
    if let Some(folder) = &capture {
        std::fs::create_dir_all(folder).unwrap();
        window.recording = Some(std::fs::File::create(folder.join("turn.rgb")).unwrap());
        window.frames(24);
    }
    let middle = pos2(620., 380.);
    window.drag(middle, vec2(27., 5.));
    window.settle(3);
    let path = "/Table/ChessSet/Black/Pawns[0]";
    let pawn = window.middle_of(path);
    window.click(pawn);
    window.settle(4);
    assert_eq!(selected(&window), Some(path));
    if capture.is_some() {
        window.frames(20)
    }
    snapshot(&window, &capture, "pick.png");
    window.key(Modifiers::SHIFT, Key::Num2);
    window.settle(12);
    if capture.is_some() {
        window.frames(30)
    }
    snapshot(&window, &capture, "framed.png");
    let center = window.app.view.center();
    assert!((center.x + 0.03125).abs() < 0.0001, "{center:?}");
    turn_at(&mut window, middle);
    let free = window.app.view;
    window.key(Modifiers::NONE, Key::Slash);
    window.settle(8);
    assert!(window.app.local.is_some());
    assert_eq!(window.app.selected.as_ref().unwrap().parts.len(), 2);
    assert!(window.shows(|p| p == path));
    assert!(!window.shows(|p| p != path));
    window.key(Modifiers::NONE, Key::Num2);
    window.frames(10);
    window.key(Modifiers::SHIFT, Key::R);
    window.settle(12);
    window.text("mm");
    let span = window.app.selected.as_ref().unwrap().spans[0];
    let width = (span.high.x - span.low.x) * 1000.;
    eprintln!("pawn body and top, evaluated bounds in mm: {width:.4}");
    assert!((width - 42.0305).abs() < 0.005, "{span:?}");
    window.text("42.03 mm");
    if capture.is_some() {
        window.frames(45);
    }
    snapshot(&window, &capture, "rulers.png");
    window.key(Modifiers::NONE, Key::Num6);
    window.frames(12);
    window.settle(6);
    assert!(window.app.rulers_visible());
    if capture.is_some() {
        window.frames(35);
    }
    snapshot(&window, &capture, "top.png");
    window.key(Modifiers::NONE, Key::Slash);
    window.settle(4);
    assert_eq!(window.app.view, free);
    assert_eq!(selected(&window), Some(path));
    assert!(window.app.local.is_none());
    window.key(Modifiers::SHIFT, Key::Num2);
    window.settle(8);
    assert_eq!(selected(&window), Some(path));
    assert!(center.abs_diff_eq(window.app.view.center(), 1e-6));
    assert!(window.app.camera.is_none());
    if capture.is_some() {
        window.frames(25)
    }
    snapshot(&window, &capture, "return.png");
    window.click(window.text("Free"));
    window.frames(2);
    // The first camera label also appears in the tree. Use the list on the right.
    let at = window
        .app
        .texts
        .iter()
        .find(|(text, rect)| text == "Camera" && rect.center().x > 1000. && rect.top() > 30.)
        .unwrap()
        .1
        .center();
    window.click(at);
    window.settle(8);
    assert_eq!(window.app.view.camera(window.app.size()), start);
    if capture.is_some() {
        window.frames(25)
    }
}
