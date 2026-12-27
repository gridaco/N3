//! What a scene says about what it cannot show.

use n3_render::SceneError;

use super::live::Live;
use super::{follow_text, picture, say};

fn missing(live: &Live) -> Vec<(String, String)> {
    let missing = live.scene().missing.into_iter();
    missing
        .map(|missing| (missing.path, missing.what))
        .collect()
}

/// Each of these is one thing that nobody would miss otherwise.
#[test]
fn what_is_left_out_is_said() {
    let text = r#"
def DomeLight "Sky" (
    prepend apiSchemas = ["ShapingAPI"]
)
{
    asset inputs:texture:file = @FILE@
    float inputs:shaping:cone:angle = 30
    double3 xformOp:scale = (1, 2, 1)
    uniform token[] xformOpOrder = ["xformOp:scale"]
}
def RectLight "Window"
{
    asset inputs:texture:file = @FILE@
}
def PointInstancer "Shelf"
{
    rel prototypes = </Shelf/Ball>
    int[] protoIndices = [0, 0]
    point3f[] positions = [(0, 0, 0), (0, 5, 0)]
    float[] primvars:wear = [0.25] (
        interpolation = "vertex"
    )
    float[] primvars:dirt = [1, 2] (
        interpolation = "constant"
    )
    def Sphere "Ball" (
        prepend apiSchemas = ["MaterialBindingAPI"]
    )
    {
        rel material:binding = </Worn>
    }
}
def Material "Worn"
{
    token outputs:surface.connect = </Worn/Surface.outputs:surface>
    def Shader "Surface"
    {
        uniform token info:id = "UsdPreviewSurface"
        color3f inputs:diffuseColor.connect = </Worn/Picture.outputs:rgb>
        float inputs:roughness.connect = </Worn/Wear.outputs:result>
        float inputs:metallic.connect = </Worn/Dirt.outputs:result>
        token outputs:surface
    }
    def Shader "Picture"
    {
        uniform token info:id = "UsdUVTexture"
        asset inputs:file = @FILE@
        token inputs:sourceColorSpace = "crayons"
        float3 outputs:rgb
    }
    def Shader "Wear"
    {
        uniform token info:id = "UsdPrimvarReader_float"
        string inputs:varname = "wear"
        float outputs:result
    }
    def Shader "Dirt"
    {
        uniform token info:id = "UsdPrimvarReader_float"
        string inputs:varname = "dirt"
        float outputs:result
    }
}
"#;
    let file = picture("tiles.png");
    let live = follow_text("messages", &text.replace("FILE", &file));
    let expected = [
        (
            "/Shelf",
            "It has 1 values called `wear`, but needs 2. They are not used.",
        ),
        (
            "/Shelf",
            "It has 2 values called `dirt`, but needs 1. They are not used.",
        ),
        (
            "/Shelf[0]",
            "It has 2 values called `dirt`, but needs 1. They are not used.",
        ),
        (
            "/Sky",
            "It is narrowed to a cone or focused, which is not shown.",
        ),
        (
            "/Sky",
            "It is stretched or skewed. Its picture is only turned.",
        ),
        (
            "/Window",
            "It shines with a picture. It has one color instead.",
        ),
        (
            "/Worn",
            "Its picture FILE: Its color space `crayons` is unknown. The colors are used as linear Rec. 709.",
        ),
    ];
    let expected = expected.map(|(path, what)| (path.to_owned(), what.replace("FILE", &file)));
    assert_eq!(missing(&live), expected);
}

/// One wrong index or number, and nobody can trust the others.
#[test]
fn values_that_nobody_can_use_are_named() {
    let normals = "normal3f[] primvars:normals = [(0, 0, 1), (0, 1, 0)]";
    let colors = "color3f[] primvars:displayColor = [(1, 0, 0), (0, 1, 0)]";
    for (values, name, smoothing, right) in [
        (
            normals,
            "normals:indices = [0, 1, 0, 2]",
            "none",
            "Its normals",
        ),
        (
            normals,
            "normals:indices = [0, 1, -1, 0]",
            "none",
            "Its normals",
        ),
        (
            colors,
            "displayColor:indices = [0, 1, 0, 2]",
            "none",
            "Its colors",
        ),
        (
            colors,
            "displayColor:indices = [0, -1, 0, 1]",
            "catmullClark",
            "Its colors",
        ),
    ] {
        let live = square(
            smoothing,
            &format!("{values} (\ninterpolation = \"vertex\"\n)\nint[] primvars:{name}"),
        );
        let right = format!("{right} are not used: Some of their indices mean nothing.");
        assert_eq!(missing(&live), [("/Square".to_owned(), right)], "{name}");
    }
    let live = square(
        "none",
        "normal3f[] normals = [(0, 0, 1), (0, 0, nan), (0, 0, 1), (0, 0, 1)]",
    );
    let right = "Some of its normals are not numbers. They are not used.".to_owned();
    assert_eq!(missing(&live), [("/Square".to_owned(), right)]);
}

fn square(smoothing: &str, more: &str) -> Live {
    follow_text(
        "square",
        &format!(
            r#"
def Mesh "Square"
{{
    uniform token subdivisionScheme = "{smoothing}"
    int[] faceVertexCounts = [4]
    int[] faceVertexIndices = [0, 1, 2, 3]
    point3f[] points = [(0, 0, 0), (1, 0, 0), (1, 1, 0), (0, 1, 0)]
    {more}
}}
"#
        ),
    )
}

/// What the renderer shows instead is said for as long as it does so.
#[test]
fn what_the_renderer_refuses_is_said() {
    let mut live = follow_text(
        "refused",
        r#"
def Sphere "Ball" (
    prepend apiSchemas = ["MaterialBindingAPI"]
)
{
    rel material:binding = </Worn>
}
def Material "Worn"
{
    token outputs:surface.connect = </Worn/Surface.outputs:surface>
    def Shader "Surface"
    {
        uniform token info:id = "UsdPreviewSurface"
        token outputs:surface
    }
    def Shader "Wear"
    {
        uniform token info:id = "UsdPrimvarReader_float"
        string inputs:varname = "wear"
        float outputs:result
    }
}
"#,
    );
    live.target.refuses = Some(|look| {
        if !look.steps.is_empty() {
            Some(SceneError::NetworkTooLarge)
        } else if look.settings.specular_ior > 2.0 {
            Some(SceneError::Flattened)
        } else {
            None
        }
    });
    let is_worn = "float inputs:roughness.connect = </Worn/Wear.outputs:result>";
    let too_long = format!(
        "The renderer refuses it: {}. What changes along its surface is left out.",
        SceneError::NetworkTooLarge
    );
    let all_wrong = format!(
        "The renderer refuses it: {}. It is shown as light gray plastic.",
        SceneError::Flattened
    );
    for (inputs, expected) in [
        (is_worn.to_owned(), Some(&too_long)),
        (format!("{is_worn}\nfloat inputs:ior = 3"), Some(&all_wrong)),
        (is_worn.to_owned(), Some(&too_long)),
        ("float inputs:roughness = 0.5".to_owned(), None),
    ] {
        say(&mut live, "/Worn/Surface", &inputs);
        live.follow().unwrap();
        let expected = expected.map(|what| ("/Worn".to_owned(), what.clone()));
        assert_eq!(missing(&live), Vec::from_iter(expected), "{inputs}");
    }
}
