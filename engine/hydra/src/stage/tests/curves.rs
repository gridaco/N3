use super::*;
use crate::NamedValues;

const LINE: &str = r#"
    uniform token type = "linear"
    int[] curveVertexCounts = [2, 2]
    point3f[] points = [(0,0,0),(1,0,0),(2,0,0),(3,0,0)]
"#;

fn scene(text: &str) -> Scene {
    read_text(
        "curve",
        &format!("(metersPerUnit = 1)\ndef BasisCurves \"Curve\" {{\n{text}\n}}"),
    )
}

fn curve(scene: &Scene) -> &crate::Shape {
    assert!(scene.missing.is_empty(), "{:?}", missing(scene));
    assert_eq!(paths(scene), ["/Curve"]);
    &scene.shapes[0]
}

#[test]
fn curves_inherit_widths_and_keep_a_color_per_strand() {
    let source = format!(
        r#"{LINE}
    float[] widths = [100] (interpolation = "constant")
    float[] primvars:widths = [2,4] (interpolation = "uniform")
    color3f[] primvars:displayColor = [(1,0,0),(0,0,1)] (interpolation = "uniform")
    "#
    );
    let scene = scene(&source);
    let shape = curve(&scene);
    let curves = shape.curves.as_ref().unwrap();
    assert_eq!(curves.counts, [2, 2]);
    assert_eq!(curves.radii, [1., 1., 2., 2.]);
    assert_eq!(
        shape.named("displayColor"),
        Some(&NamedValues::Three(Values::Points(vec![
            Vec3::X,
            Vec3::X,
            Vec3::Z,
            Vec3::Z
        ])))
    );
}

#[test]
fn curves_respect_pins_and_wraps() {
    for basis in ["catmullRom", "bspline"] {
        for wrap in ["nonperiodic", "pinned", "periodic"] {
            let scene = scene(&format!(
                r#"
                uniform token type = "cubic"
                uniform token basis = "{basis}"
                uniform token wrap = "{wrap}"
                int[] curveVertexCounts = [4]
                point3f[] points = [(0,0,0),(1,0,0),(2,0,0),(3,0,0)]
                float[] widths = [0.6,0.4,0.2,0] (interpolation = "vertex")
            "#
            ));
            let shape = curve(&scene);
            let radii = &shape.curves.as_ref().unwrap().radii;
            let (a, b) = (shape.points[0], *shape.points.last().unwrap());
            match wrap {
                "pinned" => {
                    assert_eq!((a, b), (Vec3::ZERO, 3. * Vec3::X));
                    assert!((radii[0] - 0.3).abs() < 1e-6);
                    assert!(radii.last().unwrap().abs() < 1e-6);
                }
                "periodic" => assert_eq!(a, b),
                _ => assert_eq!((a, b), (Vec3::X, 2. * Vec3::X)),
            }
        }
    }
}

#[test]
fn curves_evaluate_a_bezier_arc_and_vary_its_diameter_linearly() {
    let scene = scene(
        r#"
        uniform token type = "cubic"
        uniform token basis = "bezier"
        int[] curveVertexCounts = [4]
        point3f[] points = [(0,0,0),(1,2,0),(2,2,0),(3,0,0)]
        float[] widths = [0.4,0.0] (interpolation = "varying")
    "#,
    );
    let shape = curve(&scene);
    let radii = &shape.curves.as_ref().unwrap().radii;
    assert!(shape.points.len() > 3);
    for (&p, &r) in shape.points.iter().zip(radii) {
        let t = p.x / 3.;
        assert!((p.y - 6. * t * (1. - t)).abs() < 1e-6);
        assert!((r - 0.2 * (1. - t)).abs() < 1e-6);
    }
}

#[test]
fn curves_with_bad_topology_or_oriented_ribbons_are_named() {
    for (extra, reason) in [
        ("", "no widths"),
        ("float[] widths = [-1,-1,-1,-1]", "nonnegative"),
        ("float[] widths = [1,2,3]", "needs 4"),
        (
            "float[] widths = [1,1,1,1]\n normal3f[] normals = [(0,1,0)]",
            "ribbons",
        ),
    ] {
        let scene = scene(&format!("{LINE}\n {extra}"));
        assert!(scene.objects.is_empty());
        assert!(
            missing(&scene)
                .iter()
                .any(|(path, what)| path == "/Curve" && what.contains(reason)),
            "{:?}",
            missing(&scene)
        );
    }
    let bad = LINE.replace("2, 2", "2, 3");
    let scene = scene(&format!("{bad}\n float[] widths = [1,1,1,1]"));
    assert!(scene.objects.is_empty());
    assert!(missing(&scene).iter().any(|(_, s)| s.contains("5 points")));
}

#[test]
fn curves_can_change_width_and_visibility_without_moving() {
    let mut stage = open_text(
        "growing",
        &format!(
            r#"def BasisCurves "Wire" {{
    {LINE}
    float[] widths.timeSamples = {{ 0: [1,1,1,1], 1: [2,2,2,2] }}
    token visibility.timeSamples = {{ 0: "inherited", 2: "invisible" }}
    }}"#
        ),
    );
    for frame in [0, 1, 2, 0] {
        stage.show_frame(frame.into());
        let scene = stage.read().unwrap();
        if frame == 2 {
            assert!(scene.objects.is_empty());
        } else {
            let curves = scene.shapes[0].curves.as_ref().unwrap();
            assert_eq!(curves.radii, [0.5 * (1 + frame) as f32; 4]);
        }
    }
}

#[test]
fn a_straight_cubic_can_have_color_only_in_the_middle() {
    let scene = scene(
        r#"
        uniform token type = "cubic"
        uniform token basis = "bezier"
        int[] curveVertexCounts = [4]
        point3f[] points = [(0,0,0),(1,0,0),(2,0,0),(3,0,0)]
        float[] widths = [1] (interpolation = "constant")
        color3f[] primvars:displayColor = [(0,0,0),(1,0,0),(1,0,0),(0,0,0)] (interpolation = "vertex")
    "#,
    );
    let shape = curve(&scene);
    let Some(NamedValues::Three(Values::Points(values))) = shape.named("displayColor") else {
        panic!("missing colors")
    };
    let center = shape.points.iter().position(|p| p.x == 1.5).unwrap();
    assert_eq!(values[center], Vec3::X * 0.75);
}
