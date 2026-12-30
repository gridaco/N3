//! Real pointer input, stage queries and N3 pixels through the same window.

use super::*;
use crate::theme::SELECTED;
use n3_render::Seen;

const MOVING: &str = "n3/room-moves.usda";
const VISIBILITY: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/src/app/tests/visibility.usda");

fn wide(scene: &str) -> TestWindow {
    let mut window = TestWindow::open(scene);
    window.target = Target::new(uvec2(1100, 680));
    window.settle(4);
    window
}

/// Read the actual composed canvas before egui paints the compass. Its blue
/// Z handle would pass the outline color test even with nothing selected.
fn outline(window: &TestWindow) -> usize {
    let app = &window.app;
    let size = app.size();
    let target = Target::new(size);
    let mut encoder = app.device.create_command_encoder(&Default::default());
    {
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: &target.view,
                resolve_target: None,
                depth_slice: None,
                ops: wgpu::Operations::default(),
            })],
            ..Default::default()
        });
        let shown = app.canvas.as_ref().unwrap().shown().unwrap();
        app.screen.show(
            shown,
            &app.look(window.pixels_per_point),
            [0, 0, size.x, size.y],
            &mut pass,
        );
    }
    app.queue.submit([encoder.finish()]);
    let [red, green, blue, _] = SELECTED.to_array();
    let pixels = target.read();
    let picture = pixels.iter();
    // On an antialiased edge these are mixed with the picture.
    picture
        .filter(|p| {
            p.iter()
                .zip([red, green, blue])
                .all(|(a, b)| a.abs_diff(b) < 60)
        })
        .count()
}

fn choose(window: &mut TestWindow, label: &str) {
    let at = window.text(label);
    window.click(at);
    window.frames(2);
}

#[test]
fn a_tree_selects_a_group_a_light_and_an_instance_proxy() {
    let mut window = wide(ROOM);
    assert_eq!(outline(&window), 0);
    choose(&mut window, "Walls");
    assert_eq!(selected(&window), Some("/Room/Walls"));
    assert_eq!(window.app.selected.as_ref().unwrap().parts.len(), 5);
    choose(&mut window, "Light");
    assert_eq!(selected(&window), Some("/Room/Light"));
    assert!(matches!(
        window.app.selected.as_ref().unwrap().parts[..],
        [Seen::Light(_)]
    ));
    window.settle(20);
    assert!(outline(&window) > 100);
    let at = window.text("ShortBox");
    // Open the disclosure control, beside the name.
    window.click(pos2(28.0, at.y));
    window.frames(2);
    choose(&mut window, "Mesh");
    assert_eq!(selected(&window), Some("/Room/ShortBox/Mesh"));
    assert_eq!(window.app.selected.as_ref().unwrap().parts.len(), 1);
    window.text("Mesh · Instance proxy");
    window.key(Modifiers::NONE, Key::Escape);
    assert_eq!(selected(&window), None);
}

#[test]
fn a_pick_reveals_the_path_and_scrubbing_refreshes_its_properties() {
    let mut window = wide(MOVING);
    window.click(pos2(16.0, window.text("Room").y));
    window.frames(2);
    assert!(!window.has_text("ShortBox"));
    let at = window.middle_of(BOX);
    window.click(at);
    window.frames(2);
    assert_eq!(selected(&window), Some(BOX));
    window.text("ShortBox");
    window.text("/Room/ShortBox");
    let rail = window.text("Play") + vec2(120.0, 0.0);
    for (frame, x, z, drag) in [(24.0, -0.2, 0.4, 800.0), (1.0, 0.6, 0.35, -800.0)] {
        window.drag(rail, vec2(drag, 0.0));
        window.settle(8);
        assert_eq!(selected(&window), Some(BOX));
        assert_eq!(window.app.world.as_ref().unwrap().frame(), Some(frame));
        let selected = window.app.selected.as_ref().unwrap();
        assert_eq!(
            selected.transform.as_ref().unwrap().translation,
            dvec3(x, 0.3, z)
        );
        window.text(&format!("{x:.4} m"));
        let now = window.middle_of(BOX);
        if frame == 24.0 {
            assert!(now.x < at.x - 50.0);
        } else {
            assert_eq!(now, at);
        }
        assert!(outline(&window) > 100);
    }
}

#[test]
fn a_hidden_selection_loses_its_outline_and_recovers_it_when_visible() {
    let mut window = wide(VISIBILITY);
    choose(&mut window, "ShortBox");
    for frame in [1.0, 2.0, 3.0, 2.0, 1.0] {
        window.app.player.as_mut().unwrap().show(frame);
        window.settle(16);
        assert_eq!(selected(&window), Some(BOX));
        let visible = frame != 2.0;
        window.text(if visible { "Visible" } else { "Hidden" });
        assert_eq!(window.shows(|p| p == BOX), visible);
        assert_eq!(outline(&window) > 0, visible);
        assert_eq!(
            !window.app.selected.as_ref().unwrap().parts.is_empty(),
            visible
        );
    }
}

#[test]
fn an_unsupported_prim_can_be_inspected_and_a_camera_can_be_used() {
    let mut window = wide(CORNER);
    choose(&mut window, "Hair");
    assert_eq!(selected(&window), Some("/Corner/Hair"));
    window.text("BasisCurves");
    assert!(window.app.selected.as_ref().unwrap().parts.is_empty());
    choose(&mut window, "Dim");
    window.text("focalLength");
    choose(&mut window, "Look through camera");
    window.settle(4);
    assert_eq!(window.app.camera.as_deref(), Some("/Corner/Dim"));
    assert_eq!(window.app.look(1.0).exposure, -3.0);
}

#[test]
fn a_stage_without_geometry_keeps_its_properties_and_no_previous_view() {
    let directory = crate::film::tests::Temporary::new("only-scopes");
    let path = directory.0.join("catalog.usda");
    let source = "#usda 1.0\ndef Scope \"Catalog\" {\n    custom string note = \"read me\"\n}\n";
    std::fs::write(&path, source).unwrap();
    let mut window = wide(MOVING);
    choose(&mut window, "ShortBox");
    window.app.exposure = 4.0;
    window.dropped = Some(path.clone());
    window.frames(3);
    assert_eq!(window.app.view, View::default());
    assert_ne!(window.app.look(1.0).exposure, 4.0);
    assert!(window.app.camera.is_none() && window.app.player.is_none());
    assert!(window.app.selected.is_none());
    assert!(!window.has_text("ShortBox"));
    choose(&mut window, "Catalog");
    assert_eq!(selected(&window), Some("/Catalog"));
    assert!(window.app.selected.as_ref().unwrap().parts.is_empty());
    // Denoiser diagnostics can push properties below the fold. Exercise
    // the same scrolling route on devices with or without a denoiser.
    window.target = Target::new(uvec2(1100, 420));
    window.frames(3);
    let view = window.app.view;
    window.frame([
        Event::PointerMoved(pos2(980., 340.)),
        Event::MouseWheel {
            unit: egui::MouseWheelUnit::Point,
            source: egui::MouseWheelSource::Trackpad,
            delta: vec2(0., -750.),
            phase: egui::TouchPhase::Move,
            modifiers: Modifiers::NONE,
        },
    ]);
    window.frames(10);
    assert_eq!(window.app.view, view);
    window.text("read me");
    assert_eq!(std::fs::read_to_string(path).unwrap(), source);
}

#[test]
fn a_narrow_high_dpi_window_shares_the_panel_and_keeps_input_local() {
    let mut window = TestWindow::open(ROOM);
    window.target = Target::new(uvec2(1200, 840));
    window.pixels_per_point = 2.0;
    window.settle(4);
    let view = window.app.view;
    assert_eq!(window.app.area, [0, 0, 640, 840]);
    choose(&mut window, "Stage");
    choose(&mut window, "ShortBox");
    assert_eq!(selected(&window), Some(BOX));
    assert!(!window.app.browsing);
    let at = window.text("Exposure");
    window.frame([Event::PointerMoved(at), Event::Zoom(1.5)]);
    window.drag(at, vec2(-150.0, 20.0));
    assert_eq!(window.app.view, view);
    assert_eq!(selected(&window), Some(BOX));
    let lamp = window.middle_of("/Room/Light");
    window.click(lamp);
    assert_eq!(selected(&window), Some("/Room/Light"));
}

#[test]
fn a_split_mesh_selects_all_pieces_and_its_material_is_inspectable() {
    let mut window = wide("museum/materials/binding/binding/parts/backsplash.usda");
    choose(&mut window, "Tiles");
    assert_eq!(selected(&window), Some("/Backsplash/Tiles"));
    assert_eq!(window.app.selected.as_ref().unwrap().parts.len(), 3);
    window.key(Modifiers::NONE, Key::Enter);
    window.frames(2);
    let mesh = window.app.vertices.as_ref().unwrap();
    assert_eq!(mesh.parts.len(), 3);
    assert_eq!(mesh.source.prim, "/Backsplash/Tiles");
    window.key(Modifiers::NONE, Key::Slash);
    window.settle(3);
    assert!(!window.shows(|p| p != "/Backsplash/Tiles"));
    window.key(Modifiers::NONE, Key::Slash);
    window.key(Modifiers::NONE, Key::Enter);
    window.frames(2);
    let at = window.text("Looks");
    window.click(pos2(28.0, at.y));
    window.frames(2);
    choose(&mut window, "Blue");
    assert_eq!(selected(&window), Some("/Backsplash/Looks/Blue"));
    assert!(window.app.selected.as_ref().unwrap().parts.is_empty());
    window.text("Material · Active");
}

#[test]
fn escape_first_closes_the_camera_menu_then_clears_the_selection() {
    let mut window = TestWindow::open(CORNER);
    window.settle(4);
    window.click(pos2(260.0, 200.0));
    let before = selected(&window).unwrap().to_owned();
    choose(&mut window, "Near");
    window.text("Dim");
    window.key(Modifiers::NONE, Key::Escape);
    window.frames(2);
    assert!(!window.has_text("Dim"));
    assert_eq!(selected(&window), Some(before.as_str()));
    window.key(Modifiers::NONE, Key::Escape);
    assert_eq!(selected(&window), None);
}
