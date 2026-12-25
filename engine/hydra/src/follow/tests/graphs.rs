//! What OpenUSD says too little about when it changes. All of it is in one scene.

use glam::{Vec3, vec3};

use super::live::{Live, Work, compare};
use super::{GRAPHS, MATERIALS, only, said, say};
use crate::scene::Scene;
use crate::stage::Stage;

fn live() -> Live {
    Live::new(Stage::open(GRAPHS).unwrap())
}

/// Follows what has changed, and also compares with a stage that never had anything else.
fn update(live: &mut Live) -> (Work, Scene) {
    let work = live.update();
    let scene = live.scene();
    if let Err(difference) = compare(&scene, &live.stage.again().read().unwrap()) {
        panic!("compared with a new stage:\n{difference}");
    }
    (work, scene)
}

/// The colors of the paint and of the glaze.
fn colors(scene: &Scene) -> [Vec3; 2] {
    ["/World/Looks/Paint", "/World/Looks/Glaze"].map(|path| {
        let mut materials = scene.materials.iter();
        let material = materials.find(|material| material.path == path).unwrap();
        material.look.as_ref().unwrap().0.settings.base_color
    })
}

/// Lets a graph get a color from a node that the file does not have, and this node.
const LINK: &str = r#"
over "Times"
{
    color3f inputs:in2.connect = <../New.outputs:out>
}
"#;
const NEW: &str = r#"
def Shader "New"
{
    uniform token info:id = "ND_constant_color3"
    color3f inputs:value = COLOR
    color3f outputs:out
}
"#;

#[test]
fn whatever_changes_in_a_node_graph_shows() {
    let mut live = live();
    let [paint, glaze] = [vec3(0.5, 0.5, 0.25), vec3(0.25, 0.125, 0.5)];
    assert_eq!(colors(&live.scene()), [paint, glaze]);
    let new = |color| LINK.to_owned() + &NEW.replace("COLOR", color);
    let for_paint = [
        // A value of the material, of a graph and of a node.
        (
            "",
            "color3f inputs:color = (0, 0.5, 1)",
            vec3(0.0, 0.5, 1.0),
        ),
        (
            "/Outer",
            "color3f inputs:color = (1, 1, 1)\ncolor3f inputs:color.connect = None",
            vec3(0.5, 1.0, 1.0),
        ),
        (
            "/Outer/Inner/Color",
            "color3f inputs:value = (1, 0, 0.5)",
            vec3(1.0, 0.0, 0.125),
        ),
        // Another way out of the graph, and back.
        (
            "/Outer",
            "color3f outputs:out.connect = <Inner.outputs:out>",
            vec3(0.5, 1.0, 1.0),
        ),
        (
            "/Outer",
            "color3f outputs:out.connect = <Times.outputs:out>",
            paint,
        ),
        // Two other kinds of nodes.
        (
            "/Outer/Times",
            "uniform token info:id = \"ND_add_color3\"",
            vec3(1.5, 1.5, 1.25),
        ),
        (
            "/Outer/Times",
            "uniform token info:id = \"ND_subtract_color3\"",
            vec3(0.5, -0.5, -0.75),
        ),
        // A node that is new, has another value, and is gone while others still ask for it.
        ("/Outer", &new("(0, 1, 1)"), vec3(0.0, 0.5, 0.25)),
        ("/Outer", &new("(1, 0, 0)"), Vec3::X),
        ("/Outer", LINK, vec3(1.0, 0.5, 0.25)),
    ];
    // The same in a graph that several materials could have.
    let for_glaze = [
        (
            "/Color",
            "color3f inputs:value = (0, 1, 0)",
            vec3(0.0, 0.5, 0.0),
        ),
        ("", &new("(0, 1, 1)"), vec3(0.0, 0.25, 1.0)),
        ("", LINK, glaze),
    ];
    let for_paint = for_paint
        .map(|(path, what, color)| (format!("/World/Looks/Paint{path}"), what, [color, glaze]));
    let for_glaze =
        for_glaze.map(|(path, what, color)| (format!("/Shared/Tint{path}"), what, [paint, color]));
    for (path, what, expected) in for_paint.into_iter().chain(for_glaze) {
        say(&mut live, &path, what);
        let (_, scene) = update(&mut live);
        assert_eq!(colors(&scene), expected, "{path}: {what}");
    }
}

/// For another order at the top, or another file that it includes, OpenUSD reads everything
/// again.
#[test]
fn a_whole_scene_can_be_new() {
    let mut live = live();
    let [paint, _] = colors(&live.scene());
    let order = |names: &str| format!("reorder rootPrims = [{names}]\n");
    for (what, value, glaze) in [
        (
            order("\"World\", \"Shared\""),
            "(0, 1, 0)",
            vec3(0.0, 0.5, 0.0),
        ),
        (
            order("\"Shared\", \"World\""),
            "(1, 0, 0)",
            vec3(0.5, 0.0, 0.0),
        ),
        (
            format!("(\n    subLayers = [@{MATERIALS}@]\n)\n"),
            "(0, 0, 1)",
            vec3(0.0, 0.0, 0.5),
        ),
        (String::new(), "(1, 1, 0)", vec3(0.5, 0.5, 0.0)),
    ] {
        let value = said(
            "/Shared/Tint/Color",
            &format!("color3f inputs:value = {value}"),
        );
        live.stage.overlay(&format!("{what}{value}"));
        let (_, scene) = update(&mut live);
        assert_eq!(colors(&scene), [paint, glaze], "{what}");
    }
}

/// How many triangles of something have a material.
fn triangles(scene: &Scene, path: &str, material: &str) -> usize {
    let objects = scene.objects.iter().enumerate().filter(|(index, object)| {
        let known = object.material.map(|id| &scene.materials[id as usize].path);
        scene.object_path(*index) == path && known.is_some_and(|path| path.ends_with(material))
    });
    let shapes = objects.map(|(_, object)| &scene.shapes[object.shape as usize]);
    shapes.map(|shape| shape.triangles.len()).sum()
}

#[test]
fn parts_have_other_faces_in_another_frame() {
    let mut live = live();
    for (frame, on_the_table, on_a_stool) in [(5.0, 2, 1), (10.0, 0, 2), (1.0, 1, 1)] {
        live.stage.show_frame(frame);
        let (_, scene) = update(&mut live);
        assert_eq!(triangles(&scene, "/World/Table", "Glaze"), on_the_table);
        assert_eq!(triangles(&scene, "/World/Table", "Paint"), 3 - on_the_table);
        for stool in ["/World/Stool/Seat", "/World/Stools[1]/Seat"] {
            assert_eq!(triangles(&scene, stool, "Varnish"), on_a_stool, "{stool}");
        }
    }
    // Nothing is different here, which costs a look but no more.
    live.stage.show_frame(2.0);
    assert_eq!(live.update().sent, only(|_, _| {}).sent);
    // It does not even cost a look where nothing is animated.
    let mut live = Live::new(Stage::open(MATERIALS).unwrap());
    live.stage.show_frame(2.0);
    assert_eq!(live.update(), only(|_, _| {}));
}

/// Goes into a material, and gives it a color.
const GROUP: &str = r#"
over "Surface"
{
    color3f inputs:base_color.connect = </World/Looks/Paint/Group/Color.outputs:out>
}
def Scope "Group" (
    prepend apiSchemas = ["ColorSpaceAPI"]
)
{
    COLOR_SPACE
    def Shader "Color"
    {
        uniform token info:id = "ND_constant_color3"
        color3f inputs:value = (0.5, 0.5, 0.25)
        color3f outputs:out
    }
}
"#;

#[test]
fn another_color_space_above_shows() {
    let mut live = live();
    let color_space = |name: &str| format!("uniform token colorSpace:name = \"{name}\"");
    let group = |name: &str| GROUP.replace("COLOR_SPACE", &color_space(name));
    // What an importer from ACES means by the numbers in the file. Calculated by hand from the
    // corners of both spaces.
    let ours = [
        vec3(0.5, 0.5, 0.25),
        vec3(0.25, 0.5, 0.75),
        vec3(0.25, 0.5, 1.0),
    ];
    let acescg = [
        vec3(0.2025, 0.4660, 0.2022),
        vec3(0.0529, 0.5299, 0.7942),
        vec3(0.0321, 0.5273, 1.0825),
    ];
    for (path, what, expected) in [
        ("/World", color_space("lin_ap1_scene"), acescg),
        ("/World", color_space("lin_rec709_scene"), ours),
        ("/World", color_space("lin_ap1_scene"), acescg),
        ("/World", String::new(), ours),
        // Now only the materials.
        (
            "/World/Looks",
            color_space("lin_ap1_scene"),
            [acescg[0], ours[1], ours[2]],
        ),
        // And now one node that is not even where nodes should be.
        (
            "/World/Looks/Paint",
            group("lin_ap1_scene"),
            [vec3(0.5208, 0.5026, 0.2118), ours[1], ours[2]],
        ),
        ("/World/Looks/Paint", group("lin_rec709_scene"), ours),
    ] {
        say(&mut live, path, &what);
        let (_, scene) = update(&mut live);
        let mut objects = 0..scene.objects.len();
        let cube = objects.find(|&index| scene.object_path(index) == "/World/Box");
        let found = [
            colors(&scene)[0],
            scene.objects[cube.unwrap()].color.unwrap(),
            scene.dome_lights[0].radiance,
        ];
        for (found, expected) in found.into_iter().zip(expected) {
            assert!(
                found.abs_diff_eq(expected, 1e-4),
                "{path} {what}: {found}, not {expected}"
            );
        }
    }
}
