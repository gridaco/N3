//! Moving things, and which thing it is that moves.

use glam::{DAffine3, DMat3, DVec3, dvec3};

use super::{box_of, objects, open_text};
use crate::stage::{Error, Stage};
use crate::testing::SKELETONS;

/// Turned, stretched and somewhere else.
fn somewhere() -> DAffine3 {
    let turn = DMat3::from_rotation_y(0.7) * DMat3::from_rotation_x(-0.3);
    DAffine3::from_mat3_translation(
        turn * DMat3::from_diagonal(dvec3(2.0, 0.5, 1.5)),
        dvec3(0.3, -1.2, 4.0),
    )
}

/// Up to what rounding does to numbers of this size.
fn is_same(a: DAffine3, b: DAffine3) -> bool {
    a.abs_diff_eq(b, 1e-12)
}

fn refusal(stage: &mut Stage, path: &str) -> String {
    match stage.place(path, DAffine3::IDENTITY) {
        Err(error @ Error::Place { .. }) => error.to_string(),
        other => panic!("{path} is not refused: {other:?}"),
    }
}

const HOUSE: &str = r#"(
    endTimeCode = 10
    metersPerUnit = 0.01
    startTimeCode = 0
    upAxis = "Z"
)
def Xform "House"
{
    double3 xformOp:translate = (10, 20, 30)
    float3 xformOp:rotateXYZ = (10, 20, 30)
    float3 xformOp:scale = (2, 3, 0.5)
    uniform token[] xformOpOrder = ["xformOp:translate", "xformOp:rotateXYZ", "xformOp:scale"]
    def Cube "Still"
    {
    }
    def Cube "Busy"
    {
        double3 xformOp:translate = (1, 0, 0)
        double3 xformOp:translate:pivot = (0, 5, 0)
        float xformOp:rotateX.timeSamples = { 0: 0, 10: 90 }
        uniform token[] xformOpOrder = ["xformOp:translate", "xformOp:translate:pivot", "xformOp:rotateX", "!invert!xformOp:translate:pivot"]
    }
    def Cube "Alone"
    {
        double3 xformOp:translate = (1, 0, 0)
        uniform token[] xformOpOrder = ["!resetXformStack!", "xformOp:translate"]
    }
    def "Chair" (
        instanceable = true
        references = </Chair>
    )
    {
    }
    def "SecondChair" (
        instanceable = true
        references = </Chair>
    )
    {
    }
    def PointInstancer "Books"
    {
        rel prototypes = </House/Books/Book>
        int[] protoIndices = [0, 0]
        point3f[] positions = [(0, 0, 0), (5, 0, 0)]
        def Cube "Book"
        {
        }
    }
    def Scope "Things"
    {
        def Cube "Thing"
        {
        }
    }
}
def Xform "Flat"
{
    float3 xformOp:scale = (1, 1, 0)
    uniform token[] xformOpOrder = ["xformOp:scale"]
    def Cube "Box"
    {
    }
}
class Xform "Chair"
{
    def Cube "Seat"
    {
    }
    def "Cushion" (
        instanceable = true
        references = </Cushion>
    )
    {
    }
    def PointInstancer "Legs"
    {
        rel prototypes = </Chair/Legs/Leg>
        int[] protoIndices = [0, 0]
        point3f[] positions = [(0, 0, 0), (5, 0, 0)]
        def Cube "Leg"
        {
        }
    }
}
class Xform "Cushion"
{
    def Cube "Fabric"
    {
    }
}
"#;

#[test]
fn a_thing_goes_where_it_is_put() {
    // In centimeters with Z up, in a parent that is turned, stretched and elsewhere.
    let mut stage = open_text("places", HOUSE);
    for path in [
        "/House/Still",
        "/House/Busy",
        "/House/Alone",
        "/House/Things/Thing",
        "/House",
    ] {
        stage.place(path, somewhere()).unwrap();
        assert!(
            is_same(stage.place_of(path).unwrap(), somewhere()),
            "{path}"
        );
        // And there it stays, whatever moved it before.
        stage.show_frame(7.0);
        assert!(
            is_same(stage.place_of(path).unwrap(), somewhere()),
            "{path}"
        );
        let scene = stage.read().unwrap();
        let drawn = objects(&scene).into_iter().find(|(known, _)| known == path);
        assert!(
            drawn.is_none_or(|(_, object)| is_same(object.to_world, somewhere())),
            "{path}"
        );
        stage.show_frame(0.0);
    }
}

/// Where a thing is and what is drawn of it, at some frames.
fn way(stage: &mut Stage, path: &str) -> Vec<(DAffine3, Vec<DAffine3>)> {
    let frames = [0.0, 3.0, 7.0, 10.0].into_iter();
    let way = frames.map(|frame| {
        stage.show_frame(frame);
        let all = objects(&stage.read().unwrap()).into_iter();
        let drawn = all.filter(|(known, _)| known.starts_with(path));
        let drawn = drawn.map(|(_, object)| object.to_world).collect();
        (stage.place_of(path).unwrap(), drawn)
    });
    way.collect()
}

#[test]
fn what_is_put_back_moves_as_if_nobody_had_touched_it() {
    for path in ["/House/Still", "/House/Busy", "/House/Alone", "/House"] {
        let mut stage = open_text("back", HOUSE);
        let before = way(&mut stage, path);
        assert!(before.iter().any(|(_, drawn)| !drawn.is_empty()), "{path}");
        let untouched = stage.placed(path);
        stage.show_frame(3.0);
        stage.place(path, somewhere()).unwrap();
        assert_ne!(way(&mut stage, path), before, "{path}");
        // Not in the frame in which it was moved.
        stage.show_frame(10.0);
        stage.put_back(path, &untouched).unwrap();
        assert_eq!(stage.placed(path), untouched);
        assert_eq!(way(&mut stage, path), before, "{path}");
        // There is nothing left to put back, and that is no mistake.
        stage.put_back(path, &untouched).unwrap();
        // And it can go elsewhere again.
        stage.place(path, somewhere()).unwrap();
        assert!(is_same(stage.place_of(path).unwrap(), somewhere()));
    }
}

/// A wheel that somebody has moved goes on with its car, also when that is elsewhere by now.
#[test]
fn what_is_put_back_keeps_its_place_in_what_is_around_it() {
    let car = r#"(
    endTimeCode = 10
    metersPerUnit = 1
    startTimeCode = 0
)
def Xform "Car"
{
    double3 xformOp:translate.timeSamples = { 0: (0, 0, 0), 10: (100, 0, 0) }
    uniform token[] xformOpOrder = ["xformOp:translate"]
    def Cube "Wheel"
    {
    }
}
"#;
    let mut stage = open_text("car", car);
    let wheel = "/Car/Wheel";
    let at = |x: f64| DAffine3::from_translation(dvec3(x, 0.0, 0.0));
    stage.place(wheel, at(3.0)).unwrap();
    let first = stage.placed(wheel);
    stage.show_frame(2.0);
    stage.place(wheel, at(25.0)).unwrap();
    let second = stage.placed(wheel);
    stage.show_frame(6.0);
    for (placed, x) in [(&first, 63.0), (&second, 65.0), (&first, 63.0)] {
        stage.put_back(wheel, placed).unwrap();
        assert!(is_same(stage.place_of(wheel).unwrap(), at(x)));
    }
}

#[test]
fn where_a_thing_is_counts_in_meters_with_y_up() {
    let text = r#"(
    metersPerUnit = 0.01
    upAxis = "Z"
)
def Cube "Box"
{
    double3 xformOp:translate = (100, 200, 300)
    uniform token[] xformOpOrder = ["xformOp:translate"]
}
"#;
    let place = open_text("meters", text).place_of("/Box").unwrap();
    assert!(place.translation.abs_diff_eq(dvec3(1.0, 3.0, -2.0), 1e-15));
    assert!(
        place
            .transform_vector3(DVec3::Z)
            .abs_diff_eq(dvec3(0.0, 0.01, 0.0), 1e-15)
    );
}

#[test]
fn an_instance_moves_with_everything_in_it() {
    let mut stage = open_text("instance", HOUSE);
    let before = stage.read().unwrap();
    let step = DAffine3::from_translation(dvec3(1.0, 2.0, 3.0));
    let place = stage.place_of("/House/Chair").unwrap();
    stage.place("/House/Chair", step * place).unwrap();
    let after = stage.read().unwrap();
    let mut moved = Vec::new();
    for ((path, old), (_, new)) in objects(&before).into_iter().zip(objects(&after)) {
        let [low, _] = box_of(&before, &old);
        let [new_low, _] = box_of(&after, &new);
        if (new_low - low).abs_diff_eq(dvec3(1.0, 2.0, 3.0), 1e-9) {
            moved.push(path);
        } else {
            assert_eq!(new, old, "{path}");
        }
    }
    let expected = ["Cushion/Fabric", "Legs[0]", "Legs[1]", "Seat"];
    assert_eq!(
        moved,
        expected.map(|inside| format!("/House/Chair/{inside}"))
    );
}

#[test]
fn what_cannot_move_is_refused_with_the_reason() {
    let mut stage = open_text("refused", HOUSE);
    let refusals = [
        (
            "/House/Chair/Seat",
            "it is part of /House/Chair, which only moves as a whole",
        ),
        (
            "/House/Chair/Cushion/Fabric",
            "it is part of /House/Chair, which only moves as a whole",
        ),
        (
            "/House/Books[1]",
            "it is only a number in the lists of a point instancer, and has no place of its own",
        ),
        (
            "/House/Things",
            "it is a `Scope`, which has no place of its own",
        ),
        ("/House/Nothing", "the file has nothing there"),
        ("not a path", "the file has nothing there"),
        (
            "/Flat/Box",
            "the transform of what is around it cannot be undone",
        ),
    ];
    for (path, why) in refusals {
        assert_eq!(refusal(&mut stage, path), format!("{path}: {why}"));
    }
    let flat = DAffine3::from_scale(dvec3(1.0, 0.0, 1.0));
    let refused = stage.place("/House/Still", flat).unwrap_err();
    assert_eq!(
        refused.to_string(),
        "/House/Still: Its transform squashes it flat."
    );
}

/// People grab what they see, which is always the innermost thing.
#[test]
fn the_outermost_instance_is_what_a_person_means() {
    let stage = open_text("handles", HOUSE);
    for (seen, meant) in [
        ("/House/Still", "/House/Still"),
        ("/House/Things/Thing", "/House/Things/Thing"),
        ("/House/Chair", "/House/Chair"),
        ("/House/Chair/Seat", "/House/Chair"),
        ("/House/Chair/Cushion/Fabric", "/House/Chair"),
        ("/House/Chair/Legs[1]", "/House/Chair"),
        ("/House/Books[1]", "/House/Books[1]"),
        ("/House/Books[1]/Cover", "/House/Books[1]"),
        ("/House/Books[1][2]/Title", "/House/Books[1]"),
    ] {
        assert_eq!(stage.handle(seen).as_deref(), Some(meant), "{seen}");
    }
    assert_eq!(stage.handle("/House/Nothing"), None);
    assert_eq!(stage.handle("not a path"), None);
}

/// A bone holds the mesh where it is, so moving that alone would do nothing.
#[test]
fn a_figure_moves_with_its_bones() {
    let mut stage = Stage::open(SKELETONS).unwrap();
    for (seen, meant) in [
        ("/Arm/Sleeve", "/Arm"),
        // It moves as one piece, but still with a bone.
        ("/Arm/Watch", "/Arm"),
        ("/Arm", "/Arm"),
        ("/Pond/First/Skin", "/Pond/First"),
    ] {
        assert_eq!(stage.handle(seen).as_deref(), Some(meant), "{seen}");
    }
    let refused = refusal(&mut stage, "/Arm/Sleeve");
    let why = "/Arm/Sleeve: it is part of /Arm, which only moves as a whole";
    assert_eq!(refused, why);

    stage.show_frame(7.0);
    let points = |stage: &mut Stage| {
        let scene = stage.read().unwrap();
        let all = objects(&scene).into_iter();
        let figure = all.filter(|(path, _)| path.starts_with("/Arm/"));
        let points = figure.flat_map(|(_, object)| {
            let points = scene.shapes[object.shape as usize].points.iter();
            points.map(move |point| object.to_world.transform_point3(point.as_dvec3()))
        });
        points.collect::<Vec<_>>()
    };
    let before = points(&mut stage);
    let step = dvec3(0.0, 3.0, 1.0);
    let place = DAffine3::from_translation(step) * stage.place_of("/Arm").unwrap();
    stage.place("/Arm", place).unwrap();
    let after = points(&mut stage);
    assert!(before.len() > 8);
    for (before, after) in before.into_iter().zip(after) {
        assert!(after.abs_diff_eq(before + step, 1e-6), "{before} {after}");
    }
}

/// Whatever they do in this frame.
#[test]
fn all_lights_of_a_file_are_known() {
    let text = r#"
def DomeLight "Sky"
{
    float inputs:intensity.timeSamples = { 0: 0, 10: 1 }
}
def Xform "Lamp" (
    instanceable = true
    references = </Shade>
)
{
}
def Cube "Box"
{
}
class Xform "Shade"
{
    def SphereLight "Bulb"
    {
        token visibility = "invisible"
    }
}
"#;
    let stage = open_text("lights", text);
    assert_eq!(stage.lights(), ["/Sky", "/Lamp/Bulb"]);
}
