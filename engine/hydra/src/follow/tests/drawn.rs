//! The same with the real renderer, on the graphics card.

use glam::{DAffine3, UVec2, Vec3, dvec3, uvec2};
use n3_render as render;
use n3_render::{FirstHit, Network, Renderer, Seen};

use super::random::{COPIES, Changes, LOOKS, ROOM, Start, seeds};
use super::{MATERIALS, SHELF, repository, said, shelf};
use crate::testing::{open_text, patiently, renderer};
use crate::{Follower, Light, Scene, Stage};

/// A stage and the renderer's scene that follows it.
struct Drawn {
    follower: Follower,
    scene: render::Scene,
}

impl Drawn {
    fn new(renderer: &Renderer, stage: Stage) -> Self {
        let mut drawn = Self {
            follower: Follower::new(stage),
            scene: renderer.new_scene().unwrap(),
        };
        assert!(drawn.update());
        drawn
    }

    fn update(&mut self) -> bool {
        self.follower.update(&mut self.scene).unwrap()
    }

    /// The renderer has everything that plain data has, and calls it the same. Says how many
    /// lights there are.
    fn check(&mut self) -> usize {
        let read: Scene = self.follower.stage().read().unwrap();
        for (index, object) in read.objects.iter().enumerate() {
            let path = read.object_path(index);
            let material = object
                .material
                .map(|material| &read.materials[material as usize]);
            let look = material.and_then(|material| material.look.as_ref());
            let same = |id: &render::ObjectId| {
                let role = *self.scene.role(*id).unwrap();
                let known = self.scene.object(*id).unwrap();
                let material = self.scene.material(known.material).unwrap();
                let has_network = material.network != Network::default();
                known.to_world == object.to_world
                    && role.seen_by.contains(render::Rays::MATTE) != object.is_unlit
                    && match look {
                        Some((look, _)) => {
                            (material.settings, has_network)
                                == (look.settings, !look.made.is_empty())
                        }
                        // Only a color that the shape has itself needs a network.
                        None => {
                            (!has_network).then_some(material.settings.base_color) == object.color
                        }
                    }
            };
            let known = self.follower.objects(&path);
            let known: Vec<_> = known.into_iter().filter(same).collect();
            assert!(!known.is_empty(), "{path} is not there like this");
            let named = |id| self.follower.path(Seen::Object(id)) == Some(path.clone());
            assert!(known.into_iter().any(named), "{path}");
        }
        for Light { path, light } in &read.lights {
            let known = self.follower.lights(path).into_iter();
            let mut same = known.filter(|id| self.scene.light(*id) == Some(light));
            let named = |id| self.follower.path(Seen::Light(id)).as_ref() == Some(path);
            assert!(same.any(named), "{path} is not there like this");
        }
        assert_eq!(self.follower.objects("/").len(), read.objects.len());
        assert_eq!(self.follower.lights("/").len(), read.lights.len());
        assert_eq!(self.follower.cameras().len(), read.cameras.len());
        let missing = self.follower.missing();
        assert_eq!(
            missing.len(),
            read.missing.len(),
            "{missing:#?}\n{:#?}",
            read.missing
        );
        let skies = read.dome_lights.iter().filter(|dome| dome.has_picture());
        read.lights.len() + skies.count()
    }

    /// What a camera sees, with names in place of the renderer's ids.
    fn draw(
        &mut self,
        renderer: &mut Renderer,
        camera: render::Camera,
    ) -> (Vec<(f32, Option<String>)>, Vec<Vec3>) {
        let size: UVec2 = uvec2(64, 48);
        let mut picture = renderer
            .new_picture(size, camera.for_picture(size))
            .unwrap();
        // Together, because a picture whose work is lost starts over.
        let (hits, colors) = patiently(|| {
            renderer.finish(&mut self.scene, &mut picture, 4)?;
            Ok((picture.read_first_hits()?, picture.read_color()?))
        });
        assert_eq!(picture.broken_samples(), 0);
        let name = |hit: FirstHit| {
            (
                hit.depth,
                hit.seen.map(|seen| self.follower.path(seen).unwrap()),
            )
        };
        (hits.into_iter().map(name).collect(), colors)
    }
}

/// After a row of changes, the picture is the same as from a stage that is opened anew. Every
/// bit of it, so there is also the same noise.
fn draw_a_row(renderer: &mut Renderer, start: &Start, seed: u64, steps: usize) {
    let mut drawn = Drawn::new(renderer, (start.open)());
    let camera = drawn
        .follower
        .cameras()
        .first()
        .map(|camera| camera.for_renderer());
    let mut changes = Changes::new(start, seed, false);
    for step in 1..=steps {
        changes.make(drawn.follower.stage());
        drawn.update();
        let lights = drawn.check();
        if let (Some(camera), 0) = (camera, step % 10) {
            let mut anew = Drawn::new(renderer, drawn.follower.stage().again());
            let (hits, colors) = drawn.draw(renderer, camera);
            let (expected_hits, expected_colors) = anew.draw(renderer, camera);
            let mut both = hits.iter().zip(&expected_hits);
            if let Some((hit, expected)) = both.find(|(hit, expected)| hit != expected) {
                panic!(
                    "step {step}: {hit:?} instead of {expected:?}\n{}",
                    changes.text
                );
            }
            // Every ray picks one of the lights by chance. When they come in another order, it
            // is another one, and so is the noise. And where two faces are in the same place,
            // it matters which one comes first.
            let faces_meet = changes.text.contains("[0, 1, 2, 2, 1, 0]");
            if lights < 2 && !faces_meet {
                assert!(colors == expected_colors, "step {step}: {}", changes.text);
            }
        }
    }
}

#[test]
fn the_room_looks_the_same_as_afresh() {
    draw_a_row(&mut renderer(), &ROOM, 11, 60);
}

#[test]
fn the_renderer_has_all_kinds_of_copies() {
    draw_a_row(&mut renderer(), &COPIES, 12, 60);
}

#[test]
fn materials_look_the_same_as_afresh() {
    draw_a_row(&mut renderer(), &LOOKS, 13, 60);
}

/// `N3_TEST_SEEDS=100..200 cargo test -p n3-hydra --release -- --ignored many_pictures`
#[test]
#[ignore = "takes minutes"]
fn many_pictures() {
    let mut renderer = renderer();
    for seed in seeds() {
        println!("Row {seed}");
        draw_a_row(&mut renderer, &LOOKS, seed, 60);
    }
}

/// The renderer is told who lights matte things when a thing comes, and also when that changes.
#[test]
fn what_becomes_a_drawing_lights_nothing_any_more() {
    let mut drawn = Drawn::new(&renderer(), Stage::open(MATERIALS).unwrap());
    drawn.check();
    for id in ["ND_surface_unlit", "UsdPreviewSurface"] {
        let look = format!("uniform token info:id = \"{id}\"");
        let look = said("/Looks/Paint/Surface", &look);
        drawn.follower.stage().overlay(&look);
        assert!(drawn.update());
        drawn.check();
    }
}

#[test]
fn a_picture_goes_on_when_nothing_changes_that_can_be_seen() {
    let mut renderer = renderer();
    let mut drawn = Drawn::new(&renderer, open_text("unseen", SHELF));
    let camera = render::Camera {
        to_world: DAffine3::from_translation(dvec3(0.0, 0.0, 10.0)),
        projection: render::Projection::Perspective,
        window_low: glam::Vec2::splat(-0.5),
        window_high: glam::Vec2::splat(0.5),
        near: 0.1,
        far: 100.0,
        lens: None,
    };
    let mut picture = renderer.new_picture(uvec2(16, 16), camera).unwrap();
    // A picture that starts over would only get two samples the second time.
    let mut has_started_over = |drawn: &mut Drawn| {
        patiently(|| renderer.finish(&mut drawn.scene, &mut picture, 2));
        let samples = picture.samples();
        patiently(|| renderer.finish(&mut drawn.scene, &mut picture, 4));
        samples == 2
    };
    assert!(has_started_over(&mut drawn));

    let there = "token visibility = \"invisible\"";
    drawn.follower.stage().overlay(&shelf("Box", there));
    assert!(drawn.update());
    assert!(has_started_over(&mut drawn));
    // It is hidden, so its size does not matter, and neither does a new group.
    drawn
        .follower
        .stage()
        .overlay(&(shelf("Box", &format!("{there}\ndouble size = 3")) + "def \"New\"\n{\n}\n"));
    assert!(drawn.update());
    assert!(!has_started_over(&mut drawn));
    // There and back before anybody looks.
    let place = drawn.follower.stage().place_of("/Shelf/Card").unwrap();
    for x in [1.0, 0.0] {
        let moved = DAffine3::from_translation(dvec3(x, 0.0, 0.0)) * place;
        drawn.follower.stage().place("/Shelf/Card", moved).unwrap();
    }
    drawn.update();
    assert!(!has_started_over(&mut drawn));
}

/// What a window does when somebody drags a box.
#[test]
fn a_box_can_be_grabbed_and_moved() {
    let renderer = renderer();
    let stage = Stage::open(repository("fixtures/usd/n3/room.usda")).unwrap();
    let mut drawn = Drawn::new(&renderer, stage);
    let found = drawn.follower.objects("/Room/ShortBox");
    let &[mesh] = &found[..] else {
        panic!("{found:?}");
    };
    let path = drawn.follower.path(Seen::Object(mesh)).unwrap();
    assert_eq!(path, "/Room/ShortBox/Mesh");
    let handle = drawn.follower.stage().handle(&path).unwrap();
    assert_eq!(handle, "/Room/ShortBox");

    let before = *drawn.scene.object(mesh).unwrap();
    let step = DAffine3::from_translation(dvec3(0.5, 0.0, 0.0));
    let place = drawn.follower.stage().place_of(&handle).unwrap();
    drawn.follower.stage().place(&handle, step * place).unwrap();
    assert!(drawn.update());
    let after = *drawn.scene.object(mesh).unwrap();
    let expected = step * before.to_world;
    assert!(after.to_world.abs_diff_eq(expected, 1e-12));
    assert_eq!(
        (after.shape, after.material),
        (before.shape, before.material)
    );
    assert!(!drawn.update());
}

#[test]
fn a_million_copies_have_names() {
    let renderer = renderer();
    let stage = Stage::open(repository("fixtures/usd/n3/million.usda")).unwrap();
    let drawn = Drawn::new(&renderer, stage);
    let one = "/City/Blocks[7][11][13]";
    let found = drawn.follower.objects(one);
    assert_eq!(found.len(), 1);
    assert_eq!(
        drawn.follower.path(Seen::Object(found[0])).as_deref(),
        Some(one)
    );
    assert_eq!(drawn.follower.objects("/City/Blocks[7]").len(), 10_000);
}

#[test]
fn changes_to_a_strand_reach_the_renderer() {
    let stage = open_text(
        "widths",
        r#"
    (metersPerUnit = 1)
    def Camera "View" {
        double3 xformOp:translate = (0,0,5)
        uniform token[] xformOpOrder = ["xformOp:translate"]
    }
    def BasisCurves "Wire" {
        uniform token type = "linear"
        int[] curveVertexCounts = [2]
        point3f[] points = [(0,-1,0),(0,1,0)]
        float[] widths.timeSamples = { 0: [0.2,0.2], 1: [0.6,0.6] }
        token visibility.timeSamples = { 0: "inherited", 2: "invisible" }
    }"#,
    );
    let mut renderer = renderer();
    let mut drawn = Drawn::new(&renderer, stage);
    let camera = drawn.follower.cameras()[0].for_renderer();
    let mut coverage = vec![];
    for frame in [0, 1, 2, 0] {
        drawn.follower.stage().show_frame(frame.into());
        drawn.update();
        drawn.check();
        let (hits, _) = drawn.draw(&mut renderer, camera);
        coverage.push(
            hits.iter()
                .filter(|hit| hit.1.as_deref() == Some("/Wire"))
                .count(),
        );
    }
    assert!(
        coverage[0] > 0 && coverage[1] > 2 * coverage[0],
        "{coverage:?}"
    );
    assert_eq!(coverage[2], 0);
    assert_eq!(coverage[3], coverage[0]);
}

#[test]
fn a_white_strand_and_leaf_are_only_visible_in_the_first_hits() {
    let stage = Stage::open(repository("engine/hydra/src/stage/tests/white-fiber.usda")).unwrap();
    let mut renderer = renderer();
    let mut drawn = Drawn::new(&renderer, stage);
    drawn.check();
    let camera = drawn.follower.cameras()[0].for_renderer();
    let (hits, colors) = drawn.draw(&mut renderer, camera);
    for path in ["/World/Strand", "/World/Ribbon"] {
        assert!(
            hits.iter().any(|hit| hit.1.as_deref() == Some(path)),
            "{path}"
        );
    }
    // Neither material absorbs, even when one is seen through the other.
    // Only rounding in the direction density and path weight remains.
    let error = colors
        .iter()
        .map(|rgb| (*rgb - Vec3::ONE).abs().max_element())
        .fold(0., f32::max);
    assert!(error < 1e-5, "{error}");
}
