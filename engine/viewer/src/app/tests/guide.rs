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
    let isolated = window.app.view;
    let same = window.app.canvas.as_ref().unwrap().edition();
    shade(&mut window, vec2(80., 0.), n3_render::Shading::Solid);
    if capture.is_some() {
        window.frames(32);
    }
    snapshot(&window, &capture, "pawn-solid.png");
    shade(&mut window, vec2(-80., 0.), n3_render::Shading::Wireframe);
    assert_eq!(window.app.display.wires.as_ref().unwrap().status(), None);
    if capture.is_some() {
        window.frames(32);
    }
    snapshot(&window, &capture, "pawn-wire.png");
    shade(&mut window, vec2(0., 80.), n3_render::Shading::Rendered);
    assert_eq!(window.app.view, isolated);
    assert_eq!(window.app.canvas.as_ref().unwrap().edition(), same);
    assert_eq!(selected(&window), Some(path));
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
    window.key(Modifiers::NONE, Key::Enter);
    window.frames(3);
    let mesh = window
        .app
        .vertices
        .as_ref()
        .unwrap_or_else(|| panic!("no source mesh: {:?}", window.app.notice));
    eprintln!(
        "inspecting {} at {}, {} control points",
        mesh.source.prim,
        mesh.source.path,
        mesh.source.points.len()
    );
    assert_eq!(mesh.source.path, format!("{path}/Geom_Body/Render"));
    assert_eq!(
        mesh.source.prim,
        "/Table/ChessSet/Black/Pawns/Pawn/Geom_Body/Render"
    );
    assert_eq!(mesh.source.points.len(), 21354);
    assert_eq!(mesh.source.copy_id, Some(0));
    let positions = (0..mesh.source.points.len() as u32).map(|id| mesh.position(id));
    let (lo, hi) = positions.fold((DVec3::MAX, DVec3::MIN), |(lo, hi), p| {
        (lo.min(p), hi.max(p))
    });
    let width = (hi.x - lo.x) * 1000.;
    eprintln!(
        "source body spans {:.5} mm to {:.5} mm",
        lo.x * 1000.,
        hi.x * 1000.
    );
    assert!((width - 42.08).abs() < 0.002, "{lo:?} {hi:?}");
    assert_eq!(selected(&window), Some(path));
    if capture.is_some() {
        window.frames(25);
    }
    snapshot(&window, &capture, "vertices.png");
    window.click(window.text("Box"));
    window.drag(pos2(475., 600.), vec2(84., 47.));
    window.frames(3);
    assert!(!chosen(&window).is_empty());
    assert!(chosen(&window).len() < 21354);
    let count = chosen(&window).len();
    eprintln!("selected {count} source points around the foot");
    // Keep the framed piece in view as the wider, clean picture takes
    // over. Neither Local View nor a component selection is a panel.
    let pixel = window.app.view.pixel(window.app.size());
    window.key(Modifiers::COMMAND, Key::Backslash);
    window.frames(3);
    window.settle(8);
    assert!(window.app.clean);
    assert!((window.app.view.pixel(window.app.size()) / pixel - 1.).abs() < 1e-5);
    assert_eq!(window.thing_at(pos2(640., 15.)), None);
    assert_eq!(window.thing_at(pos2(640., 745.)), None);
    assert!(window.shows(|p| p == path));
    assert!(!window.shows(|p| p != path));
    if capture.is_some() {
        window.frames(32);
    }
    snapshot(&window, &capture, "clean.png");
    window.key(Modifiers::COMMAND, Key::Backslash);
    window.frames(3);
    window.settle(8);
    assert!(!window.app.clean);
    assert!(window.app.local.is_some());
    assert_eq!(selected(&window), Some(path));
    assert_eq!(chosen(&window).len(), count);
    window.key(Modifiers::SHIFT, Key::Num2);
    window.settle(8);
    if capture.is_some() {
        window.frames(35);
    }
    snapshot(&window, &capture, "base.png");
    // Inspect the other authored mesh in the very same copy.
    window.click(window.text("Geom_Body/Render"));
    window.frames(2);
    window.click(window.text("Geom_Top/Render"));
    window.frames(3);
    let part = window.app.vertices.as_ref().unwrap();
    assert!(part.selected.is_empty());
    assert_eq!(part.source.path, format!("{path}/Geom_Top/Render"));
    assert_eq!(part.source.points.len(), 1106);
    assert_eq!(selected(&window), Some(path));
    window.key(Modifiers::NONE, Key::Enter);
    window.frames(2);
    assert!(window.app.vertices.is_none());
    assert!(window.app.world.as_ref().unwrap().stage().session_empty());
    window.key(Modifiers::SHIFT, Key::Num2);
    window.settle(4);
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
    let before = std::time::Instant::now();
    shade(&mut window, vec2(-80., 0.), n3_render::Shading::Wireframe);
    let wires = window.app.display.wires.as_ref().unwrap();
    eprintln!(
        "full board edges in {:?}, status {:?}",
        before.elapsed(),
        wires.status()
    );
    if capture.is_some() {
        window.frames(28);
    }
    snapshot(&window, &capture, "board-wire.png");
    shade(&mut window, vec2(0., 80.), n3_render::Shading::Rendered);
    assert_eq!(window.app.camera.as_deref(), Some("/Table/Camera"));
    assert_eq!(window.app.view.camera(window.app.size()), start);
    if capture.is_some() {
        window.frames(28);
    }
}

const CUBE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/src/app/tests/cube.usda");

fn cube() -> TestWindow {
    let mut w = TestWindow::open(CUBE);
    w.target = Target::new(WINDOW);
    w.app.nav.duration_ms = 0;
    w.settle(4);
    w.key(Modifiers::NONE, Key::Num2);
    w.settle(4);
    let at = w.middle_of("/Cube");
    w.click(at);
    w.key(Modifiers::SHIFT, Key::Num2);
    w.settle(8);
    w.key(Modifiers::NONE, Key::Enter);
    w.frames(2);
    assert!(w.app.vertices.is_some(), "{:?}", w.app.notice);
    w.text("0 of 8 vertices");
    w.text("6 polygons · 12 display triangles");
    w
}

/// With the box fitted around a sphere of radius sqrt(3)/2, the unit
/// square in Front spans 1/sqrt(3) of the short side.
fn corners(w: &TestWindow) -> [Pos2; 4] {
    let rect = w.app.viewport_rect();
    let half = rect.width().min(rect.height()) / 3_f32.sqrt() / 2.;
    [(-1., 1.), (-1., -1.), (1., 1.), (1., -1.)]
        .map(|(x, y)| rect.center() + vec2(x * half, y * half))
}

fn chosen(w: &TestWindow) -> &[u32] {
    &w.app.vertices.as_ref().unwrap().selected
}

#[test]
fn inspect_six_source_quads() {
    let capture = std::env::var_os("N3_VERTEX_CAPTURE")
        .or_else(|| std::env::var_os("N3_INSPECTOR_CAPTURE"))
        .map(PathBuf::from);
    let mut w = cube();
    if let Some(folder) = &capture {
        std::fs::create_dir_all(folder).unwrap();
        w.recording = Some(std::fs::File::create(folder.join("cube.rgb")).unwrap());
        w.frames(20);
    }
    let [bottom_left, top_left, bottom_right, top_right] = corners(&w);
    let place = |at: Pos2| (at.y as u32 * WINDOW.x + at.x as u32) as usize;
    let center = place(w.app.viewport_rect().center());
    let initial = w.target.read();
    w.click(bottom_left);
    assert_eq!(chosen(&w), [1]);
    w.held = Modifiers::SHIFT;
    for place in [top_left, bottom_right] {
        w.click(place);
        if capture.is_some() {
            w.frames(12);
        }
    }
    assert_eq!(chosen(&w), [1, 3, 5]);
    w.frame([Event::PointerGone]);
    let three = w.target.read();
    let same = |a: [u8; 3], b: [u8; 3]| a.iter().zip(b).all(|(&x, y)| x.abs_diff(y) < 12);
    assert!(
        same(three[center], initial[center]),
        "{:?} {:?}",
        three[center],
        initial[center]
    );
    // Neither half of the face nor the diagonal has acquired an orange tint.
    for sample in [0.25, 0.5, 0.75] {
        for other in [0.25, 0.5, 0.75] {
            let at = place(
                top_left
                    + vec2(
                        (top_right.x - top_left.x) * sample,
                        (bottom_left.y - top_left.y) * other,
                    ),
            );
            assert!(
                same(three[at], initial[at]),
                "{:?} {:?}",
                three[at],
                initial[at]
            );
        }
    }
    // One selected endpoint gives a continuous color change. Both ends
    // selected give the same full orange at both ends of the bottom edge.
    let warmth = |at: Pos2| {
        (-2..=2)
            .map(|dy| {
                let [r, _, b] = three[place(at + vec2(0., dy as f32))];
                i32::from(r) - i32::from(b)
            })
            .max()
            .unwrap()
    };
    let near = warmth(top_left + vec2(30., 0.));
    let middle = warmth(top_left + vec2((top_right.x - top_left.x) / 2., 0.));
    let far = warmth(top_right - vec2(30., 0.));
    assert!(
        near > middle + 40 && middle > far + 40,
        "{near} {middle} {far}"
    );
    for point in [bottom_left + vec2(30., 0.), bottom_right - vec2(30., 0.)] {
        assert!(warmth(point) > 190);
    }
    snapshot(&w, &capture, "three.png");
    w.click(top_right);
    w.held = Modifiers::NONE;
    w.frame([Event::PointerGone]);
    assert_eq!(chosen(&w), [1, 3, 5, 7]);
    let four = w.target.read();
    assert!(
        four[center][0] > three[center][0] + 18,
        "{:?} {:?}",
        three[center],
        four[center]
    );
    snapshot(&w, &capture, "four.png");
    if capture.is_some() {
        w.frames(30);
    }
    w.click(w.text("Box"));
    let start = top_left - vec2(19., 19.);
    let by = bottom_right + vec2(19., 19.) - start;
    w.drag(start, by);
    assert_eq!(chosen(&w), [1, 3, 5, 7]);
    w.key(Modifiers::ALT, Key::Z);
    assert!(w.app.xray);
    w.click(top_right);
    assert_eq!(chosen(&w), [7]);
    w.quick_drag(start, start + by);
    assert_eq!(chosen(&w), [0, 1, 2, 3, 4, 5, 6, 7]);
    w.click(top_right);
    assert_eq!(chosen(&w), [7]);
    w.drag(start, by);
    assert_eq!(chosen(&w), [0, 1, 2, 3, 4, 5, 6, 7]);
    if capture.is_some() {
        w.frames(20);
    }
    w.key(Modifiers::ALT, Key::Z);
    w.held = Modifiers::ALT;
    w.drag(pos2(620., 360.), vec2(-80., -30.));
    w.held = Modifiers::NONE;
    w.settle(12);
    assert_eq!(chosen(&w).len(), 8);
    assert!(!w.app.xray);
    if capture.is_some() {
        w.frames(35);
    }
    // Three faces are exposed here. Only their opposite corner is hidden.
    // Count the actual projected markers too, not just retained selection.
    let picture = w.app.canvas.as_ref().unwrap().best().unwrap();
    let map = w
        .app
        .vertices
        .as_mut()
        .unwrap()
        .surface
        .points(picture)
        .unwrap();
    let visible = map.within(glam::Vec2::ZERO, glam::Vec2::ONE, false);
    assert_eq!(visible.len(), 7, "{visible:?}");
    snapshot(&w, &capture, "orbit.png");
    w.key(Modifiers::NONE, Key::Enter);
    assert!(w.app.vertices.is_none());
    assert_eq!(selected(&w), Some("/Cube"));
    assert!(w.app.world.as_ref().unwrap().stage().session_empty());
}

#[test]
fn a_single_vertex_centers_without_zoom_and_new_topology_clears_it() {
    let mut w = cube();
    w.click(corners(&w)[0]);
    w.key(Modifiers::NONE, Key::Tab);
    assert_eq!(chosen(&w), [3]);
    w.key(Modifiers::SHIFT, Key::Tab);
    assert_eq!(chosen(&w), [1]);
    let size = w.app.size();
    let pixel = w.app.view.pixel(size);
    w.key(Modifiers::SHIFT, Key::Num2);
    w.settle(2);
    assert_eq!(w.app.view.pixel(size), pixel);
    assert!(
        w.app
            .view
            .center()
            .abs_diff_eq(dvec3(-0.5, -0.5, 0.5), 1e-6)
    );
    w.app.player.as_mut().unwrap().show(2.);
    w.settle(4);
    assert_eq!(selected(&w), Some("/Cube"));
    assert!(w.app.vertices.is_none());
    assert!(w.app.notice.as_deref().unwrap().contains("topology"));
    w.frames(2);
    w.click(w.text("Inspect vertices"));
    w.frames(1);
    assert_eq!(chosen(&w), []);
    w.text("7 polygons");
    assert!(w.app.world.as_ref().unwrap().stage().session_empty());
}

/// Compare the same steady hover and orbit path with one mesh active, then
/// inactive. TestWindow waits for the GPU, so these are replay rates, not
/// a claim about presentation on a particular display.
#[test]
#[ignore = "just fixtures chess-set · run alone on a quiet GPU"]
fn time_chess_inspection() {
    use std::time::Instant;
    let mut w = TestWindow::open("n3/chess-set.usda");
    w.target = Target::new(WINDOW);
    w.settle(8);
    let path = "/Table/ChessSet/Black/Pawns[0]";
    w.app.choose_prim(Some(path.to_owned()), false, true);
    w.key(Modifiers::SHIFT, Key::Num2);
    w.settle(8);
    let start = w.app.view;
    let center = pos2(618., 507.);
    for (run, on) in [false, true, true, false, false, true, true, false]
        .into_iter()
        .enumerate()
    {
        if w.app.vertices.is_some() != on {
            w.key(Modifiers::NONE, Key::Enter);
        }
        assert_eq!(w.app.vertices.is_some(), on);
        w.app.view = start;
        w.frame([Event::PointerMoved(center)]);
        w.settle(16);
        let canvas = w.app.canvas.as_ref().unwrap();
        let edition = canvas.edition();
        let before = canvas.samples();
        let mut stale = 0;
        let mut missing = 0;
        let mut frame = |w: &mut TestWindow, at| {
            w.frame([Event::PointerMoved(at)]);
            let canvas = w.app.canvas.as_ref().unwrap();
            if canvas.best().is_none() {
                missing += 1;
            } else if !canvas.shows(&w.app.view.camera(canvas.size())) {
                stale += 1;
            }
        };
        const N: u32 = 32;
        let begin = Instant::now();
        for i in 0..N {
            frame(&mut w, center + vec2((i as f32 - 16.) * 4., 0.));
        }
        let hover = begin.elapsed().as_secs_f64();
        let canvas = w.app.canvas.as_ref().unwrap();
        assert_eq!(canvas.edition(), edition);
        assert!(canvas.samples() >= before);
        let after = canvas.samples();
        w.press(center);
        let begin = Instant::now();
        for i in 0..N {
            frame(&mut w, center + vec2(4. * (i + 1) as f32, 0.));
        }
        let orbit = begin.elapsed().as_secs_f64();
        w.release(center + vec2(4. * N as f32, 0.));
        assert_ne!(w.app.view, start);
        eprintln!(
            "trial={run} inspection={on} hover={:.2} orbit={:.2} fps samples={before}..{after} stale={stale} missing={missing}",
            f64::from(N) / hover,
            f64::from(N) / orbit
        );
    }
    assert!(w.app.world.as_ref().unwrap().stage().session_empty());
}

fn shade(w: &mut TestWindow, by: egui::Vec2, expected: n3_render::Shading) {
    use super::navigation::stroke;
    let at = w.app.viewport_rect().center();
    let original = w.app.display.shading;
    w.frame([Event::PointerMoved(at), stroke(Key::Z, true)]);
    w.frame([Event::PointerMoved(at + by)]);
    assert_eq!(w.app.display.shading, original);
    assert!(w.app.keys.showing_pie());
    if w.recording.is_some() {
        w.frames(19);
    }
    w.frame([stroke(Key::Z, false)]);
    assert_eq!(w.app.display.shading, expected);
    assert!(!w.app.keys.showing_pie());
    w.frames(2);
    for _ in 0..512 {
        if !w.app.display.pending() {
            return;
        }
        w.frames(1);
    }
    panic!("loading edges did not finish");
}

#[test]
fn inspect_the_same_picture_in_three_modes() {
    use super::navigation::stroke;
    use n3_render::Shading::*;
    let capture = std::env::var_os("N3_DISPLAY_CAPTURE")
        .or_else(|| std::env::var_os("N3_INSPECTOR_CAPTURE"))
        .map(PathBuf::from);
    let mut w = cube();
    w.key(Modifiers::NONE, Key::Enter);
    w.drag(w.app.viewport_rect().center(), vec2(70., 43.));
    w.settle(16);
    let (pose, at) = (w.app.view, w.app.viewport_rect().center());
    let edition = w.app.canvas.as_ref().unwrap().edition();
    let time = w.app.world.as_ref().unwrap().frame();
    assert_eq!(w.app.display.shading, Rendered);
    for (by, escape) in [
        (vec2(0., -85.), false),
        (vec2(0., 0.), false),
        (vec2(85., 0.), true),
    ] {
        w.frame([Event::PointerMoved(at), stroke(Key::Z, true)]);
        w.frame([Event::PointerMoved(at + by)]);
        if escape {
            w.key(Modifiers::NONE, Key::Escape);
        }
        w.frame([stroke(Key::Z, false)]);
        assert_eq!(w.app.display.shading, Rendered);
    }
    if let Some(folder) = &capture {
        std::fs::create_dir_all(folder).unwrap();
        w.recording = Some(std::fs::File::create(folder.join("display.rgb")).unwrap());
        w.frames(22);
    }
    let index = (at.y as u32 * WINDOW.x + at.x as u32) as usize;
    let color = w.target.read()[index];
    shade(&mut w, vec2(84., 0.), Solid);
    if capture.is_some() {
        w.frames(25);
    }
    let solid = w.target.read()[index];
    assert_eq!(solid[0], solid[2]);
    assert_ne!(color, solid);
    snapshot(&w, &capture, "solid.png");
    w.click(w.text("Solid"));
    w.frames(2);
    w.click(w.text("Grid"));
    w.frames(2);
    assert!(w.app.display.grid);
    if !w.has_text("Polygon edges") {
        w.click(w.text("Solid"));
        w.frames(2);
    }
    w.click(w.text("Polygon edges"));
    w.frames(2);
    if egui::Popup::is_any_open(w.app.context()) {
        w.key(Modifiers::NONE, Key::Escape);
    }
    w.frames(4);
    assert!(w.app.display.grid && w.app.display.edges);
    assert_eq!(w.app.display.shading, Solid);
    assert_eq!(selected(&w), Some("/Cube"));
    if capture.is_some() {
        w.frames(25);
    }
    snapshot(&w, &capture, "grid.png");
    shade(&mut w, vec2(-84., 0.), Wireframe);
    if capture.is_some() {
        w.frames(30);
    }
    assert!(!w.app.xray);
    let wire = w.target.read();
    assert!(wire[index][0] < solid[0]);
    snapshot(&w, &capture, "wire.png");
    shade(&mut w, vec2(0., 85.), Rendered);
    if capture.is_some() {
        w.frames(25);
    }
    assert!(w.app.display.grid && w.app.display.edges);
    assert_eq!(w.app.view, pose);
    assert_eq!(selected(&w), Some("/Cube"));
    assert_eq!(w.app.canvas.as_ref().unwrap().edition(), edition);
    assert_eq!(w.app.world.as_ref().unwrap().frame(), time);
    assert!(w.app.world.as_ref().unwrap().stage().session_empty());
}

#[test]
fn restore_the_resized_workspace_and_its_selection() {
    let mut w = TestWindow::open(ROOM);
    w.target = Target::new(WINDOW);
    w.settle(4);
    let object = w.middle_of(BOX);
    w.click(object);
    w.frames(4);
    let start = w.app.viewport_rect();
    let pose = w.app.view;
    w.quick_drag(start.left_center(), start.left_center() + vec2(40., 0.));
    w.frames(3);
    w.drag(start.right_center(), vec2(-47., 0.));
    w.settle(4);
    let resized = w.app.viewport_rect();
    assert!(
        resized.left() >= start.left() + 35. && resized.right() <= start.right() - 42.,
        "{start:?} -> {resized:?}"
    );
    assert_eq!(w.app.view, pose);
    w.click(w.text("View"));
    w.frames(2);
    w.click(w.text("Show FPS"));
    w.frames(3);
    assert!(w.app.meter.is_some());
    if egui::Popup::is_any_open(w.app.context()) {
        w.key(Modifiers::NONE, Key::Escape);
    }
    w.frames(2);
    w.key(Modifiers::COMMAND, Key::Backslash);
    w.settle(4);
    assert_eq!(w.app.area, [0, 0, WINDOW.x, WINDOW.y]);
    assert!(w.app.clean);
    assert!(!w.has_text("Stage hierarchy") && !w.has_text("Show all"));
    assert_eq!(selected(&w), Some(BOX));
    w.click(w.app.viewport_rect().center());
    assert_eq!(selected(&w), Some(BOX));
    w.key(Modifiers::COMMAND, Key::Backslash);
    w.settle(4);
    assert_eq!(w.app.viewport_rect(), resized);
    assert!(w.app.meter.is_some());
    assert_eq!(w.app.view, pose);
    w.text("Stage hierarchy");
    w.text(BOX);
    w.target = Target::new(uvec2(1160, 800));
    w.pixels_per_point = 2.;
    w.frames(4);
    assert_eq!(w.app.area, [0, 0, 600, 800]);
    w.text("Stage");
    w.text("Inspector");
    w.pixels_per_point = 1.;
    w.target = Target::new(WINDOW);
    w.frames(3);
    assert_eq!(w.app.viewport_rect(), resized);
    assert_eq!(selected(&w), Some(BOX));
}
