//! Materials that change, and things that get other ones.

use std::collections::HashMap;

use glam::{Vec3, Vec4, vec4};
use n3_render::wgpu::TextureFormat;

use super::live::Live;
use super::{MATERIALS, follow_text, only, picture, say};
use crate::material::Act;
use crate::scene::{NamedValues, Scene, Shape, Values};
use crate::stage::Stage;

fn live() -> Live {
    Live::new(Stage::open(MATERIALS).unwrap())
}

/// Everything that is at a path: the names of the materials and the shapes' values.
fn at(scene: &Scene, path: &str) -> Vec<(String, Vec<String>)> {
    let objects = (0..scene.objects.len()).filter(|&index| scene.object_path(index) == path);
    let found = objects.map(|index| {
        let object = &scene.objects[index];
        let material = object.material.map_or("", |material| {
            let path = &scene.materials[material as usize].path;
            path.trim_start_matches("/Looks/")
        });
        let named = &scene.shapes[object.shape as usize].named;
        let named = named.iter().map(|(name, _)| name.to_string());
        (material.to_owned(), named.collect())
    });
    let mut found: Vec<_> = found.collect();
    found.sort();
    found
}

fn piece(material: &str, values: &[&str]) -> (String, Vec<String>) {
    (
        material.to_owned(),
        values.iter().map(|&name| name.to_owned()).collect(),
    )
}

#[test]
fn every_piece_has_what_its_material_wants() {
    let live = live();
    let scene = live.scene();
    assert_eq!(scene.missing, []);
    assert_eq!(
        at(&scene, "/Room/Table"),
        [
            piece("Cloth", &["st", "tangents of st"]),
            piece("Paint", &[]),
            piece("Stone", &["dirt"]),
        ]
    );
    // Without places on the material's pictures, a ball has no use for them.
    assert_eq!(at(&scene, "/Room/Ball"), [piece("Stone", &["dirt"])]);
    assert_eq!(at(&scene, "/Room/Napkins[2]"), [piece("Colored", &[])]);
    assert_eq!(at(&scene, "/Room/Napkins[0]").len(), 1);
    let looks = scene
        .materials
        .iter()
        .filter_map(|material| material.look.as_ref());
    let pictures: Vec<usize> = looks.map(|(_, pictures)| pictures.len()).collect();
    assert_eq!(
        (scene.pictures.len(), pictures.iter().sum::<usize>()),
        (2, 2)
    );
}

#[test]
fn a_slider_is_one_change() {
    let mut live = live();
    for roughness in [0.5, 0.75] {
        let what = format!("float inputs:roughness = {roughness}");
        say(&mut live, "/Looks/Paint/Surface", &what);
        let expected = only(|work, sent| {
            (work.described, work.materials_read, sent.materials) = (0, 1, 1);
        });
        assert_eq!(live.update(), expected);
    }
    // Said again, it is no change.
    say(
        &mut live,
        "/Looks/Paint/Surface",
        "float inputs:roughness = 0.75\nfloat inputs:ior = 1.5",
    );
    assert_eq!(live.update(), only(|work, _| work.materials_read = 1));
}

#[test]
fn pictures_come_and_go() {
    let mut live = live();
    let file = |name: &str| format!("asset inputs:file = @{}@", picture(name));
    let before = live.scene().pictures.len();
    say(&mut live, "/Looks/Cloth/Pattern", &file("fmt_8bit.png"));
    let expected = only(|work, sent| {
        (work.materials_read, sent.materials) = (1, 1);
        sent.pictures = 2;
    });
    assert_eq!(live.update(), expected, "one comes and one goes");
    // This one is there already, but as numbers and not as colors.
    say(&mut live, "/Looks/Cloth/Pattern", &file("tile_normal.png"));
    assert_eq!(live.update(), expected);
    let raw = "\ntoken inputs:sourceColorSpace = \"raw\"";
    say(
        &mut live,
        "/Looks/Cloth/Pattern",
        &(file("tile_normal.png") + raw),
    );
    let expected = only(|work, sent| {
        (work.materials_read, sent.materials, sent.pictures) = (1, 1, 1);
    });
    assert_eq!(live.update(), expected, "now it is the same");
    assert_eq!(live.scene().pictures.len(), before - 1);

    say(&mut live, "/Looks/Cloth/Pattern", &file("nowhere.png"));
    live.update();
    let missing = live.scene().missing;
    assert_eq!(missing.len(), 1, "{missing:?}");
    assert_eq!(missing[0].path, "/Looks/Cloth");
    assert!(
        missing[0].what.contains("nowhere.png was not found"),
        "{missing:?}"
    );
}

#[test]
fn a_material_can_ask_for_other_values() {
    let mut live = live();
    let other = "string inputs:geomprop = \"displayColor\"";
    say(&mut live, "/Looks/Stone/Dirt", other);
    // Now the table and the ball need other values, but nothing else does.
    let work = live.update();
    assert_eq!((work.materials_read, work.shapes_read), (1, 2));
    assert_eq!(
        work.sent.objects, 1,
        "without the dirt, the ball is like the bead"
    );
    let scene = live.scene();
    assert_eq!(
        at(&scene, "/Room/Table")[2],
        piece("Stone", &["displayColor"])
    );
    // A value of its own needs no shapes at all.
    let constant =
        "color3f inputs:base_color = (1, 1, 1)\ncolor3f inputs:base_color.connect = None";
    say(&mut live, "/Looks/Stone/Surface", constant);
    live.update();
    assert_eq!(at(&live.scene(), "/Room/Table")[2], piece("Stone", &[]));
}

/// Whoever has it is told that it lights others now or does not do so any more. Its shape stays.
#[test]
fn a_material_can_become_a_drawing() {
    let mut live = live();
    let unlit = |live: &Live| {
        let scene = live.scene();
        let all = (0..scene.objects.len()).filter(|&index| scene.objects[index].is_unlit);
        all.map(|index| scene.object_path(index))
            .collect::<Vec<_>>()
    };
    assert_eq!(unlit(&live), [""; 0]);
    let expected = only(|work, sent| {
        (work.materials_read, work.shapes_read) = (1, 2);
        (sent.materials, sent.objects) = (1, 2);
    });
    let id = |id: &str| format!("uniform token info:id = \"{id}\"");
    say(&mut live, "/Looks/Paint/Surface", &id("ND_surface_unlit"));
    assert_eq!(live.update(), expected);
    assert_eq!(unlit(&live), ["/Room/Table", "/Room/Box"]);
    say(&mut live, "/Looks/Paint/Surface", &id("UsdPreviewSurface"));
    assert_eq!(live.update(), expected);
    assert_eq!(unlit(&live), [""; 0]);
}

#[test]
fn another_binding_is_one_object_for_each_copy() {
    let mut live = live();
    let bind = |to: &str| format!("rel material:binding = </Looks/{to}>");
    say(&mut live, "/Room/Box", &bind("Stone"));
    // The box now needs the dirt that the stone shows.
    let expected = only(|work, sent| {
        (work.described, work.shapes_read, sent.shapes, sent.objects) = (1, 1, 1, 1);
    });
    assert_eq!(live.update(), expected);

    say(&mut live, "/Room/Napkins/Square", &bind("Paint"));
    let work = live.update();
    assert_eq!(work.materials_read, 0);
    // The box has its own material again, too.
    assert_eq!(work.sent.objects, 4);
    // Nobody has the cloth any more but a part of the table.
    assert_eq!(work.sent.pictures, 0);
}

#[test]
fn faces_get_other_materials() {
    let mut live = live();
    let bind = |to: &str| format!("rel material:binding = </Looks/{to}>");
    say(&mut live, "/Room/Table/Left", &bind("Colored"));
    let work = live.update();
    assert_eq!((work.described, work.shapes_read), (1, 1));
    assert_eq!(work.sent.objects, 1, "the others stay as they are");
    assert_eq!(
        at(&live.scene(), "/Room/Table"),
        [
            piece("Colored", &["displayColor"]),
            piece("Paint", &[]),
            piece("Stone", &["dirt"]),
        ]
    );
    // The same material as the rest of the table.
    say(&mut live, "/Room/Table/Left", &bind("Paint"));
    live.update();
    let count = |live: &Live| -> Vec<(String, usize)> {
        let scene = live.scene();
        let objects = (0..scene.objects.len())
            .filter(|&index| scene.object_path(index) == "/Room/Table")
            .map(|index| {
                let object = scene.objects[index];
                let material = object.material.unwrap() as usize;
                let triangles = scene.shapes[object.shape as usize].triangles.len();
                (scene.materials[material].path.clone(), triangles)
            });
        let mut objects: Vec<_> = objects.collect();
        objects.sort();
        objects
    };
    let expect = |name: &str, triangles| (format!("/Looks/{name}"), triangles);
    assert_eq!(count(&live), [expect("Paint", 3), expect("Stone", 2)]);

    say(&mut live, "/Room/Table/Left", "int[] indices = [0, 1, 2]");
    live.update();
    // The one that comes last wins the second face.
    assert_eq!(count(&live), [expect("Cloth", 3), expect("Stone", 2)]);
    let missing = live.scene().missing;
    assert_eq!(missing.len(), 1, "{missing:?}");
    assert!(missing[0].what.contains("several parts"), "{missing:?}");

    say(&mut live, "/Room/Table/Left", "int[] indices = [0, 7, -1]");
    live.update();
    assert_eq!(
        count(&live),
        [expect("Cloth", 2), expect("Paint", 1), expect("Stone", 2)]
    );
    let missing = live.scene().missing;
    assert_eq!(missing.len(), 1, "{missing:?}");
    assert!(missing[0].what.contains("has the face 7"), "{missing:?}");
}

#[test]
fn parts_of_a_smooth_mesh_have_no_seam() {
    // A cube from -1 to 1. Every side shows the whole picture, and only the top is bumpy.
    let live = follow_text(
        "parts",
        &format!(
            r#"def Mesh "Stone" (
                prepend apiSchemas = ["MaterialBindingAPI"]
            )
            {{
                int[] faceVertexCounts = [4, 4, 4, 4, 4, 4]
                int[] faceVertexIndices = [
                    0, 3, 2, 1,  0, 1, 5, 4,  1, 2, 6, 5,  2, 3, 7, 6,  3, 0, 4, 7,  4, 5, 6, 7
                ]
                point3f[] points = [
                    (-1, -1, -1), (1, -1, -1), (1, 1, -1), (-1, 1, -1),
                    (-1, -1, 1), (1, -1, 1), (1, 1, 1), (-1, 1, 1)
                ]
                texCoord2f[] primvars:st = [
                    (0, 0), (1, 0), (1, 1), (0, 1), (0, 0), (1, 0), (1, 1), (0, 1),
                    (0, 0), (1, 0), (1, 1), (0, 1), (0, 0), (1, 0), (1, 1), (0, 1),
                    (0, 0), (1, 0), (1, 1), (0, 1), (0, 0), (1, 0), (1, 1), (0, 1)
                ] ( interpolation = "faceVarying" )
                rel material:binding = </Plain>

                def GeomSubset "Top" (
                    prepend apiSchemas = ["MaterialBindingAPI"]
                )
                {{
                    uniform token elementType = "face"
                    uniform token familyName = "materialBind"
                    int[] indices = [5]
                    rel material:binding = </Bumpy>
                }}
            }}

            def Material "Plain"
            {{
                token outputs:surface.connect = </Plain/Surface.outputs:surface>

                def Shader "Surface"
                {{
                    uniform token info:id = "UsdPreviewSurface"
                    token outputs:surface
                }}
            }}

            def Material "Bumpy"
            {{
                token outputs:surface.connect = </Bumpy/Surface.outputs:surface>

                def Shader "Surface"
                {{
                    uniform token info:id = "UsdPreviewSurface"
                    normal3f inputs:normal.connect = </Bumpy/Bumps.outputs:rgb>
                    token outputs:surface
                }}

                def Shader "Bumps"
                {{
                    uniform token info:id = "UsdUVTexture"
                    asset inputs:file = @{}@
                    float2 inputs:st.connect = </Bumpy/Places.outputs:result>
                    token inputs:sourceColorSpace = "raw"
                    float4 inputs:scale = (2, 2, 2, 1)
                    float4 inputs:bias = (-1, -1, -1, 0)
                    float3 outputs:rgb
                }}

                def Shader "Places"
                {{
                    uniform token info:id = "UsdPrimvarReader_float2"
                    string inputs:varname = "st"
                    float2 outputs:result
                }}
            }}"#,
            picture("tile_normal.png")
        ),
    );
    let scene = live.scene();
    assert_eq!(scene.missing, []);
    let wants = ["st", "tangents of st"];
    assert_eq!(
        at(&scene, "/Stone"),
        [piece("/Bumpy", &wants), piece("/Plain", &[])]
    );

    let shape = |material: &str| {
        let material = scene.materials.iter().position(|m| m.path == material);
        let object = scene
            .objects
            .iter()
            .find(|object| object.material.map(|material| material as usize) == material);
        &scene.shapes[object.unwrap().shape as usize]
    };
    let (top, rest) = (shape("/Bumpy"), shape("/Plain"));
    // A cube is the same from all sides, so its smooth surface is as well.
    assert_eq!(rest.triangles.len(), 5 * top.triangles.len());
    assert!(top.triangles.len() > 8);
    let side_on_top = |shape: &Shape, triangle: &[u32; 3]| {
        let middle: Vec3 = triangle.iter().map(|&p| shape.points[p as usize]).sum();
        middle.z > middle.x.abs() && middle.z > middle.y.abs()
    };
    assert!(top.triangles.iter().all(|t| side_on_top(top, t)));
    assert!(!rest.triangles.iter().any(|t| side_on_top(rest, t)));

    // Where they meet, both have the same points with the same normals.
    let normals = |shape: &Shape| match &shape.normals {
        Some(Values::Points(normals)) => normals.clone(),
        other => panic!("one normal for each point, not {other:?}"),
    };
    let bits = |v: Vec3| v.to_array().map(f32::to_bits);
    let (top_normals, rest_normals) = (normals(top), normals(rest));
    let known = rest.points.iter().zip(&rest_normals);
    let known: HashMap<_, _> = known.map(|(p, n)| (bits(*p), bits(*n))).collect();
    let shared = top
        .points
        .iter()
        .zip(&top_normals)
        .filter(|(point, normal)| {
            let other = known.get(&bits(**point));
            assert!(other.is_none_or(|&other| other == bits(**normal)));
            other.is_some()
        });
    let sides = 4 * (top.points.len() as f32).sqrt() as usize - 4;
    assert_eq!(shared.count(), sides);

    // The picture lies on the top as it lay on the cage: its first direction is X.
    let Some(NamedValues::Two(Values::Corners(places))) = top.named("st") else {
        panic!("a place on the picture for each corner");
    };
    let Some(NamedValues::Four(Values::Corners(tangents))) = top.named("tangents of st") else {
        panic!("a tangent for each corner");
    };
    for (triangle, (places, tangents)) in top.triangles.iter().zip(places.iter().zip(tangents)) {
        for ((&point, place), tangent) in triangle.iter().zip(places).zip(tangents) {
            let point = top.points[point as usize];
            assert!((place.x - 0.5) * point.x >= -1e-6 && (place.y - 0.5) * point.y >= -1e-6);
            assert!(tangent.x > 0.7 && tangent.w == 1.0, "{tangent}");
        }
    }
}

#[test]
fn a_part_comes_and_goes() {
    let mut live = live();
    let gone = "over \"Right\" (\nactive = false\n)\n{\n}\n";
    for (what, pieces) in [(gone, 2), ("", 3), (gone, 2)] {
        say(&mut live, "/Room/Table", what);
        live.update();
        assert_eq!(at(&live.scene(), "/Room/Table").len(), pieces);
    }
    // Those that are no faces do not count.
    say(
        &mut live,
        "/Room/Table/Right",
        "uniform token elementType = \"point\"",
    );
    live.update();
    let missing = live.scene().missing;
    assert_eq!(missing.len(), 1, "{missing:?}");
    assert!(missing[0].what.contains("Its part `Right`"), "{missing:?}");
}

#[test]
fn a_material_comes_and_goes() {
    let mut live = live();
    let gone = "over \"Paint\" (\nactive = false\n)\n{\n}\n";
    say(&mut live, "/Looks", gone);
    live.update();
    let scene = live.scene();
    let missing: Vec<_> = scene
        .missing
        .iter()
        .map(|missing| &missing.what[..])
        .collect();
    let nowhere = "Its material `Paint` is not in the scene.";
    assert_eq!(missing, [nowhere, nowhere]);
    // Without the material, the display color counts.
    assert_eq!(at(&scene, "/Room/Table")[0], piece("", &["displayColor"]));
    live.stage.overlay("");
    live.update();
    assert_eq!(live.scene().missing, []);
}

/// What is inside a material is not part of the scene, and nobody says when it changes. OpenUSD
/// answers all the same when somebody asks for it.
#[test]
fn a_material_inside_another_one_does_not_count() {
    let mut live = live();
    let inside =
        |what: &str| format!("def Material \"Looks\"\n{{\nover \"Stone\"\n{{\n{what}\n}}\n}}\n");
    for what in ["", "token outputs:mtlx:surface.connect = None", ""] {
        live.stage.overlay(&inside(what));
        live.update();
        let scene = live.scene();
        assert!(scene.materials.is_empty(), "{:?}", scene.materials);
        assert_eq!(at(&scene, "/Room/Ball"), [piece("", &[])]);
        let nowhere = |name: &str| format!("Its material `{name}` is not in the scene.");
        let of_the_ball = scene.missing.iter().filter(|it| it.path == "/Room/Ball");
        let of_the_ball: Vec<_> = of_the_ball.map(|it| it.what.clone()).collect();
        assert_eq!(of_the_ball, [nowhere("Stone")]);
    }
    live.stage.overlay("");
    live.update();
    assert_eq!(live.scene().missing, []);
    assert_eq!(at(&live.scene(), "/Room/Ball"), [piece("Stone", &["dirt"])]);
}

#[test]
fn a_material_that_cannot_be_read_leaves_the_color() {
    let mut live = live();
    let unknown = "uniform token info:id = \"MyOwnSurface\"";
    say(&mut live, "/Looks/Paint/Surface", unknown);
    live.update();
    let scene = live.scene();
    assert_eq!(
        at(&scene, "/Room/Table")[1],
        piece("Paint", &["displayColor"])
    );
    let missing: Vec<_> = scene
        .missing
        .iter()
        .map(|missing| &missing.path[..])
        .collect();
    assert_eq!(missing, ["/Looks/Paint"], "{:?}", scene.missing);
    assert!(
        scene.missing[0].what.contains("MyOwnSurface"),
        "{:?}",
        scene.missing
    );
}

#[test]
fn hiding_keeps_materials() {
    let mut live = live();
    let hidden = "token visibility = \"invisible\"";
    for text in [hidden, "", hidden, ""] {
        say(&mut live, "/Room", text);
        let work = live.update();
        assert_eq!((work.shapes_read, work.materials_read), (0, 0));
        assert_eq!((work.sent.shapes, work.sent.pictures), (0, 0));
        assert_eq!(work.sent.objects, 9);
    }
    // It changes while nobody sees it.
    let red = "over \"Looks\"\n{\nover \"Paint\"\n{\nover \"Surface\"\n{\ncolor3f inputs:diffuseColor = (1, 0, 0)\n}\n}\n}\n";
    let hidden = format!("over \"Room\"\n{{\n{hidden}\n}}\n{red}");
    live.stage.overlay(&hidden);
    assert_eq!(live.update().materials_read, 1);
    live.stage.overlay(red);
    assert_eq!(live.update().materials_read, 0);
    let scene = live.scene();
    let paint = scene
        .materials
        .iter()
        .find(|material| material.path.ends_with("Paint"));
    let (look, _) = paint.unwrap().look.as_ref().unwrap();
    assert_eq!(look.settings.base_color, Vec3::X);
}

/// By itself, OpenUSD follows links like these until its stack is full.
#[test]
fn links_in_a_circle_end_nothing() {
    let stone = |rest: &str| format!("over \"Stone\"\n{{\n{rest}\n}}\n");
    // Nothing waits for itself here: the graph is only gone through twice.
    let twice = r#"
over "Surface"
{
    color3f inputs:base_color.connect = </Looks/Stone/Graph.outputs:last>
}
def NodeGraph "Graph"
{
    color3f inputs:in.connect = </Looks/Stone/Between.outputs:out>
    color3f outputs:first.connect = </Looks/Stone/Graph/First.outputs:out>
    color3f outputs:last.connect = </Looks/Stone/Graph/Last.outputs:out>
    def Shader "First"
    {
        uniform token info:id = "ND_constant_color3"
        color3f inputs:value = (0.25, 0.5, 0.75)
        color3f outputs:out
    }
    def Shader "Last"
    {
        uniform token info:id = "ND_multiply_color3"
        color3f inputs:in1.connect = </Looks/Stone/Graph.inputs:in>
        color3f inputs:in2 = (0.5, 0.5, 0.5)
        color3f outputs:out
    }
}
def Shader "Between"
{
    uniform token info:id = "ND_add_color3"
    color3f inputs:in1.connect = </Looks/Stone/Graph.outputs:first>
    color3f inputs:in2 = (0.25, 0.25, 0.25)
    color3f outputs:out
}
"#;
    let itself = r#"
over "Surface"
{
    color3f inputs:base_color.connect = </Looks/Stone/Surface.outputs:out>
}
"#;
    for (links, color, missing) in [
        (twice, Vec3::new(0.25, 0.375, 0.5), 0),
        (itself, Vec3::splat(0.8), 1),
    ] {
        let mut live = live();
        // Also what nothing in the circle has to do with makes OpenUSD go around.
        let aside = |color: &str| {
            let color = format!("color3f inputs:value = {color}\ncolor3f outputs:out");
            format!(
                "def Shader \"Aside\"\n{{\nuniform token info:id = \"ND_constant_color3\"\n{color}\n}}"
            )
        };
        for more in [
            "",
            "token visibility = \"inherited\"",
            "token outputs:other",
            &aside("(1, 0, 0)"),
            &aside("(0, 1, 0)"),
        ] {
            say(&mut live, "/Looks", &stone(&format!("{more}\n{links}")));
            live.update();
        }
        let scene = live.scene();
        assert_eq!(scene.missing.len(), missing, "{:?}", scene.missing);
        let mut materials = scene.materials.iter();
        let stone = materials.find(|material| material.path.ends_with("Stone"));
        let (look, _) = stone.unwrap().look.as_ref().unwrap();
        assert_eq!(look.settings.base_color, color);
    }
}

/// By itself, OpenUSD neither tells about this nor forgets what was connected.
#[test]
fn a_material_can_lose_an_output() {
    let mut live = live();
    for (output, missing) in [
        ("mtlx:surface.connect = None", "It has no surface."),
        (
            "displacement.connect = </Looks/Paint/Surface.outputs:displacement>",
            "Its bumps that move the surface itself are left out.",
        ),
    ] {
        for (what, missing) in [
            (format!("token outputs:{output}"), vec![missing]),
            (String::new(), vec![]),
        ] {
            say(&mut live, "/Looks/Paint", &what);
            live.update();
            for scene in [live.scene(), live.stage.again().read().unwrap()] {
                let listed: Vec<_> = scene.missing.iter().map(|it| &it.what).collect();
                assert_eq!(listed, missing, "after `{what}`");
            }
        }
    }
}

/// Many files name their pictures at the top of a material, and further down what they mean.
#[test]
fn a_shader_says_what_a_picture_means() {
    let file = picture("tile_normal.png");
    let mut live = follow_text(
        "meaning",
        &format!(
            r#"
def Cube "Wall" (
    prepend apiSchemas = ["MaterialBindingAPI"]
)
{{
    rel material:binding = </Plaster>
}}
def Material "Plaster"
{{
    asset inputs:file = @{file}@
    token inputs:meaning = "sRGB"
    token outputs:surface.connect = </Plaster/Surface.outputs:surface>
    def Shader "Surface"
    {{
        uniform token info:id = "UsdPreviewSurface"
        color3f inputs:diffuseColor.connect = </Plaster/Picture.outputs:rgb>
        token outputs:surface
    }}
    def Shader "Picture"
    {{
        uniform token info:id = "UsdUVTexture"
        asset inputs:file.connect = </Plaster.inputs:file>
        token inputs:sourceColorSpace = "raw"
        float3 outputs:rgb
    }}
}}
"#
        ),
    );
    let format = |live: &Live| live.scene().pictures[0].format;
    assert_eq!(format(&live), TextureFormat::Rgba8Unorm);
    for (space, expected) in [
        (
            "token inputs:sourceColorSpace = \"sRGB\"",
            TextureFormat::Rgba8UnormSrgb,
        ),
        ("", TextureFormat::Rgba8Unorm),
        (
            "token inputs:sourceColorSpace.connect = </Plaster.inputs:meaning>",
            TextureFormat::Rgba8UnormSrgb,
        ),
    ] {
        say(&mut live, "/Plaster/Picture", space);
        live.update();
        assert_eq!(format(&live), expected, "{space}");
    }
}

/// Reading them takes time, and they take memory.
#[test]
fn hidden_things_do_not_need_their_pictures() {
    let text = r#"
def Cube "Box" (
    prepend apiSchemas = ["MaterialBindingAPI"]
)
{
    rel material:binding = </Paint>
    token visibility = "SHOWN"
}
def Material "Paint"
{
    token outputs:surface.connect = </Paint/Surface.outputs:surface>
    def Shader "Surface"
    {
        uniform token info:id = "UsdPreviewSurface"
        color3f inputs:diffuseColor.connect = </Paint/Colors.outputs:rgb>
        token outputs:surface
    }
    def Shader "Colors"
    {
        uniform token info:id = "UsdUVTexture"
        asset inputs:file = @FILE@
        float3 outputs:rgb
    }
}
"#;
    let text = text.replace("FILE", &picture("tiles.png"));
    for (shown, pictures) in [("inherited", 1), ("invisible", 0)] {
        let live = follow_text("hidden-pictures", &text.replace("SHOWN", shown));
        assert_eq!(live.target.sent.pictures, pictures, "{shown}");
    }
}

/// Hydra hands over what is animated for the frame that is shown.
#[test]
fn materials_are_animated() {
    let mut live = follow_text(
        "pulse",
        r#"
def Cube "Lamp" (
    prepend apiSchemas = ["MaterialBindingAPI"]
)
{
    rel material:binding = </Pulse>
}
def Material "Pulse"
{
    token outputs:surface.connect = </Pulse/Surface.outputs:surface>
    def Shader "Surface"
    {
        uniform token info:id = "UsdPreviewSurface"
        color3f inputs:diffuseColor.timeSamples = { 0: (0, 0, 0), 10: (1, 1, 1) }
        token outputs:surface
    }
}
"#,
    );
    live.stage.show_frame(5.0);
    let expected = only(|work, sent| (work.materials_read, sent.materials) = (1, 1));
    assert_eq!(live.update(), expected);
    let (look, _) = live.scene().materials[0].look.clone().unwrap();
    assert_eq!(look.settings.base_color, Vec3::splat(0.5));
}

/// Wherever an update stops, the next one repairs everything.
#[test]
fn after_a_failure_it_starts_again() {
    let mut live = live();
    let other = |step: &str, name: &str| {
        let file = picture(name);
        format!("over \"{step}\"\n{{\nasset inputs:file = @{file}@\n}}\n")
    };
    let change = other("Pattern", "fmt_8bit.png") + &other("Bumps", "fmt_16bit.png");
    let mut failures = 0;
    loop {
        live.stage.overlay("");
        live.update();
        say(&mut live, "/Looks/Cloth", &change);
        live.target.works_for = Some(failures);
        if live.follow().is_ok() {
            break;
        }
        // It starts again by taking everything away, and that can stop as well.
        live.target.works_for = Some(failures);
        assert!(live.follow().is_err());
        live.target.works_for = None;
        failures += 1;
        live.update();
    }
    assert!(failures > 4, "only {failures} calls could fail");
}

/// The values of a mesh that a material reads by name, whatever they are for.
#[test]
fn values_of_all_widths_are_handed_on() {
    let live = follow_text(
        "widths",
        r#"
def Mesh "Card" (
    prepend apiSchemas = ["MaterialBindingAPI"]
)
{
    uniform token subdivisionScheme = "none"
    int[] faceVertexCounts = [3]
    int[] faceVertexIndices = [0, 1, 2]
    point3f[] points = [(0, 0, 0), (1, 0, 0), (0, 1, 0)]
    float[] primvars:wear = [0, 0.5, 1] (
        interpolation = "vertex"
    )
    int[] primvars:wear:indices = None
    int primvars:number = 3
    half4[] primvars:four = [(1, 2, 3, 4)] (
        interpolation = "uniform"
    )
    color4f primvars:paint = (0.5, 0.25, 1, 0.25) (
        colorSpace = "srgb_texture"
    )
    rel material:binding = </All>
}
def Material "All"
{
    token outputs:mtlx:surface.connect = </All/Surface.outputs:out>
    def Shader "Surface"
    {
        uniform token info:id = "ND_open_pbr_surface_surfaceshader"
        color3f inputs:base_color.connect = </All/Moved.outputs:out>
        float inputs:base_metalness.connect = </All/Wear.outputs:out>
        color3f inputs:coat_color.connect = </All/Paint.outputs:out>
        float inputs:coat_weight.connect = </All/Four.outputs:outw>
        float inputs:specular_roughness.connect = </All/Number.outputs:out>
        token outputs:out
    }
    def Shader "Moved"
    {
        uniform token info:id = "ND_transformmatrix_vector3"
        vector3f inputs:in = (0.1, 0.2, 0.3)
        matrix3d inputs:mat = ( (1, 0, 0), (0, 2, 0), (0, 0.5, 1) )
        vector3f outputs:out
    }
    def Shader "Paint"
    {
        uniform token info:id = "ND_geompropvalue_color4"
        string inputs:geomprop = "paint"
        color4f outputs:out
    }
    def Shader "Wear"
    {
        uniform token info:id = "ND_geompropvalue_float"
        string inputs:geomprop = "wear"
        float outputs:out
    }
    def Shader "Read"
    {
        uniform token info:id = "ND_geompropvalue_vector4"
        string inputs:geomprop = "four"
        float4 outputs:out
    }
    def Shader "Four"
    {
        uniform token info:id = "ND_separate4_vector4"
        float4 inputs:in.connect = </All/Read.outputs:out>
        float outputs:outw
    }
    def Shader "Number"
    {
        uniform token info:id = "ND_geompropvalue_float"
        string inputs:geomprop = "number"
        float outputs:out
    }
}
"#,
    );
    let scene = live.scene();
    assert_eq!(scene.missing, []);
    let widths = scene.shapes[0].named.iter().map(|(name, values)| {
        let width = match values {
            NamedValues::One(_) => 1,
            NamedValues::Two(_) => 2,
            NamedValues::Three(_) => 3,
            NamedValues::Four(_) => 4,
        };
        (&**name, width)
    });
    let widths: Vec<_> = widths.collect();
    assert_eq!(
        widths,
        [("four", 4), ("number", 1), ("paint", 4), ("wear", 1)]
    );
    let Some(NamedValues::Four(Values::Everywhere(paint))) = scene.shapes[0].named("paint") else {
        panic!("{:?}", scene.shapes[0].named);
    };
    // A color for screens, but no less solid.
    let expected = vec4(0.214041, 0.050876, 1.0, 0.25);
    assert!((paint - expected).abs().max_element() < 1e-5, "{paint}");
    let (look, _) = scene.materials[0].look.as_ref().unwrap();
    // A matrix has nine numbers.
    let moved = look.settings.base_color - Vec3::new(0.1, 0.55, 0.3);
    assert!(moved.abs().max_element() < 1e-6, "{moved}");
    let named = look
        .steps
        .iter()
        .filter(|step| matches!(step.act, Act::Named { .. }));
    assert_eq!(named.count(), 4);
}

/// Nobody sees much of a picture that has no places on a shape.
#[test]
fn places_on_pictures_are_missed() {
    let photo = |inside: &str| {
        let binding = "prepend apiSchemas = [\"MaterialBindingAPI\"]";
        format!(" (\n{binding}\n)\n{{\nrel material:binding = </Photo>\n{inside}\n}}\n")
    };
    let card = |name: &str, places: &str| {
        let mesh = "uniform token subdivisionScheme = \"none\"
            int[] faceVertexCounts = [3]
            int[] faceVertexIndices = [0, 1, 2]
            point3f[] points = [(0, 0, 0), (1, 0, 0), (0, 1, 0)]\n";
        format!("def Mesh \"{name}\"{}", photo(&format!("{mesh}{places}")))
    };
    let vertex = "(\ninterpolation = \"vertex\"\n)";
    let live = follow_text(
        "places",
        &[
            card("Bare", ""),
            card("Flat", &format!("texCoord2f[] primvars:st = [(0, 0), (1, 0), (0, 1)] {vertex}")),
            card("Deep", &format!("texCoord3f[] primvars:st = [(0, 0, 9), (1, 0, 9), (0, 1, 9)] {vertex}")),
            card("Line", &format!("float[] primvars:st = [0, 1, 0] {vertex}")),
            format!("def Sphere \"Ball\"{}", photo("")),
            format!("def Xform \"Box\"\n{{\ntexCoord2f primvars:st = (0.5, 0.5)\ndef Sphere \"Ball\"{}}}\n", photo("")),
            format!(
                "def PointInstancer \"Row\"
                {{
                    rel prototypes = [</Row/Ball>, </Row/Other>]
                    int[] protoIndices = [0, 0, 1]
                    point3f[] positions = [(2, 0, 0), (4, 0, 0), (6, 0, 0)]
                    texCoord2f[] primvars:st = [(0.25, 0.25), (0.75, 0.25), (0.75, 0.75)] {vertex}
                    def Sphere \"Ball\"{0}
                    def Sphere \"Other\"{0}
                }}\n",
                photo("")
            ),
            r#"
def Material "Photo"
{
    token outputs:surface.connect = </Photo/Surface.outputs:surface>
    def Shader "Surface"
    {
        uniform token info:id = "UsdPreviewSurface"
        color3f inputs:diffuseColor.connect = [
            </Photo/Picture.outputs:rgb>,
            </Photo/Bumps.outputs:rgb>,
        ]
        normal3f inputs:normal.connect = </Photo/Bumps.outputs:rgb>
        token outputs:surface
    }
    def Shader "Picture"
    {
        uniform token info:id = "UsdUVTexture"
        asset inputs:file = @FILE@
        float2 inputs:st.connect = </Photo/Places.outputs:result>
        float3 outputs:rgb
    }
    def Shader "Bumps"
    {
        uniform token info:id = "UsdUVTexture"
        asset inputs:file = @FILE@
        token inputs:sourceColorSpace = "raw"
        float2 inputs:st.connect = </Photo/Places.outputs:result>
        float3 outputs:rgb
    }
    def Shader "Places"
    {
        uniform token info:id = "UsdPrimvarReader_float2"
        string inputs:varname = "st"
        float2 outputs:result
    }
}
"#
            .replace("FILE", &picture("tiles.png")),
        ]
        .concat(),
    );
    let scene = live.scene();
    let missing = scene
        .missing
        .iter()
        .map(|missing| (&*missing.path, &*missing.what));
    let bare = "It has no places called `st` for the pictures and patterns of its material.";
    assert_eq!(
        missing.collect::<Vec<_>>(),
        [
            ("/Ball", bare),
            ("/Bare", bare),
            (
                "/Line",
                "Its values called `st` have 1 number each, not 2. It counts for both."
            ),
            (
                "/Photo",
                "In its node `UsdPreviewSurface`, `diffuseColor` is connected to 2 nodes. Only the first one counts."
            ),
        ]
    );
    let both = ["st", "tangents of st"];
    for path in ["/Flat", "/Deep"] {
        assert_eq!(at(&scene, path), [piece("/Photo", &both)]);
    }
    let tangents = |place: usize| scene.shapes[place].named("tangents of st").unwrap();
    assert_eq!(tangents(1), tangents(2));
}

/// What the material of a thing shows for a value that the shape does not have.
fn shown(scene: &Scene, path: &str, name: &str) -> Vec4 {
    let mut objects = (0..scene.objects.len()).filter(|&index| scene.object_path(index) == path);
    let object = &scene.objects[objects.next().expect("it is there")];
    assert!(scene.shapes[object.shape as usize].named(name).is_none());
    let material = &scene.materials[object.material.unwrap() as usize];
    let (look, _) = material.look.as_ref().unwrap();
    let mut steps = look.steps.iter();
    let value = steps.find_map(|step| match &step.act {
        Act::Named {
            name: known,
            otherwise,
            ..
        } if **known == *name => Some(*otherwise),
        _ => None,
    });
    value.expect("the material asks for it")
}

const GREEN: Vec4 = vec4(0.0, 1.0, 0.0, 1.0);
const BLUE: Vec4 = vec4(0.0, 0.0, 1.0, 1.0);

#[test]
fn copies_show_the_values_that_they_bring() {
    let mut live = live();
    let bead = |live: &Live| shown(&live.scene(), "/Room/Napkins[2]", "displayColor");
    let without = bead(&live);
    let colors = |values: &str| {
        format!("color3f[] primvars:displayColor = [{values}] (\ninterpolation = \"vertex\"\n)")
    };
    let one = |materials| only(|_, sent| (sent.materials, sent.objects) = (materials, 1));
    for (values, expected, work) in [
        // The bead now has a material of its own, made from the one in the scene.
        ("(0, 0, 0), (0, 0, 0), (0, 0, 1), (0, 0, 0)", BLUE, one(1)),
        // One comes and one goes. The colors of the others do not matter.
        ("(1, 0, 0), (1, 1, 0), (0, 1, 0), (0, 0, 0)", GREEN, one(2)),
        ("(1, 0, 0), (1, 0, 0), (0, 1, 0), (1, 0, 0)", GREEN, one(0)),
    ] {
        say(&mut live, "/Room/Napkins", &colors(values));
        let done = live.update();
        assert_eq!(done.sent.materials, work.sent.materials, "{values}");
        assert_eq!((done.materials_read, done.shapes_read), (0, 0));
        assert_eq!(bead(&live), expected);
    }
    // What they bring does not change when the material does.
    let rough = "over \"Surface\"\n{\nfloat inputs:roughness = 0.75\n}\n";
    let both = |values: &str| {
        let napkins = format!("over \"Napkins\"\n{{\n{}\n}}\n", colors(values));
        let looks = format!("over \"Colored\"\n{{\n{rough}\n}}\n");
        format!("over \"Room\"\n{{\n{napkins}}}\nover \"Looks\"\n{{\n{looks}}}\n")
    };
    live.stage
        .overlay(&both("(1, 0, 0), (1, 0, 0), (0, 1, 0), (1, 0, 0)"));
    let done = live.update();
    assert_eq!(bead(&live), GREEN);
    assert_eq!((done.materials_read, done.sent.objects), (1, 0));

    say(&mut live, "/Room/Napkins", &colors("(1, 0, 0), (0, 1, 0)"));
    live.update();
    assert_eq!(bead(&live), without);
    let missing = live.scene().missing;
    let missing: Vec<_> = missing
        .iter()
        .map(|it| (&it.path[..], &it.what[..]))
        .collect();
    let wrong = "It has 2 colors, but needs 4. They are not used.";
    assert_eq!(missing, [("/Room/Napkins", wrong)]);
}

/// A material that asks for a color and for a number, and things in all kinds of copies.
const WORN: &str = r#"
def Material "Worn"
{
    token outputs:surface.connect = </Worn/Surface.outputs:surface>
    def Shader "Surface"
    {
        uniform token info:id = "UsdPreviewSurface"
        color3f inputs:diffuseColor.connect = </Worn/Color.outputs:result>
        float inputs:roughness.connect = </Worn/Wear.outputs:result>
        token outputs:surface
    }
    def Shader "Color"
    {
        uniform token info:id = "UsdPrimvarReader_float3"
        string inputs:varname = "displayColor"
        float3 outputs:result
    }
    def Shader "Wear"
    {
        uniform token info:id = "UsdPrimvarReader_float"
        float inputs:fallback = 0.125
        string inputs:varname = "wear"
        float outputs:result
    }
}
def PointInstancer "Shelves"
{
    rel prototypes = </Shelves/Shelf>
    int[] protoIndices = [0, 0]
    point3f[] positions = [(0, 0, 0), (0, 5, 0)]
    float[] primvars:wear = [0.25, 0.5] (
        interpolation = "vertex"
    )
    color3f[] primvars:displayColor = [(1, 0, 0), (0, 1, 0)] (
        interpolation = "vertex"
    )
    def Xform "Shelf"
    {
        def Sphere "Clock" (
            prepend apiSchemas = ["MaterialBindingAPI"]
        )
        {
            rel material:binding = </Worn>
        }
        def PointInstancer "Books"
        {
            rel prototypes = [</Thin>, </Thick>]
            int[] protoIndices = [0, 1]
            point3f[] positions = [(1, 0, 0), (3, 0, 0)]
            color3f[] primvars:displayColor = [(0, 0, 1)] (
                interpolation = "constant"
            )
        }
    }
}
def Cube "Thin" (
    prepend apiSchemas = ["MaterialBindingAPI"]
)
{
    rel material:binding = </Worn>
}
def Cube "Thick" (
    prepend apiSchemas = ["MaterialBindingAPI"]
)
{
    float primvars:wear = 0.75
    rel material:binding = </Worn>
}
def Xform "Chair"
{
    def Sphere "Seat" (
        prepend apiSchemas = ["MaterialBindingAPI"]
    )
    {
        rel material:binding = </Worn>
    }
}
def Xform "Room"
{
    float primvars:wear = 0.625
    def Xform "Left" (
        instanceable = true
        prepend references = </Chair>
    )
    {
    }
    def Xform "Right" (
        instanceable = true
        prepend references = </Chair>
    )
    {
        float primvars:wear = 0.875
    }
}
"#;

#[test]
fn the_closest_value_wins() {
    let mut live = follow_text("worn", WORN);
    let scene = live.scene();
    assert_eq!(scene.missing, []);
    let wear = |path: &str| shown(&scene, path, "wear");
    let color = |path: &str| shown(&scene, path, "displayColor");
    // One number counts for all four, in case somebody uses it as a color.
    assert_eq!(wear("/Shelves[0]/Clock"), Vec4::splat(0.25));
    assert_eq!(wear("/Shelves[1]/Clock"), Vec4::splat(0.5));
    assert_eq!(color("/Shelves[1]/Clock"), GREEN);
    // The books have a color of their own, but no wear.
    assert_eq!(wear("/Shelves[1]/Books[0]"), Vec4::splat(0.5));
    assert_eq!(color("/Shelves[1]/Books[0]"), BLUE);
    // This one has its own wear.
    assert_eq!(at(&scene, "/Shelves[0]/Books[1]")[0].1, ["wear"]);
    assert_eq!(color("/Shelves[0]/Books[1]"), BLUE);
    // Instances have what is said about them and around them.
    assert_eq!(wear("/Room/Left/Seat"), Vec4::splat(0.625));
    assert_eq!(wear("/Room/Right/Seat"), Vec4::splat(0.875));
    // What they are made from is there, too, and has nothing.
    assert_eq!(wear("/Chair/Seat"), Vec4::splat(0.125));
    assert_eq!(wear("/Thin"), Vec4::splat(0.125));

    say(&mut live, "/Room/Left", "float primvars:wear = 0.375");
    live.update();
    assert_eq!(shown(&live.scene(), "/Room/Left/Seat", "wear").x, 0.375);
    say(&mut live, "/Shelves/Shelf/Clock", "float primvars:wear = 1");
    live.update();
    assert_eq!(at(&live.scene(), "/Shelves[1]/Clock")[0].1, ["wear"]);
}

/// The same as for colors, see `one_color_is_handed_down`.
#[test]
fn one_value_is_handed_down() {
    let worn = |kind: &str, name: &str| {
        let binding = "prepend apiSchemas = [\"MaterialBindingAPI\"]";
        format!("def {kind} \"{name}\" (\n{binding}\n)\n{{\nrel material:binding = </Worn>\n}}")
    };
    let chair = |name: &str, has: &str| {
        let made_of = "instanceable = true\nreferences = </Chair>";
        format!("def Xform \"{name}\" (\n{made_of}\n)\n{{\n{has}\n}}")
    };
    let several = "float[] primvars:wear = [0.25, 0.75] (\ninterpolation = \"vertex\"\n)";
    let group = format!(
        r#"def Xform "Old"
        {{
            float primvars:wear = 0.5
            {box_in_it}
            {chair}
            {odd_chair}
            {gray_chair}
            def Scope "Mixed"
            {{
                {several}
                {ball}
            }}
            def PointInstancer "Trees"
            {{
                rel prototypes = </Old/Trees/Prototypes/Tree>
                int[] protoIndices = [0, 0]
                point3f[] positions = [(0, 0, 0), (5, 0, 0)]
                {several}
                def Scope "Prototypes"
                {{
                    {tree}
                }}
            }}
        }}"#,
        box_in_it = worn("Cube", "Box"),
        chair = chair("Chair", ""),
        odd_chair = chair("OddChair", several),
        gray_chair = chair(
            "GrayChair",
            "color3f[] primvars:displayColor = [(0.5, 0.5, 0.5)] (\ncolorSpace = \"srgb_rec709_scene\"\n)"
        ),
        ball = worn("Sphere", "Ball"),
        tree = worn("Cube", "Tree"),
    );
    let scene = follow_text("handed-down", &format!("{WORN}{group}")).scene();
    assert_eq!(scene.missing, []);
    // Hydra hands it to the shape, unless it is in an instance.
    assert_eq!(at(&scene, "/Old/Box")[0].1, ["wear"]);
    let wear = |path: &str| shown(&scene, path, "wear").x;
    assert_eq!(wear("/Old/Chair/Seat"), 0.5);
    assert_eq!(wear("/Old/Trees[0]"), 0.25);
    assert_eq!(wear("/Old/Trees[1]"), 0.75);
    // Several values end what comes from above. Then the material has a value of its own.
    assert_eq!(wear("/Old/Mixed/Ball"), 0.125);
    assert_eq!(wear("/Old/OddChair/Seat"), 0.125);
    // The curve of sRGB makes the gray this dark.
    let gray = ((0.5f32 + 0.055) / 1.055).powf(2.4);
    let color = shown(&scene, "/Old/GrayChair/Seat", "displayColor");
    assert!(
        color.abs_diff_eq(vec4(gray, gray, gray, 1.0), 1e-6),
        "{color}"
    );
}

/// What is hidden keeps its material, but then nobody sees what is wrong with the values for it.
#[test]
fn values_of_copies_only_matter_for_what_is_shown() {
    let bound = "prepend apiSchemas = [\"MaterialBindingAPI\"]";
    let rest = format!(
        r#"def Cube "Box" (
            {bound}
        )
        {{
            rel material:binding = </Worn>
        }}
        def PointInstancer "Balls"
        {{
            rel prototypes = </Balls/Ball>
            int[] protoIndices = [0, 0]
            point3f[] positions = [(3, 0, 0), (6, 0, 0)]
            float[] primvars:wear = [0.1, 0.2, 0.3] (
                interpolation = "vertex"
            )
            def Sphere "Ball"
            {{
            }}
        }}
        def Xform "Stool"
        {{
            def Cube "Seat"
            {{
            }}
        }}
        def "Left" (
            instanceable = true
            references = </Stool>
        )
        {{
            string primvars:wear = "much"
        }}"#
    );
    // Only the material is needed of this.
    let (worn, _) = WORN.split_once("def PointInstancer").unwrap();
    let mut live = follow_text("worn-hidden", &format!("{worn}{rest}"));
    let complain = |live: &Live| {
        let missing = live.scene().missing.into_iter();
        missing.map(|missing| missing.path).collect::<Vec<_>>()
    };
    let both = ["/Balls", "/Left"];
    assert_eq!(complain(&live), both, "{:?}", live.scene().missing);
    let binding = "rel material:binding = None";
    for hidden in ["token visibility = \"invisible\"", binding] {
        say(&mut live, "/Box", hidden);
        live.update();
        assert!(complain(&live).is_empty(), "{:?}", live.scene().missing);
        say(&mut live, "/Box", "");
        live.update();
        assert_eq!(complain(&live), both);
    }
    let gone = "over \"Box\" (\nactive = false\n)\n{\n}";
    live.stage.overlay(gone);
    live.update();
    assert!(complain(&live).is_empty(), "{:?}", live.scene().missing);
}

#[test]
fn copies_are_asked_when_a_material_wants_to_know() {
    let mut live = follow_text("worn-later", WORN);
    let bare = "float primvars:age = 0.25\nfloat primvars:wear = None";
    say(&mut live, "/Room", bare);
    live.update();
    let wear = |live: &Live, name| shown(&live.scene(), "/Room/Left/Seat", name).x;
    assert_eq!(wear(&live, "wear"), 0.125);
    // Also when it has asked for the same before, and for something else since then.
    for (name, value) in [("age", 0.25), ("wear", 0.125), ("age", 0.25)] {
        let text = format!(
            "over \"Room\"\n{{\n{bare}\n}}\nover \"Worn\"\n{{\nover \"Wear\"\n{{\n{}\n}}\n}}\n",
            format_args!("string inputs:varname = \"{name}\"")
        );
        live.stage.overlay(&text);
        let done = live.update();
        assert_eq!(wear(&live, name), value);
        assert_eq!(done.materials_read, 1);
    }
}
