//! Whole scenes, read the way a program would. The numbers are worked out by hand.

mod curves;
mod inspect;
mod places;
mod smooth;

use std::f32::consts::PI;

use glam::{DVec3, UVec2, Vec3, dvec3, vec2, vec3};

use n3_render::{Beam, LightForm};

use super::*;
use crate::scene::{Light, Object, Projection, Values};
use crate::testing::{open_text, try_to_open_text};

/// Reads a scene that is written down in a test.
fn read_text(name: &str, text: &str) -> Scene {
    open_text(name, text).read().unwrap()
}

/// Every object with its path, in alphabetical order.
fn objects(scene: &Scene) -> Vec<(String, Object)> {
    let mut found: Vec<_> = scene
        .objects
        .iter()
        .enumerate()
        .map(|(i, object)| (scene.object_path(i), *object))
        .collect();
    found.sort_by(|a, b| a.0.cmp(&b.0));
    found
}

fn paths(scene: &Scene) -> Vec<String> {
    objects(scene).into_iter().map(|(path, _)| path).collect()
}

/// Everything that is missing and why, in alphabetical order.
fn missing(scene: &Scene) -> Vec<(String, String)> {
    let mut found: Vec<_> = scene
        .missing
        .iter()
        .map(|missing| (missing.path.clone(), missing.what.clone()))
        .collect();
    found.sort();
    found
}

/// The corners of the box around an object, in the world.
fn box_of(scene: &Scene, object: &Object) -> [DVec3; 2] {
    let points = scene.shapes[object.shape as usize]
        .points
        .iter()
        .map(|p| object.to_world.transform_point3(p.as_dvec3()));
    [
        points.clone().reduce(DVec3::min).unwrap(),
        points.reduce(DVec3::max).unwrap(),
    ]
}

#[track_caller]
fn assert_close(found: [DVec3; 2], expected: [DVec3; 2]) {
    let same = found
        .iter()
        .zip(&expected)
        .all(|(a, b)| a.abs_diff_eq(*b, 1e-6));
    assert!(same, "{found:?} instead of {expected:?}");
}

#[test]
fn the_room() {
    let file = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../fixtures/usd/n3/room.usda"
    );
    let scene = Stage::open(file).unwrap().read().unwrap();
    assert_eq!(scene.missing, []);

    // A box with sides of 0.6 that is turned by 17 degrees reaches this far from its middle.
    let (sine, cosine) = 17f64.to_radians().sin_cos();
    let reach = 0.3 * (sine + cosine);
    let expected = [
        (
            "/Room/ShortBox/Mesh",
            dvec3(0.6 - reach, 0.0, 0.35 - reach),
            dvec3(0.6 + reach, 0.6, 0.35 + reach),
        ),
        (
            "/Room/TallBox/Mesh",
            dvec3(-0.6 - reach, 0.0, -0.35 - reach),
            dvec3(-0.6 + reach, 1.2, -0.35 + reach),
        ),
        (
            "/Room/Walls/Back",
            dvec3(-1.8, 0.0, -1.2),
            dvec3(1.8, 2.0, -1.2),
        ),
        (
            "/Room/Walls/Ceiling",
            dvec3(-1.8, 2.0, -1.2),
            dvec3(1.8, 2.0, 1.2),
        ),
        (
            "/Room/Walls/Floor",
            dvec3(-1.8, 0.0, -1.2),
            dvec3(1.8, 0.0, 1.2),
        ),
        (
            "/Room/Walls/Left",
            dvec3(-1.8, 0.0, -1.2),
            dvec3(-1.8, 2.0, 1.2),
        ),
        (
            "/Room/Walls/Right",
            dvec3(1.8, 0.0, -1.2),
            dvec3(1.8, 2.0, 1.2),
        ),
    ];
    let found = objects(&scene);
    assert_eq!(found.len(), expected.len());
    for ((path, object), (name, low, high)) in found.iter().zip(expected) {
        assert_eq!(path, name);
        assert_close(box_of(&scene, object), [low, high]);
        let shape = &scene.shapes[object.shape as usize];
        assert_eq!(
            shape.triangles.len(),
            if path.contains("Box") { 12 } else { 2 }
        );
        assert_eq!(
            (object.mirrored, object.material, &shape.normals),
            (false, None, &None)
        );
        let color = if path.ends_with("Left") {
            vec3(0.6, 0.06, 0.05)
        } else {
            Vec3::splat(0.7)
        };
        assert_eq!((object.color, &shape.named[..]), (Some(color), &[][..]));

        // The walls face the middle of the room, the boxes face away from their own.
        for triangle in &shape.triangles {
            let [a, b, c] = triangle.map(|point| {
                object
                    .to_world
                    .transform_point3(shape.points[point as usize].as_dvec3())
            });
            let out = if path.contains("Box") {
                a - (low + high) / 2.0
            } else {
                dvec3(0.0, 1.0, 0.0) - a
            };
            assert!((b - a).cross(c - a).dot(out) > 0.0, "{path}");
        }
    }
    // One wall that is there five times, and one box that is there twice.
    assert_eq!(scene.shapes.len(), 2);

    let [Light { path, light }] = &scene.lights[..] else {
        panic!("{:?}", scene.lights)
    };
    assert_eq!(
        (path.as_str(), light.radiance, light.beam),
        ("/Room/Light", Vec3::splat(16.0), None)
    );
    assert!(light.seen_by_camera);
    let LightForm::Rectangle { center, right, up } = light.form else {
        panic!("{light:?}")
    };
    assert_eq!(center, dvec3(0.0, 1.99, 0.0));
    assert!(right.abs_diff_eq(vec3(0.6, 0.0, 0.0), 1e-6));
    assert!(up.abs_diff_eq(vec3(0.0, 0.0, -0.6), 1e-6));
    let shines_to = up.cross(right).normalize();
    assert!(shines_to.abs_diff_eq(Vec3::NEG_Y, 1e-6));
    assert_eq!(scene.dome_lights, []);

    let [camera] = &scene.cameras[..] else {
        panic!("{:?}", scene.cameras)
    };
    assert_eq!(
        (camera.path.as_str(), camera.projection),
        ("/Room/Camera", Projection::Perspective)
    );
    assert_eq!(
        camera.to_world,
        glam::DAffine3::from_translation(dvec3(0.0, 1.0, 4.2))
    );
    let corner = vec2(0.36, 0.2025) / 2.0 / 0.35;
    assert!(
        camera.window_high.abs_diff_eq(corner, 1e-6)
            && camera.window_low.abs_diff_eq(-corner, 1e-6)
    );
    assert_eq!(
        (camera.near, camera.far, camera.exposure),
        (0.01, 100.0, 1.0)
    );

    let settings = scene.settings.unwrap();
    assert_eq!(
        (settings.path.as_str(), settings.camera),
        ("/Render/Settings", Some(0))
    );
    assert_eq!(settings.picture, UVec2::new(960, 540));
}

/// Every kind of light with nothing but its name, and then one with everything.
#[test]
fn lights_have_the_sizes_and_beams_that_usd_says() {
    let scene = read_text(
        "lights",
        r#"(
            metersPerUnit = 1
        )
        def DiskLight "Disk"
        {
        }
        def DistantLight "Distant"
        {
        }
        def RectLight "Rectangle"
        {
        }
        def SphereLight "Sphere"
        {
        }
        def CylinderLight "Tube"
        {
        }
        def CylinderLight "Usual" (
            prepend apiSchemas = ["ShapingAPI"]
        )
        {
        }
        def SphereLight "Vast" (
            prepend apiSchemas = ["ShapingAPI"]
        )
        {
            color3f inputs:color = (1, 0.5, 0.25) (
                colorSpace = "srgb_rec709_scene"
            )
            float inputs:exposure = 1
            float inputs:intensity = 3
            float inputs:radius = 2
            float inputs:shaping:cone:angle = 60
            float inputs:shaping:cone:softness = 0.25
            float inputs:shaping:focus = 4
            color3f inputs:shaping:focusTint = (0, 0.5, 1) (
                colorSpace = "g22_rec709_scene"
            )
        }"#,
    );
    assert_eq!(scene.missing, []);
    let center = DVec3::ZERO;
    let sharp = Beam {
        axis: Vec3::NEG_Z,
        cone: PI / 2.0,
        softness: 0.0,
        focus: 0.0,
        focus_tint: Vec3::ZERO,
    };
    let along = Vec3::X;
    let expected = [
        (
            "/Disk",
            LightForm::Disk {
                center,
                right: Vec3::X,
                up: Vec3::Y,
            },
            None,
        ),
        (
            "/Distant",
            LightForm::Sun {
                direction: Vec3::NEG_Z,
                angle: 0.53f32.to_radians(),
            },
            None,
        ),
        (
            "/Rectangle",
            LightForm::Rectangle {
                center,
                right: Vec3::X,
                up: Vec3::Y,
            },
            None,
        ),
        (
            "/Sphere",
            LightForm::Ball {
                center,
                radius: 0.5,
            },
            None,
        ),
        (
            "/Tube",
            LightForm::Tube {
                center,
                along,
                radius: 0.5,
            },
            None,
        ),
        // Nobody named an angle, and then a `ShapingAPI` keeps the light in front.
        (
            "/Usual",
            LightForm::Tube {
                center,
                along,
                radius: 0.5,
            },
            Some(sharp),
        ),
    ];
    let (vast, rest) = scene.lights.split_last().unwrap();
    assert_eq!(rest.len(), expected.len());
    for (Light { path, light }, (name, form, beam)) in rest.iter().zip(expected) {
        assert_eq!((path.as_str(), light.form, light.beam), (name, form, beam));
        // USD makes distant lights as bright as the sun when nobody says anything.
        let brightness = if name == "/Distant" { 50_000.0 } else { 1.0 };
        assert_eq!(light.radiance, Vec3::splat(brightness), "{name}");
        assert!(light.seen_by_camera);
    }

    assert_eq!(vast.path, "/Vast");
    let near = |a: Vec3, b| assert!(a.abs_diff_eq(b, 1e-5), "{a} instead of {b}");
    // The curve of sRGB for a half and a quarter.
    let color = vec3(1.0, 0.214_041_14, 0.050_876_09);
    near(vast.light.radiance / 6.0, color);
    let beam = vast.light.beam.unwrap();
    // The tint has a color space of its own, where a half is `0.5.powf(2.2)`.
    near(beam.focus_tint, vec3(0.0, 0.217_637_64, 1.0));
    assert_eq!(
        (beam.axis, beam.softness, beam.focus),
        (Vec3::NEG_Z, 0.25, 4.0)
    );
    assert!((beam.cone - PI / 3.0).abs() < 1e-6);
}

#[test]
fn a_lamp_that_looks_different_is_named() {
    let scene = read_text(
        "lamps",
        r#"def PointInstancer "Lamps"
        {
            rel prototypes = </Lamps/Bulb>
            int[] protoIndices = [0, 0, 0]
            point3f[] positions = [(0, 0, 0), (5, 0, 0), (9, 0, 0)]
            float3[] scales = [(1, 1, 1), (2, 2, 2), (2, 1, 1)]
            def SphereLight "Bulb"
            {
            }
        }"#,
    );
    assert_eq!(scene.lights.len(), 3);
    let what = "It is stretched to an egg. A ball with as much surface is shown instead.";
    assert_eq!(missing(&scene), [("/Lamps[2]".into(), what.into())]);
}

#[test]
fn copies_of_copies_are_where_they_belong() {
    let scene = read_text(
        "copies",
        r#"(
            metersPerUnit = 0.01
            upAxis = "Z"
        )
        def PointInstancer "Street"
        {
            rel prototypes = </Street/House>
            int[] protoIndices = [0, 0]
            point3f[] positions = [(100, 0, 0), (200, 0, 0)]
            float3[] scales = [(1, 1, 1), (-1, 1, 1)]

            def "House" (
                instanceable = true
                references = </Shared>
            )
            {
            }
        }
        class "Shared"
        {
            def PointInstancer "Windows"
            {
                rel prototypes = </Shared/Windows/Pane>
                int[] protoIndices = [0, 0, 0]
                point3f[] positions = [(10, 0, 0), (10, 0, 20), (10, 0, 40)]
                int64[] invisibleIds = [1]

                def Cube "Pane"
                {
                }
            }

            def Xform "Door"
            {
                double3 xformOp:translate = (0, 5, 0)
                uniform token[] xformOpOrder = ["xformOp:translate"]

                def Cube "Leaf"
                {
                }
            }
        }"#,
    );
    assert_eq!(scene.missing, []);
    // In meters with Y up. In the second house, the mirror puts the windows on the other side.
    let expected = [
        ("/Street[0]/Door/Leaf", dvec3(1.0, 0.0, -0.05), false),
        ("/Street[0]/Windows[0]", dvec3(1.1, 0.0, 0.0), false),
        ("/Street[0]/Windows[2]", dvec3(1.1, 0.4, 0.0), false),
        ("/Street[1]/Door/Leaf", dvec3(2.0, 0.0, -0.05), true),
        ("/Street[1]/Windows[0]", dvec3(1.9, 0.0, 0.0), true),
        ("/Street[1]/Windows[2]", dvec3(1.9, 0.4, 0.0), true),
    ];
    let found = objects(&scene);
    assert_eq!(found.len(), expected.len());
    for ((path, object), (name, middle, mirrored)) in found.iter().zip(expected) {
        assert_eq!((path.as_str(), object.mirrored), (name, mirrored));
        // A cube has sides of two units if nobody says otherwise.
        assert_close(box_of(&scene, object), [middle - 0.01, middle + 0.01]);
    }
    assert_eq!(scene.shapes.len(), 1, "all are the same cube");
}

#[test]
fn the_closest_color_wins() {
    let scene = read_text(
        "colors",
        r#"def PointInstancer "Points"
        {
            rel prototypes = </Points/Tree>
            int[] protoIndices = [0, 0]
            point3f[] positions = [(0, 0, 0), (5, 0, 0)]
            color3f[] primvars:displayColor = [(1, 0, 0), (0, 1, 0)] (
                interpolation = "vertex"
            )

            def Xform "Tree"
            {
                def Sphere "Crown"
                {
                }

                def Cube "Trunk"
                {
                    color3f[] primvars:displayColor = [(0, 0, 1)]
                }
            }
        }
        def Cube "Plain"
        {
        }"#,
    );
    let found: Vec<_> = objects(&scene)
        .into_iter()
        .map(|(path, object)| (path, object.color))
        .collect();
    let expected = [
        ("/Plain", None),
        ("/Points[0]/Crown", Some(Vec3::X)),
        ("/Points[0]/Trunk", Some(Vec3::Z)),
        ("/Points[1]/Crown", Some(Vec3::Y)),
        ("/Points[1]/Trunk", Some(Vec3::Z)),
    ];
    assert_eq!(
        found,
        expected.map(|(path, color)| (path.to_owned(), color))
    );
    assert_eq!(scene.shapes.len(), 2, "the cubes only have other colors");
}

/// One color for everything counts for all that is below. Where there are several, they end
/// what comes from above, and stay where they are.
#[test]
fn one_color_is_handed_down() {
    let scene = read_text(
        "handed-down",
        r#"def Xform "Red"
        {
            color3f[] primvars:displayColor = [(1, 0, 0)]
            def Cube "Box"
            {
            }
            def PointInstancer "Trees"
            {
                rel prototypes = </Red/Trees/Prototypes/Tree>
                int[] protoIndices = [0, 0]
                point3f[] positions = [(0, 0, 0), (5, 0, 0)]
                color3f[] primvars:displayColor = [(0, 1, 0), (0, 0, 1)] (
                    interpolation = "vertex"
                )
                def Scope "Prototypes"
                {
                    def Cube "Tree"
                    {
                    }
                }
            }
            def PointInstancer "Bushes"
            {
                rel prototypes = [</Red/Bushes/Bush>, </Stone>]
                int[] protoIndices = [0, 1]
                point3f[] positions = [(0, 0, 9), (5, 0, 9)]
                color3f[] primvars:displayColor = [(0, 1, 0)]
                def Cube "Bush"
                {
                }
            }
            def Xform "Chair" (
                instanceable = true
                references = </Chair>
            )
            {
            }
            def Xform "GrayChair" (
                instanceable = true
                references = </Chair>
            )
            {
                color3f[] primvars:displayColor = [(0.5, 0.5, 0.5)] (
                    colorSpace = "srgb_rec709_scene"
                )
            }
            def Xform "OddChair" (
                instanceable = true
                references = </Chair>
            )
            {
                color3f[] primvars:displayColor = [(0, 1, 0), (0, 0, 1)] (
                    interpolation = "vertex"
                )
            }
        }
        def Cube "Stone"
        {
        }
        class "Chair"
        {
            def Cube "Seat"
            {
            }
        }"#,
    );
    // The curve of sRGB makes the gray this dark.
    let gray = ((0.5f32 + 0.055) / 1.055).powf(2.4);
    let expected = [
        ("/Red/Box", Some(Vec3::X)),
        ("/Red/Bushes[0]", Some(Vec3::Y)),
        ("/Red/Bushes[1]", Some(Vec3::Y)),
        ("/Red/Chair/Seat", Some(Vec3::X)),
        ("/Red/GrayChair/Seat", Some(Vec3::splat(gray))),
        ("/Red/OddChair/Seat", None),
        ("/Red/Trees[0]", Some(Vec3::Y)),
        ("/Red/Trees[1]", Some(Vec3::Z)),
        ("/Stone", None),
    ];
    let found = objects(&scene);
    assert_eq!(found.len(), expected.len(), "{found:?}");
    for ((path, object), (name, color)) in found.iter().zip(expected) {
        assert_eq!(path, name);
        let same = match (object.color, color) {
            (Some(found), Some(color)) => found.abs_diff_eq(color, 1e-6),
            (found, color) => found == color,
        };
        assert!(same, "{path}: {:?} instead of {color:?}", object.color);
    }
    assert_eq!(scene.missing, []);
}

#[test]
fn only_what_is_visible_and_meant_for_pictures_is_read() {
    let scene = read_text(
        "purposes",
        r#"def Xform "Hidden"
        {
            token visibility = "invisible"
            def Cube "Child"
            {
            }
        }
        def Xform "Proxy"
        {
            uniform token purpose = "proxy"
            def Cube "Child"
            {
            }
            def Cube "Fine"
            {
                uniform token purpose = "render"
            }
        }
        def Cube "Guide"
        {
            uniform token purpose = "guide"
        }
        def Cube "Plain"
        {
        }
        def Cube "Odd"
        {
            uniform token purpose = "decoration"
        }"#,
    );
    assert_eq!(paths(&scene), ["/Plain", "/Proxy/Fine"]);
    let [missing] = &scene.missing[..] else {
        panic!("{:?}", scene.missing)
    };
    assert_eq!(missing.path, "/Odd");
    assert_eq!(
        missing.what,
        "Its purpose `decoration` is unknown to USD. It is left out."
    );
}

#[test]
fn what_is_not_shown_is_listed() {
    let scene = read_text(
        "missing",
        r#"def PluginLight "Bulb"
        {
        }
        def Mesh "Stone" (
            prepend apiSchemas = ["MaterialBindingAPI"]
        )
        {
            int[] faceVertexCounts = [3]
            int[] faceVertexIndices = [0, 1, 2]
            point3f[] points = [(0, 0, 0), (1, 0, 0), (0, 1, 0)]
            rel material:binding = </Gray>
        }
        def Material "Gray"
        {
        }
        def Material "Unused"
        {
        }
        def "Broken" (
            references = @nowhere.usda@
        )
        {
        }
        def HermiteCurves "Hair"
        {
        }
        def Xform "Glass" (
            instanceable = true
            references = </Pane>
        )
        {
            float[] primvars:displayOpacity = [0.5]
        }
        class "Pane"
        {
            def Cube "Cube"
            {
            }
        }
        def PointInstancer "Points"
        {
            rel prototypes = </Points/Prototypes/A>
            int[] protoIndices = [0, 0]
            point3f[] positions = [(0, 0, 0), (5, 0, 0)]
            class "Prototypes"
            {
                def Cube "A"
                {
                }
            }
        }"#,
    );
    assert_eq!(paths(&scene), ["/Glass/Cube", "/Stone"]);
    let stone = objects(&scene)[1].1;
    assert_eq!(
        stone
            .material
            .map(|material| scene.materials[material as usize].path.as_str()),
        Some("/Gray")
    );
    let missing = missing(&scene);
    let (broken, rest) = missing.split_first().unwrap();
    assert!(
        broken.0 == "/Broken" && broken.1.contains("nowhere.usda"),
        "{broken:?}"
    );
    let expected = [
        ("/Bulb", "It is a `pluginLight`, which is not shown yet."),
        ("/Glass", "It is partly see-through. It is shown solid."),
        ("/Gray", "It has no surface."),
        ("/Hair", "It is a `HermiteCurves`, which is not shown yet."),
        (
            "/Points",
            "Hydra has nothing at /Points/Prototypes/A, and skips what is in a `class`. Copies left out: 2.",
        ),
    ];
    assert_eq!(
        rest,
        expected.map(|(path, what)| (path.to_owned(), what.to_owned()))
    );
}

#[test]
fn the_frame_can_be_chosen() {
    let mut stage = open_text(
        "frames",
        r#"(
            metersPerUnit = 1
            startTimeCode = 2
        )
        def Cube "Box"
        {
            double3 xformOp:translate.timeSamples = {
                1: (0, 0, 0),
                3: (4, 0, 0),
            }
            uniform token[] xformOpOrder = ["xformOp:translate"]
        }"#,
    );
    let middle = |stage: &mut Stage| stage.read().unwrap().objects[0].to_world.translation;
    assert_eq!(middle(&mut stage), dvec3(2.0, 0.0, 0.0));
    stage.show_frame(3.0);
    assert_eq!(middle(&mut stage), dvec3(4.0, 0.0, 0.0));
}

#[test]
fn a_file_says_how_its_time_goes() {
    let time = |header: &str| open_text("time", &format!("(\n{header}\n)")).time();
    for (header, frames_a_second, pictures_a_second) in [
        ("", 24.0, 24.0),
        ("timeCodesPerSecond = 60", 60.0, 60.0),
        ("framesPerSecond = 30", 30.0, 30.0),
        // It counts in seconds.
        ("timeCodesPerSecond = 1\nframesPerSecond = 25", 1.0, 25.0),
        ("timeCodesPerSecond = 0", 24.0, 24.0),
    ] {
        let right = Time {
            ends: None,
            frames_a_second,
            pictures_a_second,
        };
        assert_eq!(time(header), right, "{header}");
        let ends = format!("startTimeCode = 10\nendTimeCode = 34.5\n{header}");
        let right = Time {
            ends: Some([10.0, 34.5]),
            ..right
        };
        assert_eq!(time(&ends), right, "{header}");
    }
    assert_eq!(time("startTimeCode = 3\nendTimeCode = 3").ends, None);
    assert_eq!(time("startTimeCode = 3\nendTimeCode = 1").ends, None);
}

/// Where a file says how fast points and copies are, the next frame it has does not count.
#[test]
fn points_and_copies_go_on_by_their_speed() {
    let mut stage = open_text(
        "speed",
        r#"(
            metersPerUnit = 1
            timeCodesPerSecond = 24
        )
        def PointInstancer "Points"
        {
            rel prototypes = </Points/Box>
            int[] protoIndices = [0]
            point3f[] positions.timeSamples = {
                1: [(0, 0, 0)],
                11: [(9, 0, 0)],
            }
            vector3f[] velocities.timeSamples = {
                1: [(0, 24, 0)],
                11: [(0, 0, 0)],
            }
            def Cube "Box"
            {
            }
        }
        def Mesh "Sail"
        {
            uniform token subdivisionScheme = "none"
            int[] faceVertexCounts = [3]
            int[] faceVertexIndices = [0, 1, 2]
            point3f[] points.timeSamples = {
                1: [(0, 0, 0), (1, 0, 0), (0, 1, 0)],
                11: [(9, 0, 0), (9, 0, 0), (9, 0, 0)],
            }
            vector3f[] velocities.timeSamples = {
                1: [(0, 0, 24), (0, 0, 24), (0, 0, 48)],
                11: [(0, 0, 0), (0, 0, 0), (0, 0, 0)],
            }
        }"#,
    );
    stage.show_frame(3.0);
    let scene = stage.read().unwrap();
    let [(_, copy), (_, sail)] = &objects(&scene)[..] else {
        panic!("{:?}", paths(&scene))
    };
    assert_eq!(copy.to_world.translation, dvec3(0.0, 2.0, 0.0));
    assert_eq!(
        scene.shapes[sail.shape as usize].points,
        [
            vec3(0.0, 0.0, 2.0),
            vec3(1.0, 0.0, 2.0),
            vec3(0.0, 1.0, 4.0)
        ]
    );
}

/// OpenUSD leaves out a prototype while all its copies are switched off. That it is another one
/// at this frame, it only tells if somebody has looked at the copies before.
#[test]
fn a_frame_switches_off_the_copies_of_another_prototype() {
    let mut stage = open_text(
        "switched-off",
        r#"def PointInstancer "Things" (
            inactiveIds = [1]
        )
        {
            rel prototypes = [</Things/Box>, </Things/Ball>]
            int[] protoIndices.timeSamples = {
                0: [0, 1],
                10: [1, 0],
            }
            point3f[] positions = [(0, 0, 0), (5, 0, 0)]
            def Xform "Box"
            {
                def Cube "Cube"
                {
                }
            }
            def Xform "Ball"
            {
                def Sphere "Sphere"
                {
                }
            }
        }"#,
    );
    stage.show_frame(10.0);
    assert_eq!(paths(&stage.read().unwrap()), ["/Things[0]/Sphere"]);
}

/// A copy without a number cannot be switched off. OpenUSD reads on behind the end of the list
/// and finds whatever lies there, often a zero.
#[test]
fn there_can_be_fewer_numbers_than_copies() {
    let scene = read_text(
        "few-numbers",
        r#"def PointInstancer "Things" (
            inactiveIds = [0, 7]
        )
        {
            rel prototypes = [</Things/Box>, </Things/Ball>]
            int[] protoIndices = [0, 0, 0, 1, 1]
            int64[] ids = [7, 8, 0]
            point3f[] positions = [(0, 0, 0), (1, 0, 0), (2, 0, 0), (3, 0, 0), (4, 0, 0)]
            def Cube "Box"
            {
            }
            def Sphere "Ball"
            {
            }
        }"#,
    );
    assert_eq!(paths(&scene), ["/Things[1]", "/Things[3]", "/Things[4]"]);
    assert_eq!(missing(&scene), []);
}

/// OpenUSD writes in front of a list for a negative number.
#[test]
fn copies_of_nothing_are_left_out() {
    let mut stage = open_text(
        "of-nothing",
        r#"def PointInstancer "Things" (
            inactiveIds = [4]
        )
        {
            rel prototypes = [</Things/Box>, </Things/Ball>]
            int[] protoIndices.timeSamples = {
                0: [0, 1, 0, 1, 0, 1],
                10: [0, -1, 1, 2147483647, -5],
            }
            point3f[] positions = [
                (0, 0, 0), (1, 0, 0), (2, 0, 0), (3, 0, 0), (4, 0, 0), (5, 0, 0)
            ]
            def Cube "Box"
            {
            }
            def Sphere "Ball"
            {
            }
        }"#,
    );
    let scene = stage.read().unwrap();
    assert_eq!((paths(&scene).len(), missing(&scene)), (5, vec![]));
    stage.show_frame(10.0);
    let scene = stage.read().unwrap();
    assert_eq!(paths(&scene), ["/Things[0]", "/Things[2]"]);
    let what = "Nothing says what some of its copies are. Copies left out: 3.";
    assert_eq!(missing(&scene), [("/Things".into(), what.into())]);
}

#[test]
fn a_file_that_has_changed_is_read_again() {
    // Somebody looks at it, saves it again in another program and opens it once more.
    let _before = open_text("changed", "def Cube \"Old\"\n{\n}");
    let after = read_text("changed", "def Cube \"New\"\n{\n}");
    assert_eq!(paths(&after), ["/New"]);
}

#[test]
fn files_that_cannot_be_opened_say_why() {
    let error = Stage::open("nowhere.usda").unwrap_err();
    assert!(
        matches!(&error, Error::Open { path, reason } if path == "nowhere.usda" && !reason.is_empty()),
        "{error}"
    );

    let unit = |length: &str| {
        let error = try_to_open_text("unit", &format!("(\n    metersPerUnit = {length}\n)"));
        error.unwrap_err().to_string()
    };
    assert!(unit("0").ends_with(".usda: its unit is 0 meters long"));
    assert!(unit("-1").ends_with(".usda: its unit is -1 meters long"));
    assert!(unit("nan").ends_with(".usda: its unit is NaN meters long"));
}

#[test]
fn a_broken_part_does_not_stop_the_rest() {
    let mut stage = open_text(
        "broken",
        r#"(
            renderSettingsPrimPath = "/Nowhere"
        )
        def Cube "Good"
        {
        }
        def Xform "Flat"
        {
            matrix4d xformOp:transform = ( (0, 0, 0, 0), (0, 1, 0, 0), (0, 0, 1, 0), (0, 0, 0, 1) )
            uniform token[] xformOpOrder = ["!invert!xformOp:transform"]
            def Cube "Inside"
            {
            }
        }
        class Xform "Chair"
        {
            def Cube "Seat"
            {
            }
        }
        def Xform "First" (
            instanceable = true
            references = </Chair>
        )
        {
        }
        def Xform "Second" (
            instanceable = true
            references = </Chair>
        )
        {
            matrix4d xformOp:transform = ( (0, 0, 0, 0), (0, 1, 0, 0), (0, 0, 1, 0), (0, 0, 0, 1) )
            uniform token[] xformOpOrder = ["!invert!xformOp:transform"]
        }"#,
    );
    let why = "Cannot invert singular transform op with value ( (0, 0, 0, 0), (0, 1, 0, 0), (0, 0, 1, 0), (0, 0, 0, 1) )";
    // OpenUSD keeps what it worked out the first time, and would not complain again by itself.
    for _ in 0..2 {
        let scene = stage.read().unwrap();
        assert_eq!(paths(&scene), ["/First/Seat", "/Good"]);
        assert_eq!(
            missing(&scene),
            [
                (
                    "/".into(),
                    "Its render settings cannot be read: Hydra has nothing at /Nowhere.".into()
                ),
                (
                    "/Flat/Inside".into(),
                    format!("It cannot be read and is left out: {why}.")
                ),
                (
                    "/Second".into(),
                    format!("It cannot be read: {why}. Copies left out, with this one: 1.")
                ),
            ]
        );
    }
}

#[test]
fn instancers_say_what_they_lack() {
    let scene = read_text(
        "lacking",
        r#"def PointInstancer "Colors"
        {
            rel prototypes = </Colors/A>
            int[] protoIndices = [0, 0, 0]
            point3f[] positions = [(0, 0, 0), (5, 0, 0), (9, 0, 0)]
            color3f[] primvars:displayColor = [(1, 0, 0), (0, 1, 0)] (
                interpolation = "vertex"
            )
            def Cube "A"
            {
            }
        }
        def PointInstancer "Places"
        {
            rel prototypes = </Places/A>
            int[] protoIndices = [0, 0, 0]
            def Cube "A"
            {
            }
        }
        def Xform "Loop"
        {
            def PointInstancer "Points"
            {
                rel prototypes = </Loop>
                int[] protoIndices = [0]
                point3f[] positions = [(0, 0, 0)]
            }
        }
        def PointInstancer "Nothing"
        {
        }
        def PointInstancer "Off" (
            inactiveIds = [0]
        )
        {
            rel prototypes = </Off/A>
            int[] protoIndices = [0]
            point3f[] positions = [(0, 0, 0)]
            def Cube "A"
            {
            }
        }
        class "Forest"
        {
            def PointInstancer "Trees"
            {
                rel prototypes = [</Tree>, </Forest/Trees/Bush>]
                int[] protoIndices = [0, 1, 0]
                point3f[] positions = [(0, 0, 0), (5, 0, 0), (9, 0, 0)]
                def Cube "Bush"
                {
                }
            }
        }
        def Cube "Tree"
        {
        }
        def Xform "West" (
            instanceable = true
            references = </Forest>
        )
        {
        }
        def Xform "East" (
            instanceable = true
            references = </Forest>
        )
        {
        }"#,
    );
    let expected = [
        "/Colors[0]",
        "/Colors[1]",
        "/Colors[2]",
        "/East/Trees[1]",
        "/Tree",
        "/West/Trees[1]",
    ];
    assert_eq!(paths(&scene), expected);
    assert!(scene.objects.iter().all(|object| object.color.is_none()));
    let expected = [
        (
            "/Colors",
            "It has 2 colors, but needs 3. They are not used.",
        ),
        (
            "/East/Trees",
            "Hydra cannot copy /Tree into a native instance. Copies left out: 4.",
        ),
        (
            "/Loop/Points",
            "It has places for copies, but Hydra finds nothing to copy.",
        ),
        (
            "/Places[0]",
            "Nothing says where its copies are. Copies left out, with this one: 3.",
        ),
    ];
    assert_eq!(
        missing(&scene),
        expected.map(|(path, what)| (path.into(), what.into()))
    );
}

/// Inside of copies Hydra has names of its own for everything, and one of them is a number that
/// is not always the same.
#[test]
fn prototypes_that_are_not_there_have_the_names_of_the_file() {
    let scene = read_text(
        "switched-off",
        r#"class Xform "Wall"
        {
            def PointInstancer "Windows"
            {
                rel prototypes = </Wall/Windows/Pane>
                int[] protoIndices = [0, 0]
                point3f[] positions = [(0, 0, 0), (1, 0, 0)]
                def Cube "Pane" (
                    active = false
                )
                {
                }
            }
        }
        def "House" (
            references = </Wall>
        )
        {
        }
        def "Left" (
            instanceable = true
            references = </Wall>
        )
        {
        }
        def PointInstancer "Street"
        {
            rel prototypes = </Street/House>
            int[] protoIndices = [0, 0, 0]
            point3f[] positions = [(0, 0, 0), (0, 0, 5), (0, 0, 9)]
            int64[] invisibleIds = [0]
            def "House" (
                references = </Wall>
            )
            {
                def "Shed" (
                    instanceable = true
                    references = </Wall>
                )
                {
                }
            }
        }"#,
    );
    let gone = |place: &str, name: &str, count: usize| {
        let what = format!(
            "Hydra has nothing at {name}/Windows/Pane, and skips what is in a `class`. Copies \
             left out: {count}."
        );
        (format!("{place}/Windows"), what)
    };
    let expected = [
        gone("/House", "/House", 2),
        gone("/Left", "/Left", 2),
        // What the first copy of it is called, and where the file has it.
        gone("/Street[1]/Shed", "/Street[1]/Shed", 4),
        gone("/Street[1]", "/Street/House", 4),
    ];
    assert_eq!(missing(&scene), expected);
}

/// A mesh can have `normals` and `primvars:normals`. Then the second ones count.
#[test]
fn normals_can_be_there_twice() {
    let with = |more: &str| {
        let text = format!(
            r#"def Mesh "Card"
            {{
                uniform token subdivisionScheme = "none"
                int[] faceVertexCounts = [3]
                int[] faceVertexIndices = [0, 1, 2]
                point3f[] points = [(0, 0, 0), (1, 0, 0), (0, 1, 0)]
                normal3f[] normals = [(0, 0, 1)] ( interpolation = "constant" )
                {more}
            }}"#
        );
        let scene = read_text("twice", &text);
        assert_eq!(missing(&scene), []);
        scene.shapes[0].normals.clone()
    };
    assert_eq!(with(""), Some(Values::Everywhere(Vec3::Z)));
    let each = Some(Values::Points(vec![Vec3::Y, Vec3::X, Vec3::Y]));
    let vertex = r#"( interpolation = "vertex" )"#;
    let written_out =
        format!("normal3f[] primvars:normals = [(0, 1, 0), (1, 0, 0), (0, 1, 0)] {vertex}");
    assert_eq!(with(&written_out), each);
    let from_a_list = format!(
        "normal3f[] primvars:normals = [(0, 1, 0), (1, 0, 0)] {vertex}
        int[] primvars:normals:indices = [0, 1, 0]"
    );
    assert_eq!(with(&from_a_list), each);
}

#[test]
fn what_is_not_a_number_is_named() {
    let scene = read_text(
        "numbers",
        r#"def Cube "Color"
        {
            color3f[] primvars:displayColor = [(nan, 0, 0)]
        }
        def Sphere "Size"
        {
            double radius = nan
        }
        def Mesh "Points"
        {
            uniform token subdivisionScheme = "none"
            int[] faceVertexCounts = [3]
            int[] faceVertexIndices = [0, 1, 2]
            point3f[] points = [(0, 0, 0), (1, 0, inf), (0, 1, 0)]
        }
        def Cube "Place"
        {
            double3 xformOp:translate = (nan, 0, 0)
            uniform token[] xformOpOrder = ["xformOp:translate"]
        }
        def RectLight "Rectangle"
        {
            float inputs:intensity = inf
        }
        def SphereLight "Spot" (
            prepend apiSchemas = ["ShapingAPI"]
        )
        {
            float inputs:shaping:focus = nan
        }
        def DomeLight "Dome"
        {
            float inputs:exposure = nan
        }
        def Camera "Camera"
        {
            float horizontalApertureOffset = nan
        }"#,
    );
    assert_eq!(paths(&scene), ["/Color"]);
    let expected = [
        (
            "/Camera",
            "Something about it is not a number. It is left out.",
        ),
        (
            "/Color",
            "Some of its colors are not numbers. They are not used.",
        ),
        (
            "/Dome",
            "Its brightness, size or beam is not a number. It is left out.",
        ),
        (
            "/Place",
            "Its transform holds something that is not a number. It is left out.",
        ),
        (
            "/Points",
            "Some of its points are not numbers. It is left out.",
        ),
        (
            "/Rectangle",
            "Its brightness, size or beam is not a number. It is left out.",
        ),
        ("/Size", "One of its sizes is not a length. It is left out."),
        (
            "/Spot",
            "Its brightness, size or beam is not a number. It is left out.",
        ),
    ];
    assert_eq!(
        missing(&scene),
        expected.map(|(path, what)| (path.into(), what.into()))
    );
}

#[test]
fn a_strand_and_a_ribbon_report_geometry_and_shading_separately() {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/src/stage/tests/brush.usda");
    let scene = Stage::open(path).unwrap().read().unwrap();
    assert_eq!(
        paths(&scene),
        ["/World/Ribbon", "/World/Strand"],
        "{:?}",
        missing(&scene)
    );
    let strand = &objects(&scene)[1].1;
    let shape = &scene.shapes[strand.shape as usize];
    let curves = shape.curves.as_ref().unwrap();
    assert!(shape.triangles.is_empty());
    assert_eq!(shape.points, [vec3(-0.3, -0.5, 0.), vec3(-0.3, 0.5, 0.)]);
    assert_eq!(curves.counts, [2]);
    assert_eq!(curves.radii, [0.1, 0.1]);
    assert_eq!(strand.material, objects(&scene)[0].1.material);
    let brush = &scene.materials[scene.objects[0].material.unwrap() as usize];
    assert_eq!(brush.path, "/World/Brush");
    assert_eq!(brush.surface_shader(), Some("UsdPreviewSurface"));
    let notes = missing(&scene);
    assert!(
        notes.iter().all(|(path, _)| path == "/World/Brush"),
        "{notes:?}"
    );
    assert!(
        notes.iter().any(|(_, why)| why.contains("ND_surface")),
        "{notes:?}"
    );
}
