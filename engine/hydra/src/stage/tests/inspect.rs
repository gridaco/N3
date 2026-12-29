use super::*;

fn room() -> Stage {
    Stage::open(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../fixtures/usd/n3/room-moves.usda"
    ))
    .unwrap()
}

#[test]
fn children_are_composed_and_keep_the_instance_path() {
    let stage = room();
    assert_eq!(stage.units(), (1.0, "Y"));
    let settings = stage.inspect("/Render/Settings").unwrap();
    assert!(
        settings
            .properties
            .iter()
            .any(|p| p.name == "camera" && p.type_name == "rel" && p.value == "/Room/Camera")
    );
    let roots = stage.children("/").unwrap();
    assert!(
        roots
            .iter()
            .any(|prim| prim.path == "/Room" && prim.has_children)
    );
    assert!(roots.iter().any(|prim| prim.path == "/Shared"), "class");
    for path in ["/Room/ShortBox", "/Room/TallBox"] {
        let instance = stage.inspect(path).unwrap().prim;
        assert!(instance.instance && instance.active && instance.has_children);
        let children = stage.children(path).unwrap();
        let [mesh] = children.as_slice() else {
            panic!("{children:?}")
        };
        assert_eq!(mesh.path, format!("{path}/Mesh"));
        assert_eq!(mesh.type_name, "Mesh");
        assert!(mesh.proxy && !mesh.has_children);
        let details = stage.inspect(&mesh.path).unwrap();
        assert_eq!(&details.prim, mesh);
        assert!(
            details
                .properties
                .iter()
                .any(|a| a.name == "points" && a.value == "Array")
        );
    }
    for path in [
        "",
        "Room",
        "bad name",
        "/Lost",
        "/Room.visibility",
        "/Room[1]",
    ] {
        assert!(stage.children(path).is_err(), "{path}");
        assert!(stage.inspect(path).is_err(), "{path}");
    }
    assert!(stage.inspect("/").is_err());
}

#[test]
fn inspection_uses_the_current_time_without_authoring() {
    let mut stage = room();
    let path = "/Room/ShortBox";
    let before = stage.placed(path);
    for (time, x, z) in [(1.0, 0.6, 0.35), (24.0, -0.2, 0.4), (1.0, 0.6, 0.35)] {
        stage.show_frame(time);
        let info = stage.inspect(path).unwrap();
        let translate = info
            .properties
            .iter()
            .find(|a| a.name == "xformOp:translate")
            .unwrap();
        assert_eq!(translate.source, "time samples");
        assert_eq!(translate.value, format!("({x}, 0.3, {z})"));
        assert_eq!(stage.place_of(path).unwrap().translation, dvec3(x, 0.3, z));
        assert_eq!(stage.placed(path), before);
    }
    for (prim, name, value) in [
        ("Camera", "focalLength", "0.35"),
        ("Light", "inputs:intensity", "16"),
    ] {
        let info = stage.inspect(&format!("/Room/{prim}")).unwrap();
        assert!(
            info.properties
                .iter()
                .any(|a| a.name == name && a.value == value && a.source == "authored"),
            "{info:?}"
        );
        assert!(
            info.properties
                .iter()
                .any(|a| a.source == "schema fallback")
        );
    }
}

#[test]
fn inherited_visibility_and_material_and_prims_without_a_picture() {
    let mut stage = open_text(
        "inspect",
        r#"
def Xform "Room" (
    prepend apiSchemas = ["MaterialBindingAPI"]
) {
    rel material:binding = </Room/Paint>
    token visibility.timeSamples = {1: "inherited", 2: "invisible"}
    def Material "Paint" {
        token outputs:surface.connect = </Room/Paint/Shader.outputs:surface>
        def Shader "Shader" {
            token outputs:surface
        }
    }
    def Cube "Box" {}
    def Scope "Off" (active = false) {}
    def FutureType "New" {
        custom string note = "inspect me"
    }
}
"#,
    );
    let children = stage.children("/Room").unwrap();
    assert!(children.iter().any(|p| p.path == "/Room/Off" && !p.active));
    assert!(!stage.inspect("/Room/Off").unwrap().prim.active);
    let paint = stage.inspect("/Room/Paint").unwrap();
    assert!(
        paint
            .properties
            .iter()
            .any(|p| p.source == "connection" && p.value == "/Room/Paint/Shader.outputs:surface")
    );
    let new = stage.inspect("/Room/New").unwrap();
    assert_eq!(new.prim.type_name, "FutureType");
    assert_eq!(new.properties[0].value, "inspect me");
    for (time, visibility) in [(1.0, "inherited"), (2.0, "invisible")] {
        stage.show_frame(time);
        let info = stage.inspect("/Room/Box").unwrap();
        assert_eq!(info.visibility, visibility);
        assert!(!info.properties.iter().any(|a| a.name == "visibility"));
        assert_eq!(info.material, "/Room/Paint");
        assert_eq!(info.binding, "/Room.material:binding");
    }
}
#[test]
fn control_mesh_preserves_copy_identity_polygons_and_holes() {
    let mut stage = open_text(
        "source-mesh",
        r#"
(
    startTimeCode = 1
    endTimeCode = 3
)
def PointInstancer "Set" {
    rel prototypes = [</Set/Piece>]
    int[] protoIndices = [0,0]
    int64[] ids.timeSamples = {1:[20,30],3:[20,40]}
    point3f[] positions = [(0,0,0),(10,0,0)]
    def Xform "Piece" {
        def Mesh "Body" {
            int[] faceVertexCounts = [4,3]
            int[] faceVertexIndices.timeSamples = {
                1: [0,1,2,3,0,2,3], 2: [1,2,3,0,0,2,3]
            }
            int[] holeIndices = [1]
            point3f[] points = [(0,0,0),(1,0,0),(1,1,0),(0,1,0)]
        }
    }
}
def Cube "Solid" {}
"#,
    );
    let path = "/Set[1]/Body";
    let original = stage.source_mesh(path).unwrap();
    assert_eq!(original.prim, "/Set/Piece/Body");
    assert_eq!(original.copy_id, Some(30));
    assert_eq!(
        original.points,
        [Vec3::ZERO, Vec3::X, Vec3::X + Vec3::Y, Vec3::Y]
    );
    assert_eq!(original.faces, [vec![0, 1, 2, 3], vec![]]);
    assert_eq!(original.fill.len(), 2);
    assert!(original.fill.iter().all(|&(face, _)| face == 0));
    assert!(!original.corresponds(&stage.source_mesh("/Set[0]/Body").unwrap()));
    stage.show_frame(2.);
    let second = stage.source_mesh(path).unwrap();
    assert!(!original.corresponds(&second));
    stage.show_frame(3.);
    assert!(!second.corresponds(&stage.source_mesh(path).unwrap()));
    for bad in [
        "/Solid",
        "/Set[9]/Body",
        "/Set[1]/Body[0]",
        "/Set[1]/../Body",
        "/Set[missing]",
    ] {
        assert!(stage.source_mesh(bad).is_err(), "{bad}");
    }
    assert!(stage.session_empty());
}

#[test]
fn native_proxies_keep_their_authored_points_and_instance_path() {
    let stage = room();
    let first = stage.source_mesh("/Room/ShortBox/Mesh").unwrap();
    let second = stage.source_mesh("/Room/TallBox/Mesh").unwrap();
    assert_eq!(first.points.len(), 8);
    assert_eq!(first.faces.len(), 6);
    assert_eq!(first.fill.len(), 12);
    assert_eq!(first.points, second.points);
    assert_ne!(first.prim, second.prim);
    assert!(!first.corresponds(&second));
    assert!(stage.session_empty());
}
