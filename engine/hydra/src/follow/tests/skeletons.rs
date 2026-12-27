//! Meshes whose points are moved by bones. The numbers are worked out by hand.

use std::f32::consts::FRAC_1_SQRT_2;

use glam::vec3;

use super::*;
use crate::scene::{Scene, Shape, Values};

fn live() -> Live {
    Live::new(Stage::open(SKELETONS).unwrap())
}

/// The only shape at a path, and where it is.
fn at<'a>(scene: &'a Scene, path: &str) -> (&'a Shape, DAffine3) {
    let mut there = (0..scene.objects.len()).filter(|&i| scene.object_path(i) == path);
    let object = &scene.objects[there
        .next()
        .unwrap_or_else(|| panic!("{path} is not shown"))];
    assert_eq!(there.next(), None, "{path} is there twice");
    (&scene.shapes[object.shape as usize], object.to_world)
}

#[track_caller]
fn assert_close(found: &[Vec3], expected: &[Vec3]) {
    let mut both = found.iter().zip(expected);
    let is_close = found.len() == expected.len() && both.all(|(a, b)| a.abs_diff_eq(*b, 1e-6));
    assert!(is_close, "{found:?} instead of {expected:?}");
}

#[test]
fn points_go_where_the_bones_take_them() {
    let mut live = live();
    let scene = live.scene();
    assert_eq!(scene.missing, []);
    let (sleeve, _) = at(&scene, "/Arm/Sleeve");
    assert_close(&sleeve.points[..3], &[Vec3::ZERO, Vec3::X, 2.0 * Vec3::X]);

    // The last point is half on the upper bone, which stays, and half on the lower one.
    for (frame, up) in [
        (5.0, vec3(FRAC_1_SQRT_2, FRAC_1_SQRT_2, 0.0)),
        (10.0, Vec3::Y),
    ] {
        live.stage.show_frame(frame);
        live.update();
        let scene = live.scene();
        let (sleeve, _) = at(&scene, "/Arm/Sleeve");
        let half = (Vec3::X + up) / 2.0;
        let front = [Vec3::ZERO, Vec3::X, Vec3::X + up];
        let back = [Vec3::Z, Vec3::X + Vec3::Z, Vec3::X + half + Vec3::Z];
        assert_close(&sleeve.points, &[front, back].concat());

        // The normals turn along. OpenUSD does not make the mixed one as long as the others,
        // but we do.
        let Some(Values::Points(normals)) = &sleeve.normals else {
            panic!("{:?}", sleeve.normals);
        };
        let turned = vec3(-up.y, up.x, 0.0);
        let mixed = (Vec3::Y + turned).normalize();
        assert_close(
            normals,
            &[Vec3::Y, Vec3::Y, turned, Vec3::Y, Vec3::Y, mixed],
        );
        // It does not matter how the file keeps its lists.
        let (lining, _) = at(&scene, "/Arm/Lining");
        assert_eq!(lining.points, sleeve.points);
        assert_eq!(lining.normals, sleeve.normals);

        let (watch, to_world) = at(&scene, "/Arm/Watch");
        let points: Vec<Vec3> = (watch.points.iter())
            .map(|point| to_world.transform_point3(point.as_dvec3()).as_vec3())
            .collect();
        let start = Vec3::X + up;
        assert_close(&points, &[start, start + up, start + Vec3::Z]);
    }
}

#[test]
fn copies_can_have_poses_of_their_own() {
    let mut live = live();
    live.stage.show_frame(10.0);
    live.update();
    let scene = live.scene();
    for (path, z, tail) in [
        ("First", 0.0, 1.0),
        ("Second", 10.0, 5.0),
        ("Third", 20.0, 5.0),
    ] {
        let (skin, to_world) = at(&scene, &format!("/Pond/{path}/Skin"));
        assert_close(&skin.points, &[Vec3::ZERO, vec3(1.0, 0.0, tail), Vec3::Y]);
        assert_eq!(to_world.translation, dvec3(0.0, 0.0, z));
    }
}

#[test]
fn a_mesh_can_turn_into_another_shape() {
    let mut live = live();
    live.stage.show_frame(2.5);
    live.update();
    let scene = live.scene();
    let (mouth, _) = at(&scene, "/Face/Mouth");
    assert_close(&mouth.points, &[Vec3::ZERO, Vec3::X, 1.5 * Vec3::Y]);
}

const BROKEN: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/src/follow/tests/broken-bones.usda"
);

fn broken() -> Live {
    Live::new(Stage::open(BROKEN).unwrap())
}

/// OpenUSD only prints these, if at all, and shows something else than the file wants.
#[test]
fn what_is_wrong_about_bones_is_said() {
    let missing = broken().scene().missing;
    let said: Vec<_> = (missing.iter())
        .map(|missing| (&*missing.path, &*missing.what))
        .collect();
    assert_eq!(
        said,
        [
            (
                "/Ball/Nose",
                "Bones move it, which a `sphere` does not show yet. It stays where it is."
            ),
            (
                "/BoneInFront/Skin",
                "Its skeleton `Bones` has a bone in front of the one that it hangs on. It is in \
                 the wrong place."
            ),
            (
                "/BonesOfOthers/Skin",
                "1 of its 3 points are held by bones that its skeleton does not have. Some of it \
                 is in the wrong place."
            ),
            (
                "/FaceNormals/Skin",
                "Its normals do not follow its bones, because they do not belong to its points."
            ),
            (
                "/FarPoint/Skin",
                "Its blend shape `open` moves points that are not there. They are left out."
            ),
            (
                "/FewPlaces/Skin",
                "Its skeleton `Bones` does not say where each of its bones was when it got its \
                 points. It is in the wrong place."
            ),
            (
                "/FewSteps/Swim",
                "It does not say for each of its bones how it moves. What is on them is in the \
                 wrong place."
            ),
            (
                "/FewWeights/Skin",
                "It has 3 bones and 2 weights for 3 points, which does not fit. It is in the \
                 wrong place."
            ),
            (
                "/InBetween/Skin",
                "Its blend shape `open` has a step in between, `half`, without a weight of its \
                 own. It is left out."
            ),
            (
                "/LoosePoint/Skin",
                "1 of its 3 points are held by no bone. They fall onto one place."
            ),
            (
                "/ManyWeights/Swim",
                "It does not have one weight for each of its blend shapes. The rest is left out."
            ),
            (
                "/NoAnimation/Skin",
                "Its animation `Nowhere` is not in the scene."
            ),
            (
                "/NoMatrix/Skin",
                "Its `skel:geomBindTransform` is no matrix. It falls onto one place."
            ),
            (
                "/NoMoves/Skin",
                "Its skeleton `Bones` does not say where each of its bones is when nothing moves \
                 it. It is in the wrong place."
            ),
            (
                "/NoMoves/Swim",
                "It does not say for each of its bones how it moves. What is on them is in the \
                 wrong place."
            ),
            (
                "/NoName/Skin",
                "It has 1 blend shapes and 0 names for them. The rest is left out."
            ),
            (
                "/NoRest/Skin",
                "Its skeleton `Bones` does not say where each of its bones is when nothing moves \
                 it. It is in the wrong place."
            ),
            (
                "/NoShape/Skin",
                "Its blend shape `open` is not in the scene."
            ),
            (
                "/NoSkeleton/Skin",
                "Its skeleton `Nowhere` is not in the scene. Nothing moves it."
            ),
            (
                "/NoSuchBone/Skin",
                "1 of its 3 points are held by bones that its skeleton does not have. Some of it \
                 is in the wrong place."
            ),
            (
                "/NoWeights/Swim",
                "It does not have one weight for each of its blend shapes. The rest is left out."
            ),
            (
                "/OddNames/Skin",
                "Its skeleton `Bones` has a bone with a name that USD does not allow. Nobody \
                 knows which one it hangs on."
            ),
            (
                "/OtherWay/Skin",
                "USD has no `cubic` for the way in which bones bend it. They do it in the usual \
                 way."
            ),
            (
                "/OwnNormals/Skin",
                "Its normals do not follow its blend shapes yet."
            ),
            (
                "/SameStep/Skin",
                "Its blend shape `open` has a step in between, `second`, without a weight of its \
                 own. It is left out."
            ),
            (
                "/ShortList/Skin",
                "Its blend shape `open` does not say for each of its points how far it moves. \
                 Some stay behind."
            ),
            (
                "/Twice/Skin",
                "Its blend shape `open` is there twice. Only the first one is shown."
            ),
            (
                "/Unreadable/Skin",
                "It does not say which bones hold it, or in a way that nobody can read. They do \
                 not move it."
            ),
            (
                "/WrongIndex/Skin",
                "It has 0 bones and 3 weights for 3 points, which does not fit. It is in the \
                 wrong place."
            ),
            (
                "/WrongNormals/Skin",
                "Some of its normals are not numbers. They are not used."
            ),
            (
                "/ZeroForEach/Skin",
                "It has 1 bones and 1 weights for 3 points, which does not fit. It is in the \
                 wrong place."
            ),
        ]
    );
}

/// A blend shape, an animation and a skeleton are none of the meshes that they move.
#[test]
fn bones_can_be_put_right() {
    const REST: &str = "uniform matrix4d[] restTransforms = [\
        ((1, 0, 0, 0), (0, 1, 0, 0), (0, 0, 1, 0), (0, 0, 0, 1)), \
        ((1, 0, 0, 0), (0, 1, 0, 0), (0, 0, 1, 0), (0, 0, 1, 1))]";
    let mut live = broken();
    for (figure, inside, right) in [
        ("ShortList", "Skin/Open", "uniform int[] pointIndices = [2]"),
        ("ManyWeights", "Swim", "float[] blendShapeWeights = [1]"),
        (
            "BoneInFront",
            "Bones",
            r#"uniform token[] joints = ["Body", "Body/Tail"]"#,
        ),
        (
            "FewWeights",
            "Skin",
            "float[] primvars:skel:jointWeights = [1, 1, 1]",
        ),
        ("NoRest", "Bones", REST),
    ] {
        let is_wrong = |live: &Live| {
            let missing = live.scene().missing;
            let mut paths = missing.iter().map(|missing| &missing.path);
            paths.any(|path| path.starts_with(&format!("/{figure}/")))
        };
        let path = format!("/{figure}/{inside}");
        // The first word about a thing has all of it read again. What counts is the second one.
        say(&mut live, &path, "custom int note = 1");
        live.update();
        assert!(is_wrong(&live), "{figure}");
        say(&mut live, &path, right);
        live.update();
        assert!(!is_wrong(&live), "{figure}");
        let scene = live.scene();
        let (skin, _) = at(&scene, &format!("/{figure}/Skin"));
        let moved = [Vec3::ZERO, vec3(1.0, 0.0, 1.0), 3.0 * Vec3::Y];
        assert_close(&skin.points, &moved);
    }
}

/// OpenUSD only looks again at a mesh that something moved before.
#[test]
fn bones_can_come_later() {
    let text = std::fs::read_to_string(BROKEN).unwrap();
    let binding = "        rel skel:skeleton = </Figure/Bones>\n";
    assert!(text.contains(binding));
    let mut live = Live::new(open_text("no-bones", &text.replace(binding, "")));
    let skin = |live: &Live, figure| {
        let scene = live.scene();
        let mut missing = scene.missing.iter().map(|missing| &missing.path);
        assert!(!missing.any(|path| path.contains(figure)), "{figure}");
        at(&scene, &format!("/{figure}/Skin")).0.points.clone()
    };
    let still = [Vec3::ZERO, Vec3::X, Vec3::Y];
    let moved = [Vec3::ZERO, vec3(1.0, 0.0, 1.0), 3.0 * Vec3::Y];
    // The second one hands them down.
    for (figure, inside) in [("AllRight", "/Skin"), ("NormalsThatStay", "")] {
        let path = format!("/{figure}{inside}");
        say(&mut live, &path, "custom int note = 1");
        live.update();
        assert_close(&skin(&live, figure), &still);
        say(
            &mut live,
            &path,
            &format!("rel skel:skeleton = </{figure}/Bones>"),
        );
        live.update();
        assert_close(&skin(&live, figure), &moved);
        say(&mut live, &path, "rel skel:skeleton = None");
        live.update();
        assert_close(&skin(&live, figure), &still);
    }
}

#[test]
fn a_blend_shape_can_get_the_name_that_an_animation_uses() {
    let mut live = broken();
    let bent = [Vec3::ZERO, vec3(1.0, 0.0, 1.0), Vec3::Y];
    let moved = [Vec3::ZERO, vec3(1.0, 0.0, 1.0), 3.0 * Vec3::Y];
    for (name, right) in [("open", moved), ("shut", bent), ("open", moved)] {
        let names = format!("uniform token[] skel:blendShapes = [\"{name}\"]");
        say(&mut live, "/AllRight/Skin", &names);
        live.update();
        let scene = live.scene();
        assert_close(&at(&scene, "/AllRight/Skin").0.points, &right);
    }
}

/// Numbers of points that no mesh has are left out, but not those of a large one, wherever that is.
#[test]
fn a_blend_shape_moves_the_last_point_of_a_large_mesh() {
    const LAST: usize = 70_000;
    let points = "(0, 0, 0), (1, 0, 0), ".repeat(LAST / 2);
    let large = format!(
        "point3f[] points = [{points}(0, 1, 0)]\n\
         int[] faceVertexIndices = [0, 1, {LAST}]"
    );
    let open = format!("over \"Open\" {{\nuniform int[] pointIndices = [{LAST}]\n}}");
    let of_copies = said(
        "/Fish/Skin",
        &format!(
            "{large}\n\
             uniform token[] skel:blendShapes = [\"open\"]\n\
             rel skel:blendShapeTargets = </Face/Mouth/Open>"
        ),
    );
    let motion = said(
        "/Slow",
        "uniform token[] blendShapes = [\"open\"]\n\
         float[] blendShapeWeights = [1]",
    );
    for (path, text) in [
        (
            "/Face/Mouth",
            said("/Face/Mouth", &format!("{large}\n{open}")),
        ),
        // Hydra keeps what is in copies elsewhere.
        (
            "/Pond/First/Skin",
            [said("/Face/Mouth", &open), of_copies, motion].concat(),
        ),
    ] {
        let mut live = live();
        live.stage.show_frame(10.0);
        live.stage.overlay(&text);
        live.update();
        let scene = live.scene();
        assert_eq!(at(&scene, path).0.points[LAST], 3.0 * Vec3::Y, "{path}");
    }
}
