//! Meshes that are the cage of a smooth surface.

use super::*;
use crate::scene::{NamedValues, Shape, Values};
use crate::testing::distance;
use crate::values::DISPLAY_COLOR;

/// A cube from -1 to 1, with something more about it. Its last four points are the top.
fn cube(more: &str) -> String {
    format!(
        r#"def Mesh "Stone"
        {{
            int[] faceVertexCounts = [4, 4, 4, 4, 4, 4]
            int[] faceVertexIndices = [
                0, 3, 2, 1,  0, 1, 5, 4,  1, 2, 6, 5,  2, 3, 7, 6,  3, 0, 4, 7,  4, 5, 6, 7
            ]
            point3f[] points = [
                (-1, -1, -1), (1, -1, -1), (1, 1, -1), (-1, 1, -1),
                (-1, -1, 1), (1, -1, 1), (1, 1, 1), (-1, 1, 1)
            ]
            {more}
        }}"#
    )
}

/// Two squares next to each other, from 0 to 2.
fn squares(more: &str) -> String {
    format!(
        r#"def Mesh "Sheet"
        {{
            int[] faceVertexCounts = [4, 4]
            int[] faceVertexIndices = [0, 1, 4, 3, 1, 2, 5, 4]
            point3f[] points = [(0, 0, 0), (1, 0, 0), (2, 0, 0), (0, 1, 0), (1, 1, 0), (2, 1, 0)]
            {more}
        }}"#
    )
}

fn only_shape(scene: &Scene) -> &Shape {
    let [shape] = &scene.shapes[..] else {
        panic!("one shape, not {}", scene.shapes.len());
    };
    shape
}

#[test]
fn a_cage_becomes_a_smooth_surface() {
    // Its own normals do not count.
    let wrong = r#"normal3f[] normals = [(0, 0, 1)] ( interpolation = "constant" )"#;
    let scene = read_text("smooth", &cube(wrong));
    assert_eq!(missing(&scene), []);
    let shape = only_shape(&scene);
    // `smooth.rs` works out by hand where the corners go.
    let corner = Vec3::splat(0.5);
    assert!(shape.points.iter().any(|p| p.distance(corner) < 1e-6));
    let Some(Values::Points(normals)) = &shape.normals else {
        panic!("a normal for each point");
    };
    assert_eq!(normals.len(), shape.points.len());
    let outside = |(normal, point): (&Vec3, &Vec3)| normal.dot(point.normalize()) > 0.9;
    assert!(normals.iter().zip(&shape.points).all(outside));
}

#[test]
fn the_cage_can_be_shown_instead() {
    let stage = open_text("cage", &cube("")).with_cages();
    for mut stage in [stage.again(), stage] {
        let scene = stage.read().unwrap();
        assert_eq!(only_shape(&scene).triangles.len(), 12);
        assert_eq!(only_shape(&scene).normals, None);
        let expected = "It is to be smoothed (`catmullClark`). The cage that controls it is shown.";
        assert_eq!(missing(&scene), [("/Stone".into(), expected.into())]);
    }
}

#[test]
fn the_file_says_what_stays_sharp() {
    let scene = read_text(
        "sharp",
        &cube(
            r#"int[] creaseIndices = [4, 5, 6, 7, 4]
            int[] creaseLengths = [5]
            float[] creaseSharpnesses = [10]
            int[] cornerIndices = [0]
            float[] cornerSharpnesses = [10]
            int[] holeIndices = [0]"#,
        ),
    );
    assert_eq!(missing(&scene), []);
    let points = &only_shape(&scene).points;
    let on_top = points.iter().filter(|point| point.z == 1.0).count();
    assert!(on_top > 4, "the whole top stays flat");
    let sharp = vec3(-1.0, -1.0, -1.0);
    assert!(points.contains(&sharp) && !points.contains(&-sharp));
    let is_closed_below = |shape: &Shape| {
        let mut points = shape.points.iter();
        points.any(|point| point.z < 0.0 && point.truncate().length() < 0.2)
    };
    assert!(!is_closed_below(only_shape(&scene)));
    assert!(is_closed_below(only_shape(&read_text("whole", &cube("")))));

    let scene = read_text("lost", &cube("int[] creaseIndices = [4, 5]"));
    let expected = "The lists of its creases do not fit each other. It is smoothed without them.";
    assert_eq!(missing(&scene), [("/Stone".into(), expected.into())]);
}

#[test]
fn the_file_says_what_happens_at_an_outline() {
    let corner = |rule: &str| {
        let scene = read_text("outline", &squares(rule));
        assert_eq!(missing(&scene), []);
        let points = scene.shapes.into_iter().flat_map(|shape| shape.points);
        points.map(|point| point.x + point.y).reduce(f32::min)
    };
    assert_eq!(corner(""), Some(0.0));
    let edges = corner(r#"uniform token interpolateBoundary = "edgeOnly""#);
    assert!(edges > Some(0.1), "{edges:?}");
    // All faces are at the outline, so there is nothing to see.
    let nothing = corner(r#"uniform token interpolateBoundary = "none""#);
    assert_eq!(nothing, None);
}

#[test]
fn the_file_chooses_the_rule_for_triangles() {
    // `smooth.rs` works out by hand where the corners go.
    for (rule, part) in [("catmullClark", 2.0 / 9.0), ("smooth", 13.0 / 75.0)] {
        let text = format!(
            r#"def Mesh "Stone"
            {{
                int[] faceVertexCounts = [3, 3, 3, 3]
                int[] faceVertexIndices = [0, 1, 2, 0, 3, 1, 0, 2, 3, 1, 3, 2]
                point3f[] points = [(1, 1, 1), (-1, -1, 1), (1, -1, -1), (-1, 1, -1)]
                uniform token triangleSubdivisionRule = "{rule}"
            }}"#
        );
        let scene = read_text("triangles", &text);
        let points = &only_shape(&scene).points;
        let corner = Vec3::splat(part);
        assert!(points.iter().any(|p| p.distance(corner) < 1e-6), "{rule}");
    }
}

#[test]
fn colors_become_smooth_where_the_file_says_so() {
    let red_in_the_middle = |colors: &str| {
        let scene = read_text(
            "colors",
            &squares(&format!("color3f[] primvars:displayColor = {colors}")),
        );
        assert_eq!(missing(&scene), []);
        let shape = only_shape(&scene);
        let Some(NamedValues::Three(Values::Corners(colors))) = shape.named(DISPLAY_COLOR) else {
            panic!("a color for each corner");
        };
        let corners = shape.triangles.as_flattened().iter();
        let all = corners.zip(colors.as_flattened());
        let middle = all.filter(|(point, _)| shape.points[**point as usize].x == 1.0);
        let mut middle: Vec<_> = middle.map(|(_, color)| color.x).collect();
        middle.dedup_by(|a, b| (*a - *b).abs() < 1e-6);
        middle
    };
    // By hand: between 0 and 3, a one ends up at (0 + 4 * 1 + 3) / 6.
    let smooth = red_in_the_middle(
        r#"[(0, 0, 0), (1, 0, 0), (3, 0, 0)] ( interpolation = "faceVarying" )
        int[] primvars:displayColor:indices = [0, 1, 1, 0, 1, 2, 2, 1]"#,
    );
    assert!(
        matches!(smooth[..], [red] if (red - 7.0 / 6.0).abs() < 1e-6),
        "{smooth:?}"
    );
    let linear = red_in_the_middle(
        r#"[(0, 0, 0), (1, 0, 0), (3, 0, 0)] ( interpolation = "faceVarying" )
        int[] primvars:displayColor:indices = [0, 1, 1, 0, 1, 2, 2, 1]
        uniform token faceVaryingLinearInterpolation = "all""#,
    );
    assert_eq!(linear, [1.0]);
    let each_face_alone = red_in_the_middle(
        r#"[
            (0, 0, 0), (1, 0, 0), (1, 0, 0), (0, 0, 0), (1, 0, 0), (3, 0, 0), (3, 0, 0), (1, 0, 0)
        ] ( interpolation = "faceVarying" )"#,
    );
    assert_eq!(each_face_alone, [1.0]);

    let scene = read_text(
        "few",
        &cube(r#"color3f[] primvars:displayColor = [(1, 0, 0)] ( interpolation = "vertex" )"#),
    );
    assert_eq!(only_shape(&scene).named(DISPLAY_COLOR), None);
    let expected = "It has 1 colors, but needs 8. They are not used.";
    assert_eq!(missing(&scene), [("/Stone".into(), expected.into())]);
}

#[test]
fn what_cannot_be_smoothed_says_why() {
    let scene = read_text("loop", &cube(r#"uniform token subdivisionScheme = "loop""#));
    assert_eq!(only_shape(&scene).triangles.len(), 12);
    let expected = "It is to be smoothed (`loop`), but that is a rule for triangles, and one of its faces has 4 corners. The cage that controls it is shown.";
    assert_eq!(missing(&scene), [("/Stone".into(), expected.into())]);

    // A mesh that contradicts itself is not a cage either.
    let scene = read_text("broken", &cube("int[] holeIndices = [6]"));
    assert_eq!(scene.objects, []);
    let expected = "Its face 6 is a hole, but it has only 6. It is left out.";
    assert_eq!(missing(&scene), [("/Stone".into(), expected.into())]);
}

#[test]
fn rocks_are_like_their_twins_in_the_museum() {
    // Three cages with different rules, one of them with a sharp corner and a sharp ridge. Next
    // to each stands its smooth surface, which another program has worked out.
    let file = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../fixtures/usd/museum/geometry/meshes/subdivision/subdivision.usda"
    );
    let scene = Stage::open(file).unwrap().read().unwrap();
    let rock = |path: String| {
        let all = objects(&scene);
        let (_, object) = all.iter().find(|(found, _)| *found == path).unwrap();
        let shape = &scene.shapes[object.shape as usize];
        let points = shape.points.iter();
        let points = points.map(|p| object.to_world.transform_point3(p.as_dvec3()).as_vec3());
        (
            points.collect::<Vec<_>>(),
            &shape.triangles,
            box_of(&scene, object),
        )
    };
    // The file says how far aside the twins stand.
    for (piece, aside) in [("CatmullClark", 0.94), ("Loop", 0.52), ("Bilinear", 0.52)] {
        let (points, triangles, _) = rock(format!("/subdivision/Pieces/{piece}/Live/Body/Rock"));
        let (twin, _, [low, high]) = rock(format!("/subdivision/Pieces/{piece}/Reference/Rock"));
        let size = low.distance(high) as f32;
        for point in twin.iter().step_by(17) {
            let point = point - vec3(aside, 0.04, 0.0);
            let triangles = triangles.iter();
            let distances = triangles.map(|t| distance(point, t.map(|i| points[i as usize])));
            let off = distances.reduce(f32::min).unwrap();
            assert!(off < size / 4000.0, "{piece}: {off} at {point}");
        }
    }
}
