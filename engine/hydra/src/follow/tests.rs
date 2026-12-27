//! Scenes that change while somebody follows them. After every change, what was followed
//! has to be the same as what is read from the beginning.

mod drawn;
mod edits;
mod graphs;
mod live;
mod materials;
mod messages;
mod purposes;
mod random;
mod skeletons;
mod skies;

use std::path::Path;

use glam::{DAffine3, Vec3, dvec3};

use live::{Live, Sent, Work};

use crate::stage::Stage;
use crate::target::Plain;
use crate::testing::{SKELETONS, open_text};

const MOVING: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/src/follow/tests/moving.usda");
const GRAPHS: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/src/follow/tests/graphs.usda");
const MATERIALS: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/src/follow/tests/materials.usda"
);

/// Where something is, in the same words as OpenUSD, which leaves `..` out.
fn repository(path: &str) -> String {
    let crates = Path::new(env!("CARGO_MANIFEST_DIR"));
    let root = crates.ancestors().nth(2).unwrap();
    root.join(path).display().to_string()
}

fn scene_of_the_proof(name: &str) -> String {
    format!("{}/proof/scenes/{name}", env!("CARGO_MANIFEST_DIR"))
}

fn follow_text(name: &str, text: &str) -> Live {
    Live::new(open_text(name, text))
}

/// Where a picture is. What a test says has no place in the file system, so nothing can be
/// relative to it.
fn picture(name: &str) -> String {
    let folder = "fixtures/usd/museum/materials/textures/textures/parts/textures";
    repository(&format!("{folder}/{name}"))
}

/// Says something about one thing in the scene. What was said before does not count any more.
fn say(live: &mut Live, path: &str, what: &str) {
    live.stage.overlay(&said(path, what));
}

fn said(path: &str, what: &str) -> String {
    let names = path.split('/').filter(|name| !name.is_empty()).rev();
    let inside = |text: String, name| format!("over \"{name}\"\n{{\n{text}\n}}\n");
    names.fold(what.to_owned(), inside)
}

/// Everything else stays at zero.
fn only(change: impl FnOnce(&mut Work, &mut Sent)) -> Work {
    let (mut work, mut sent) = Default::default();
    change(&mut work, &mut sent);
    Work { sent, ..work }
}

const SHELF: &str = r#"
def Xform "Shelf"
{
    def Mesh "Card"
    {
        uniform token subdivisionScheme = "none"
        int[] faceVertexCounts = [3]
        int[] faceVertexIndices = [0, 1, 2]
        point3f[] points = [(0, 0, 0), (1, 0, 0), (0, 1, 0)]
        color3f[] primvars:displayColor = [(1, 0, 0)]
    }
    def Cube "Box"
    {
    }
    def Cube "SameBox"
    {
    }
    def PointInstancer "Books"
    {
        rel prototypes = </Shelf/Books/Book>
        int[] protoIndices = [0, 0, 0, 0]
        point3f[] positions = [(0, 0, 0), (1, 0, 0), (2, 0, 0), (3, 0, 0)]
        def Xform "Book"
        {
            def Cube "Cover"
            {
                double size = 0.5
            }
            def Cube "Pages"
            {
                double size = 0.4
            }
        }
    }
    def RectLight "Lamp"
    {
    }
}
"#;

fn shelf(name: &str, text: &str) -> String {
    format!("over \"Shelf\"\n{{\nover \"{name}\"\n{{\n{text}\n}}\n}}\n")
}

#[test]
fn a_box_that_moves_is_one_transform() {
    let mut live = Live::new(Stage::open(repository("fixtures/usd/n3/room.usda")).unwrap());
    let scene = live.scene();
    assert_eq!((scene.objects.len(), scene.shapes.len()), (7, 2));
    let mut place = live.stage.place_of("/Room/TallBox").unwrap();
    place.translation.x += 0.25;
    live.stage.place("/Room/TallBox", place).unwrap();
    let expected = only(|work, sent| (work.described, sent.objects) = (1, 1));
    assert_eq!(live.update(), expected);
    assert_eq!(live.update(), Work::default(), "nothing is new");
    // The same place once more.
    live.stage.place("/Room/TallBox", place).unwrap();
    assert_eq!(live.update(), Work::default());
}

#[test]
fn a_parent_that_moves_takes_everything_with_it() {
    let mut live = follow_text("parent", SHELF);
    let to_world = DAffine3::from_translation(dvec3(0.0, 1.0, 0.0));
    live.stage.place("/Shelf", to_world).unwrap();
    // Three things, two times four books and the lamp.
    let work = live.update();
    assert_eq!(work.shapes_read, 0);
    assert_eq!(
        work.sent,
        only(|_, sent| (sent.objects, sent.lights) = (11, 1)).sent
    );
}

#[test]
fn one_copy_moves_alone() {
    let mut live = follow_text("copy", SHELF);
    let moved = "point3f[] positions = [(0, 0, 0), (1, 0, 0), (2, 9, 0), (3, 0, 0)]";
    live.stage.overlay(&shelf("Books", moved));
    let work = live.update();
    assert_eq!(work.shapes_read, 0);
    assert_eq!(
        work.sent,
        only(|_, sent| sent.objects = 2).sent,
        "the cover and the pages"
    );

    live.stage
        .overlay(&shelf("Books", "int64[] invisibleIds = [2]"));
    // It goes back to its place and is hidden, all in one.
    let work = live.update();
    assert_eq!(work.shapes_read, 0);
    assert_eq!(work.sent, only(|_, sent| sent.objects = 2).sent);
}

#[test]
fn colors_and_points_are_sent_alone() {
    let mut live = follow_text("card", SHELF);
    let green = shelf("Card", "color3f[] primvars:displayColor = [(0, 1, 0)]");
    live.stage.overlay(&green);
    assert_eq!(live.update(), only(|_, sent| sent.materials = 1));

    let larger = "point3f[] points = [(0, 0, 0), (2, 0, 0), (0, 1, 0)]";
    live.stage.overlay(&shelf("Card", larger));
    // The color went back at the same time.
    let expected = only(|work, sent| {
        (work.shapes_read, sent.shapes, sent.materials) = (1, 1, 1);
    });
    assert_eq!(live.update(), expected);
}

/// Nothing takes more time than smoothing a mesh.
#[test]
fn a_smooth_mesh_is_smoothed_again_when_its_shape_changes() {
    let mut live = follow_text(
        "stone",
        r#"def Mesh "Stone"
        {
            int[] faceVertexCounts = [3, 3, 3, 3]
            int[] faceVertexIndices = [0, 2, 1, 0, 1, 3, 1, 2, 3, 2, 0, 3]
            point3f[] points = [(0, 0, 0), (1, 0, 0), (0, 1, 0), (0, 0, 1)]
            float[] creaseSharpnesses = [10]
        }"#,
    );
    let mut read_again = |more: &str| {
        let over = format!("over \"Stone\"\n{{\n{more}\n}}");
        live.stage.overlay(&over);
        let work = live.update();
        assert_eq!(work.shapes_read, work.sent.shapes);
        work.shapes_read
    };
    let moved = "double3 xformOp:translate = (0, 1, 0)\nuniform token[] xformOpOrder = [\"xformOp:translate\"]";
    assert_eq!(read_again(moved), 0);
    assert_eq!(
        read_again("color3f[] primvars:displayColor = [(1, 0, 0)]"),
        0
    );
    assert_eq!(
        read_again("point3f[] points = [(0, 0, 0), (1, 0, 0), (0, 1, 0), (0, 0, 9)]"),
        1
    );
    assert_eq!(
        read_again("int[] creaseIndices = [0, 1]\nint[] creaseLengths = [2]"),
        1
    );
}

/// Files repeat a mesh on their own, and smoothing every one of them would take most of the
/// time.
#[test]
fn equal_meshes_are_made_once() {
    let stone = |name: &str, more: &str| {
        format!(
            "def Mesh \"{name}\"\n{{
                int[] faceVertexCounts = [3, 3, 3, 3]
                int[] faceVertexIndices = [0, 2, 1, 0, 1, 3, 1, 2, 3, 2, 0, 3]
                point3f[] points = [(0, 0, 0), (1, 0, 0), (0, 1, 0), (0, 0, 1)]
                {more}
            }}\n"
        )
    };
    let over = |name: &str, more: &str| format!("over \"{name}\"\n{{\n{more}\n}}\n");
    let sharp = "int[] creaseIndices = [0, 1]
        int[] creaseLengths = [2]
        float[] creaseSharpnesses = [3]";
    let all = [stone("A", ""), stone("B", ""), stone("C", sharp)];
    let mut live = follow_text("stones", &all.concat());
    let made = |live: &Live| live.following.shown.surfaces.shapes_made;
    assert_eq!((made(&live), live.scene().shapes.len()), (2, 2));

    let after = |live: &mut Live, text: &str| {
        let before = made(live);
        live.stage.overlay(text);
        let work = live.update();
        (work.shapes_read, made(live) - before)
    };
    // It becomes like C, and then like A again.
    assert_eq!(after(&mut live, &over("B", sharp)), (1, 0));
    assert_eq!(after(&mut live, ""), (1, 0));
    // One goes, and an equal one comes.
    let gone = "over \"C\" ( active = false )\n{\n}\n";
    assert_eq!(after(&mut live, &(stone("D", sharp) + gone)), (1, 0));
    assert_eq!(after(&mut live, ""), (1, 0));
    // The only one of its kind changes in place, and then nobody has the old shape any more.
    let larger = "point3f[] points = [(0, 0, 0), (1, 0, 0), (0, 1, 0), (0, 0, 9)]";
    assert_eq!(after(&mut live, &over("C", larger)), (1, 1));
    assert_eq!(after(&mut live, ""), (1, 1));
    // The same, while others before and after it want to be what it was.
    let larger = over("C", larger);
    for other in [over("B", sharp), stone("D", sharp)] {
        let (read, made) = after(&mut live, &(other + &larger));
        assert!(read == 2 && (1..=2).contains(&made), "{read} {made}");
        after(&mut live, "");
    }

    // Whoever is like another one also has the same things missing.
    let wrong = "int[] creaseIndices = [0, 1]
        color3f[] primvars:displayColor = [(1, 0, 0)] ( interpolation = \"vertex\" )";
    let both = over("A", wrong) + &over("B", wrong);
    assert_eq!(after(&mut live, &both), (2, 1));
    let missing = live.scene().missing;
    let of = |path: &str| -> Vec<_> {
        let its_own = missing.iter().filter(|missing| missing.path == path);
        its_own.map(|missing| missing.what.as_str()).collect()
    };
    let expected = [
        "It has 1 colors, but needs 4. They are not used.",
        "The lists of its creases do not fit each other. It is smoothed without them.",
    ];
    assert_eq!((of("/A"), of("/B")), (expected.to_vec(), expected.to_vec()));
}

/// Here OpenUSD tells the instancer only that it has sizes, not that its color is gone. The
/// book would have the instancer's old one.
#[test]
fn a_color_from_above_changes_together_with_something_else() {
    let text = |color: &str, sizes: &str| {
        format!(
            "def Xform \"Group\"\n{{
                color3f[] primvars:displayColor = {color}
                def PointInstancer \"Books\"\n{{
                    rel prototypes = </Group/Books/Book>
                    int[] protoIndices = [0]
                    point3f[] positions = [(0, 0, 0)]
                    {sizes}
                    def Cube \"Book\"\n{{
                    }}
                }}
            }}\n"
        )
    };
    let mut live = follow_text("inherited", "");
    live.stage.overlay(&text("[(1, 0, 0)]", ""));
    live.update();
    assert_eq!(live.scene().objects[0].color, Some(Vec3::X));
    live.stage
        .overlay(&text("None", "float3[] scales = [(2, 2, 2)]"));
    live.update();
    assert_eq!(live.scene().objects[0].color, None);
}

/// Only the group is animated. OpenUSD does not tell what is below that it has another color.
#[test]
fn the_color_of_a_group_changes_for_everything_in_it() {
    let mut live = follow_text(
        "group",
        r#"
def Xform "Group"
{
    color3f[] primvars:displayColor.timeSamples = {
        0: [(1, 0, 0)],
        10: [(0, 1, 0)],
    }
    def Cube "Box"
    {
    }
    def "Chair" (
        instanceable = true
        references = </Chair>
    )
    {
    }
    def PointInstancer "Books"
    {
        rel prototypes = </Group/Books/Book>
        int[] protoIndices = [0]
        point3f[] positions = [(0, 0, 0)]
        def Cube "Book"
        {
        }
    }
    def PointInstancer "Stones"
    {
        rel prototypes = </Stone>
        int[] protoIndices = [0]
        point3f[] positions = [(0, 0, 0)]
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
}
"#,
    );
    let colors = |live: &mut Live| {
        live.update();
        let scene = live.scene();
        let objects = 0..scene.objects.len();
        let in_group = objects.filter(|&index| scene.object_path(index).starts_with("/Group"));
        let colors = in_group.map(|index| scene.objects[index].color);
        colors.collect::<Vec<_>>()
    };
    assert_eq!(colors(&mut live), [Some(Vec3::X); 4]);
    live.stage.show_frame(10.0);
    assert_eq!(colors(&mut live), [Some(Vec3::Y); 4]);
    let blue = "over \"Group\"\n{\ncolor3f[] primvars:displayColor = [(0, 0, 1)]\n}\n";
    live.stage.overlay(blue);
    assert_eq!(colors(&mut live), [Some(Vec3::Z); 4]);
}

/// The instance that stays moves up in Hydra's list, to where the other one was, and gets the
/// color that the other one had.
#[test]
fn an_instance_takes_the_place_of_another() {
    let mut live = follow_text(
        "places",
        r#"
def "First" (
    instanceable = true
    references = </Chair>
)
{
    color3f[] primvars:displayColor = [(0, 1, 0)]
}
def "Second" (
    instanceable = true
    references = </Chair>
)
{
    color3f[] primvars:displayColor = [(1, 0, 0)]
}
class "Chair"
{
    def Cube "Seat"
    {
    }
}
"#,
    );
    live.stage.overlay(
        r#"
over "First" (
    active = false
)
{
}
over "Second"
{
    color3f[] primvars:displayColor = [(0, 1, 0)]
}
"#,
    );
    live.update();
    let scene = live.scene();
    assert_eq!(scene.objects.len(), 1);
    assert_eq!(scene.object_path(0), "/Second/Seat");
    assert_eq!(scene.objects[0].color, Some(Vec3::Y));
}

/// Hidden copies and those that are switched off go by their numbers. OpenUSD says nothing
/// when these are others, and little about prototypes that it leaves out, because all their
/// copies are switched off.
#[test]
fn the_right_copies_are_hidden() {
    let mut live = follow_text(
        "hidden-copies",
        r#"
def PointInstancer "Hidden"
{
    rel prototypes = </Hidden/Box>
    int[] protoIndices = [0, 0]
    point3f[] positions = [(0, 0, 0), (1, 0, 0), (2, 0, 0)]
    int64[] invisibleIds = [2]
    def Cube "Box"
    {
    }
}
def PointInstancer "Swarm"
{
    rel prototypes = </Swarm/Bee>
    int[] protoIndices = [0, 0]
    int64[] ids.timeSamples = {
        0: [1, 2],
        10: [2, 1],
    }
    point3f[] positions.timeSamples = {
        0: [(0, 0, 0), (1, 0, 0)],
        10: [(2, 0, 0), (3, 0, 0)],
    }
    int64[] invisibleIds = [2]
    def Cube "Bee"
    {
    }
}
def PointInstancer "Off" (
    inactiveIds = [1, 3]
)
{
    rel prototypes = [</Off/Box>, </Off/Ball>]
    int[] protoIndices.timeSamples = {
        0: [0, 1, 0, 1],
        10: [1, 0, 0, 1],
    }
    point3f[] positions = [(0, 0, 0), (1, 0, 0), (2, 0, 0), (3, 0, 0)]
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
}
"#,
    );
    let mut check = |name: &str, change: &dyn Fn(&mut Stage), expected: &[&str]| {
        change(&mut live.stage);
        live.update();
        let scene = live.scene();
        let paths = (0..scene.objects.len()).map(|index| scene.object_path(index));
        let mut paths: Vec<_> = paths.filter(|path| path.starts_with(name)).collect();
        paths.sort();
        assert_eq!(paths, expected);
    };
    let say = |name: &str, what: &str| {
        let text = format!("over \"{name}\"\n{{\n{what}\n}}\n");
        move |stage: &mut Stage| stage.overlay(&text)
    };
    let nothing = |_: &mut Stage| {};
    check("/Hidden", &nothing, &["/Hidden[0]", "/Hidden[1]"]);
    let three = say("Hidden", "int[] protoIndices = [0, 0, 0]");
    check("/Hidden", &three, &["/Hidden[0]", "/Hidden[1]"]);
    let others = "int[] protoIndices = [0, 0, 0]\nint64[] ids = [2, 1, 0]";
    check(
        "/Hidden",
        &say("Hidden", others),
        &["/Hidden[1]", "/Hidden[2]"],
    );
    check("/Hidden", &say("Hidden", ""), &["/Hidden[0]", "/Hidden[1]"]);

    let frame = |frame| move |stage: &mut Stage| stage.show_frame(frame);
    check("/Swarm", &nothing, &["/Swarm[0]"]);
    check("/Off", &nothing, &["/Off[0]/Cube", "/Off[2]/Cube"]);
    check("/Swarm", &frame(10.0), &["/Swarm[1]"]);
    check("/Off", &nothing, &["/Off[0]/Sphere", "/Off[2]/Cube"]);
    check("/Off", &frame(0.0), &["/Off[0]/Cube", "/Off[2]/Cube"]);
    let balls = say("Off", "int[] protoIndices = [1, 0, 1, 0]");
    check("/Off", &balls, &["/Off[0]/Sphere", "/Off[2]/Sphere"]);
    let others = say("Off", "int64[] ids = [1, 2, 3, 4]");
    check("/Off", &others, &["/Off[1]/Sphere", "/Off[3]/Sphere"]);
}

/// A collection is somewhere else than what it counts for.
#[test]
fn collections_change_what_they_count_for() {
    let mut live = follow_text(
        "collections",
        r#"
def Material "Paint"
{
}
def Scope "Lists" (
    prepend apiSchemas = ["CollectionAPI:painted"]
)
{
    rel collection:painted:includes = </Group/Box>
}
def Xform "Group" (
    prepend apiSchemas = ["MaterialBindingAPI"]
)
{
    rel material:binding:collection:painted = [</Lists.collection:painted>, </Paint>]
    def Cube "Box"
    {
    }
    def Cube "Other"
    {
    }
}
def SphereLight "Lamp"
{
}
"#,
    );
    let painted = |live: &mut Live, layer: &str| {
        live.stage.overlay(layer);
        live.update();
        let scene = live.scene();
        let objects = 0..scene.objects.len();
        let painted = objects.filter(|&index| scene.objects[index].material.is_some());
        painted
            .map(|index| scene.object_path(index))
            .collect::<Vec<_>>()
    };
    let other = "over \"Lists\"\n{\nrel collection:painted:includes = </Group/Other>\n}\n";
    let gone = "over \"Lists\" (\nactive = false\n)\n{\n}\n";
    assert_eq!(painted(&mut live, ""), ["/Group/Box"]);
    assert_eq!(painted(&mut live, other), ["/Group/Other"]);
    assert_eq!(painted(&mut live, gone), [""; 0]);
    assert_eq!(painted(&mut live, ""), ["/Group/Box"]);

    for link in ["lightLink", "shadowLink"] {
        let layer = format!("over \"Lamp\"\n{{\nrel collection:{link}:excludes = </Group>\n}}\n");
        for (layer, is_told) in [(layer.as_str(), true), ("", false)] {
            live.stage.overlay(layer);
            live.update();
            let missing = live.scene().missing;
            let told = missing.iter().any(|missing| missing.path == "/Lamp");
            assert_eq!(told, is_told, "{link}");
        }
    }
}

#[test]
fn hiding_keeps_the_shape() {
    let mut live = follow_text("hidden", SHELF);
    let hidden = "over \"Shelf\"\n{\ntoken visibility = \"invisible\"\n}\n";
    for text in [hidden, "", hidden, ""] {
        live.stage.overlay(text);
        let work = live.update();
        assert_eq!((work.shapes_read, work.sent.shapes), (0, 0));
        assert_eq!((work.sent.objects, work.sent.lights), (11, 1));
    }
    // What changes in the meantime is read when it can be seen again.
    let size = |box_: &str, shelf: &str| {
        format!("over \"Shelf\"\n{{\n{shelf}\nover \"{box_}\"\n{{\ndouble size = 5\n}}\n}}\n")
    };
    live.stage
        .overlay(&size("Box", "token visibility = \"invisible\""));
    assert_eq!(live.update().shapes_read, 0);
    live.stage.overlay(&size("Box", ""));
    assert_eq!(live.update().shapes_read, 1);
}

#[test]
fn equal_shapes_are_one_whenever_they_are() {
    let mut live = follow_text("equal", SHELF);
    let shapes = |live: &Live| live.scene().shapes.len();
    assert_eq!(
        shapes(&live),
        4,
        "the card, two boxes, the cover and the pages"
    );
    live.stage.overlay(&shelf("SameBox", "double size = 7"));
    let expected = only(|work, sent| (work.shapes_read, sent.shapes, sent.objects) = (1, 1, 1));
    assert_eq!(live.update(), expected);
    assert_eq!(shapes(&live), 5);

    // Now it is like the pages. They have a shape already, and nobody needs the other one.
    live.stage.overlay(&shelf("SameBox", "double size = 0.4"));
    assert_eq!(live.update(), expected);
    assert_eq!(shapes(&live), 4);
}

#[test]
fn only_what_is_animated_is_read_for_another_frame() {
    let mut live = follow_text(
        "frames",
        r#"
        def Cube "Still"
        {
        }
        def Sphere "Growing"
        {
            double radius.timeSamples = { 0: 1, 10: 2 }
        }
        def Cube "Rolling"
        {
            double xformOp:rotateX.timeSamples = { 0: 0, 10: 90 }
            uniform token[] xformOpOrder = ["xformOp:rotateX"]
        }
        "#,
    );
    // Between two frames of the file.
    live.stage.show_frame(2.5);
    let expected = only(|work, sent| {
        (work.described, work.shapes_read) = (1, 1);
        (sent.shapes, sent.objects) = (1, 1);
    });
    assert_eq!(live.update(), expected);
    let scene = live.scene();
    let ball = (0..scene.objects.len()).find(|&index| scene.object_path(index) == "/Growing");
    let shape = &scene.shapes[scene.objects[ball.unwrap()].shape as usize];
    let radius = shape
        .points
        .iter()
        .map(|point| point.length())
        .fold(0.0, f32::max);
    // The points are rounded one by one.
    assert!((radius - 1.25).abs() < 1e-6, "{radius}");
}

/// Neither the change of the group nor that of the ball is enough for OpenUSD to clear up.
#[test]
fn what_is_below_a_material_is_gone() {
    let mut live = follow_text(
        "material",
        r#"
def "Group"
{
    def "Shelf"
    {
        def Cube "Box"
        {
        }
        def "Ball" (
            instanceable = true
            references = </Ball>
        )
        {
        }
    }
}
class Xform "Ball"
{
    def Sphere "Skin"
    {
    }
}
"#,
    );
    let material = |inside| format!("def Material \"Group\"\n{{\n{inside}}}\n");
    let shelf = "over \"Shelf\"\n{\ndef Xform \"Ball\"\n{\n}\n}\n";
    for (layer, objects) in [
        (String::new(), 2),
        (material(""), 0),
        (material(shelf), 0),
        (String::new(), 2),
    ] {
        live.stage.overlay(&layer);
        live.update();
        assert_eq!(live.scene().objects.len(), objects, "{layer}");
    }
}

/// OpenUSD tells that all of the garden is new, but not what is below a material.
#[test]
fn copies_can_be_made_of_what_is_below_a_material() {
    let mut live = follow_text(
        "material-with-prototypes",
        r#"
def Xform "Garden"
{
    def PointInstancer "Trees"
    {
        rel prototypes = </Garden/Trees/Bark/Tree>
        int[] protoIndices = [0]
        point3f[] positions = [(0, 0, 0)]
        def Material "Bark"
        {
            def Cube "Tree"
            {
            }
        }
    }
}
"#,
    );
    let tree = |size: &str| {
        let tree = format!("over \"Tree\"\n{{\ndouble size = {size}\n}}");
        format!("over \"Trees\"\n{{\nover \"Bark\"\n{{\n{tree}\n}}\n}}")
    };
    for (kind, size, objects) in [
        ("over", "3", 1),
        ("def Scope", "4", 1),
        ("def Xform", "0", 0),
    ] {
        live.stage
            .overlay(&format!("{kind} \"Garden\"\n{{\n{}\n}}\n", tree(size)));
        live.update();
        assert_eq!(live.scene().objects.len(), objects, "{kind}");
    }
}

/// Below a material they are not a thing any more, but they still count.
#[test]
fn render_settings_go_with_what_is_above_them() {
    let mut live = follow_text(
        "settings",
        r#"(
    renderSettingsPrimPath = "/Render/Settings"
)
def "Render"
{
    def RenderSettings "Settings"
    {
    }
}
"#,
    );
    for (layer, are_there) in [
        ("", true),
        ("def Material \"Render\"\n{\n}\n", true),
        ("over \"Render\" (\nactive = false\n)\n{\n}\n", false),
        ("", true),
    ] {
        live.stage.overlay(layer);
        live.update();
        assert_eq!(live.scene().settings.is_some(), are_there, "{layer}");
    }
}

/// When the thing is a cube again, OpenUSD still asks for its lid and throws. Without the
/// instance it does not.
#[test]
fn it_goes_on_when_openusd_loses_track() {
    let mut live = follow_text(
        "track",
        r#"
def Cube "Thing"
{
}
def "Instance" (
    instanceable = true
    references = </Box>
)
{
}
class Xform "Box"
{
    def Xform "Lid"
    {
        def Cube "Handle"
        {
        }
    }
}
"#,
    );
    let before = live.stage.follow::<Plain>();
    let with_a_lid = |kind| format!("{kind} \"Thing\" (\nreferences = </Box>\n)\n{{\n}}\n");
    for (layer, objects) in [
        (with_a_lid("over"), 3),
        (with_a_lid("def Material"), 1),
        (String::new(), 2),
    ] {
        live.stage.overlay(&layer);
        live.update();
        assert_eq!(live.scene().objects.len(), objects);
    }
    let kept_track = live.following.hydra.is_same(&before.hydra);
    assert!(!kept_track, "this has to be another case");
}

/// What is dark because the file wants it so has to stay dark. Whoever adds a light where there is none
/// has to know the difference.
#[test]
fn a_light_counts_when_it_is_only_off_or_hidden() {
    let lights = [
        ("SphereLight", "", true),
        ("SphereLight", "float inputs:intensity = 0", true),
        ("DomeLight", "float inputs:intensity = 0", true),
        ("RectLight", "token visibility = \"invisible\"", true),
        ("DomeLight", "token visibility = \"invisible\"", true),
        // Something about it is not shown, but it gives light.
        ("SphereLight", "bool inputs:shadow:enable = 0", true),
        // Only for people who arrange things.
        ("SphereLight", "uniform token purpose = \"guide\"", false),
        ("PortalLight", "", false),
        (
            "DomeLight",
            "asset inputs:texture:file = @./nowhere.exr@",
            false,
        ),
        ("Cube", "", false),
    ];
    let alone = "def Xform \"Room\"\n{\nLIGHT\n}\n";
    let copy = |name| {
        format!("def \"{name}\" (\ninstanceable = true\nreferences = </Room>\n)\n{{\nSHOWN\n}}\n")
    };
    let copies = format!(
        "class \"Room\"\n{{\nLIGHT\n}}\n{}{}",
        copy("One"),
        copy("Other")
    );
    let hidden = copies.replace("SHOWN", "token visibility = \"invisible\"");
    let copies = copies.replace("SHOWN", "");
    for (kind, says, counts) in lights {
        for around in [alone, &copies, &hidden] {
            let light = format!("def {kind} \"Light\"\n{{\n{says}\n}}");
            let live = follow_text("dark", &around.replace("LIGHT", &light));
            assert_eq!(
                live.following.has_lights(),
                counts,
                "{kind} {says} in {around}"
            );
        }
    }
}

/// Wherever an update stops, the next one repairs everything.
#[test]
fn after_a_failure_it_starts_again() {
    let mut live = follow_text("failure", SHELF);
    let before = shelf(
        "Books",
        "point3f[] positions = [(0, 0, 0)]\nint[] protoIndices = [0]",
    );
    let after = shelf(
        "SameBox",
        "double size = 9\ncolor3f[] primvars:displayColor = [(0, 1, 0)]",
    );
    let mut failures = 0;
    loop {
        live.stage.overlay(&before);
        live.update();
        live.stage.overlay(&after);
        live.target.works_for = Some(failures);
        let answer = live.follow();
        live.target.works_for = None;
        if answer.is_ok() {
            break;
        }
        failures += 1;
        live.update();
    }
    assert!(failures > 5, "only {failures} calls could fail");
}
