//! Long rows of changes that nobody planned. The same rows every time.

use std::ops::Range;

use glam::{DAffine3, DMat3, DVec3};

use super::edits::{Edits, KIND};
use super::live::{Live, compare};
use super::{GRAPHS, MATERIALS, MOVING, repository, scene_of_the_proof};
use crate::stage::{Error, Placed, Stage};
use crate::target::Plain;
use crate::testing::{Random, SKELETONS};

macro_rules! picture {
    ($input:literal, $name:literal) => {
        concat!(
            "asset inputs:",
            $input,
            " = @",
            env!("CARGO_MANIFEST_DIR"),
            "/../../fixtures/usd/museum/materials/textures/textures/parts/textures/",
            $name,
            "@"
        )
    };
}

/// A topic, and what could be said about it.
type Idea = (&'static str, &'static [&'static str]);

const ANYTHING: &[Idea] = &[
    ("active", &["active = false", "active = true"]),
    (
        "instanceable",
        &["instanceable = true", "instanceable = false"],
    ),
    (
        "apiSchemas",
        &["prepend apiSchemas = [\"MaterialBindingAPI\"]"],
    ),
    (
        "visibility",
        &[
            "token visibility = \"invisible\"",
            "token visibility = \"inherited\"",
        ],
    ),
    (
        "purpose",
        &[
            "uniform token purpose = \"guide\"",
            "uniform token purpose = \"render\"",
        ],
    ),
    (
        "material",
        &[
            "rel material:binding = </Paint>",
            "rel material:binding = </Nowhere>",
        ],
    ),
    (
        "color",
        &[
            "color3f[] primvars:displayColor = [(1, 0, 0)]",
            "color3f[] primvars:displayColor = [(0, 1, 0)]",
            "color3f[] primvars:displayColor = [(1, 0, 0), (0, 1, 0), (0, 0, 1)] (\ninterpolation = \"vertex\"\n)",
            "color3f[] primvars:displayColor = None",
        ],
    ),
    (
        "transform",
        &[
            // Elsewhere, turned and stretched, mirrored, as small as a point, flat, and nowhere.
            "matrix4d xformOp:transform:edit = ((1, 0, 0, 0), (0, 1, 0, 0), (0, 0, 1, 0), (1, 2, 3, 1))\nuniform token[] xformOpOrder = [\"xformOp:transform:edit\"]",
            "matrix4d xformOp:transform:edit = ((0, 2, 0, 0), (-1, 0, 0, 0), (0, 0, 3, 0), (0, 0, 1, 1))\nuniform token[] xformOpOrder = [\"xformOp:transform:edit\"]",
            "matrix4d xformOp:transform:edit = ((-1, 0, 0, 0), (0, 1, 0, 0), (0, 0, 1, 0), (0, 0, 0, 1))\nuniform token[] xformOpOrder = [\"xformOp:transform:edit\"]",
            "matrix4d xformOp:transform:edit = ((0, 0, 0, 0), (0, 0, 0, 0), (0, 0, 0, 0), (0, 0, 0, 1))\nuniform token[] xformOpOrder = [\"xformOp:transform:edit\"]",
            "matrix4d xformOp:transform:edit = ((1, 0, 0, 0), (0, 0, 0, 0), (0, 0, 1, 0), (0, 0, 0, 1))\nuniform token[] xformOpOrder = [\"xformOp:transform:edit\"]",
            "matrix4d xformOp:transform:edit = ((nan, 0, 0, 0), (0, 1, 0, 0), (0, 0, 1, 0), (0, 0, 0, 1))\nuniform token[] xformOpOrder = [\"xformOp:transform:edit\"]",
            "uniform token[] xformOpOrder = [\"!resetXformStack!\"]",
        ],
    ),
    (
        KIND,
        &[
            "def Xform",
            "def Cube",
            "def Sphere",
            "def Mesh",
            "def Points",
            "def RectLight",
            "def DomeLight",
            "def SphereLight",
            "def DiskLight",
            "def CylinderLight",
            "def DistantLight",
            "def Camera",
            "def PointInstancer",
            "def Material",
        ],
    ),
];

const MESH: &[Idea] = &[
    (
        "points",
        &[
            "point3f[] points = [(0, 0, 0), (1, 0, 0), (0, 2, 0)]",
            "point3f[] points = [(0, 0, 0), (1, 0, 0), (0, 2, 0), (0, 0, 5)]",
            "point3f[] points = []",
            "point3f[] points.timeSamples = { 1: [(0, 0, 0), (1, 0, 0), (0, 2, 0)], 7: [(0, 0, 9), (1, 0, 0), (0, 2, 0)] }",
        ],
    ),
    (
        "speed",
        &[
            "vector3f[] velocities.timeSamples = { 1: [(0, 0, 9), (0, 0, 0), (0, 0, 0)], 7: [(0, 9, 0), (0, 0, 0), (0, 0, 0)] }",
            "vector3f[] velocities.timeSamples = { 1: [(9, 0, 0), (0, 0, 0), (0, 0, 0)], 7: [(0, 9, 0), (0, 0, 0), (0, 0, 0)] }",
            "vector3f[] velocities = [(0, 0, 9)]",
        ],
    ),
    (
        "faces",
        &[
            "int[] faceVertexCounts = [3]\nint[] faceVertexIndices = [0, 1, 2]",
            "int[] faceVertexCounts = [3]\nint[] faceVertexIndices = [2, 1, 9]",
            "int[] faceVertexCounts = [3, 3]\nint[] faceVertexIndices = [0, 1, 2, 2, 1, 0]",
        ],
    ),
    ("side", &["uniform token orientation = \"leftHanded\""]),
    (
        "smoothing",
        &[
            "uniform token subdivisionScheme = \"none\"",
            "uniform token subdivisionScheme = \"catmullClark\"",
            "uniform token subdivisionScheme = \"loop\"",
        ],
    ),
    (
        "creases",
        &[
            "int[] creaseIndices = [0, 1, 2]\nint[] creaseLengths = [3]\nfloat[] creaseSharpnesses = [10]",
            "int[] creaseIndices = [0, 1, 2]\nint[] creaseLengths = [3]\nfloat[] creaseSharpnesses = [2]",
            "int[] creaseIndices = [0, 1, 2]\nint[] creaseLengths = [9]\nfloat[] creaseSharpnesses = [2]",
        ],
    ),
    (
        "normals",
        &[
            "normal3f[] normals = [(0, 0, 1)] (\ninterpolation = \"constant\"\n)",
            "normal3f[] normals = [(0, 0, 1), (0, 1, 0), (1, 0, 0)] (\ninterpolation = \"vertex\"\n)",
        ],
    ),
];

const SOLID: &[Idea] = &[
    (
        "radius",
        &[
            "double radius = 1",
            "double radius = 0.5",
            "double radius = 0",
        ],
    ),
    (
        "size",
        &["double size = 2", "double size = 0.5", "double size = 0"],
    ),
    ("height", &["double height = 2", "double height = 0.5"]),
    (
        "axis",
        &["uniform token axis = \"X\"", "uniform token axis = \"Z\""],
    ),
];

/// No two copies are in one plane, where it would be chance which of them is seen.
const INSTANCER: &[Idea] = &[
    (
        "protoIndices",
        &[
            "int[] protoIndices = [0]",
            "int[] protoIndices = [0, 0, 0, 0]",
            "int[] protoIndices = [1, 0, 0, 1, 0]",
            "int[] protoIndices = [0, 1, 0, 1, 0]",
        ],
    ),
    (
        "positions",
        &[
            "point3f[] positions = [(0, 0, 0.1), (1, 0, 0.2), (2, 0, 0.3), (3, 0, 0.4), (4, 0, 0.5)]",
            "point3f[] positions = [(0, 0, 0.1), (1, 0, 9), (2, 0, 0.3), (3, 0, 0.4), (4, 0, 0.5)]",
            "point3f[] positions = [(0, 0, 0.1), (1, 0, 0.2), (2, 0, 0.3)]",
            "point3f[] positions = []",
            "point3f[] positions.timeSamples = { 1: [(0, 0, 0), (1, 0, 0), (2, 0, 0)], 7: [(0, 0, 0), (1, 0, 5), (2, 0, 0)] }",
        ],
    ),
    (
        "speed",
        &[
            "vector3f[] velocities.timeSamples = { 1: [(0, 0, 9), (0, 0, 0), (0, 9, 0)], 7: [(0, 0, 0), (0, 0, 0), (0, 9, 0)] }",
            "vector3f[] velocities.timeSamples = { 1: [(9, 0, 0), (0, 0, 0), (0, 9, 0)], 7: [(0, 0, 0), (0, 0, 0), (0, 9, 0)] }",
            "vector3f[] velocities = []",
        ],
    ),
    (
        "scales",
        &[
            "float3[] scales = [(1, 1, 1), (2, 1, 1), (0, 0, 0), (1, 1, 0), (-1, 1, 1)]",
            "float3[] scales = [(1, 1, 1), (2, 1, 1), (1, 1, 1), (1, 1, 1), (-1, 1, 1)]",
            "float3[] scales = []",
        ],
    ),
    (
        "orientations",
        &[
            "quath[] orientations = [(1, 0, 0, 0), (0, 1, 0, 0), (1, 0, 0, 0), (0, 0, 1, 0), (1, 0, 0, 0)]",
            "quath[] orientations = [(1, 0, 0, 0), (0, 1, 0, 0), (1, 0, 0, 0), (0, 0, 0, 1), (1, 0, 0, 0)]",
            "quath[] orientations = [(1, 0, 0, 0)]",
        ],
    ),
    (
        "orientationsf",
        &[
            "quatf[] orientationsf = [(1, 0, 0, 0), (0, 1, 0, 0), (1, 0, 0, 0), (0, 0, 1, 0), (1, 0, 0, 0)]",
        ],
    ),
    (
        "invisibleIds",
        &[
            "int64[] invisibleIds = [0]",
            "int64[] invisibleIds = [1, 3]",
            "int64[] invisibleIds = []",
        ],
    ),
    (
        "inactiveIds",
        &[
            "inactiveIds = [0, 2]",
            "inactiveIds = [1, 3, 4]",
            "inactiveIds = []",
        ],
    ),
    (
        "ids",
        &[
            "int64[] ids = [4, 3, 2, 1, 0]",
            "int64[] ids = [1, 0, 3, 2, 5]",
        ],
    ),
    (
        "color",
        &[
            "color3f[] primvars:displayColor = [(1, 0, 0), (0, 1, 0), (0, 0, 1), (1, 1, 0), (0, 1, 1)] (\ninterpolation = \"vertex\"\n)",
            "color3f[] primvars:displayColor = [(1, 0, 0), (1, 1, 1), (0, 0, 1), (1, 1, 0), (0, 1, 1)] (\ninterpolation = \"vertex\"\n)",
            "color3f[] primvars:displayColor = [(1, 0, 0), (1, 1, 1), (0, 0, 1)] (\ninterpolation = \"vertex\"\n)",
            "color3f[] primvars:displayColor = [(0, 0, 1)]",
        ],
    ),
    (
        "dirt",
        &[
            "color3f[] primvars:dirt = [(1, 0, 0), (0, 1, 0), (0, 0, 1), (1, 1, 0), (0, 1, 1)] (\ninterpolation = \"vertex\"\n)",
            "color3f[] primvars:dirt = [(1, 0, 0), (0, 1, 0)] (\ninterpolation = \"vertex\"\n)",
            "color3f[] primvars:dirt = [(0, 0.5, 1)]",
        ],
    ),
    (
        "uv",
        &[
            "texCoord2f[] primvars:uv = [(0, 0), (1, 0), (1, 1), (0, 1), (0.5, 0.5)] (\ninterpolation = \"vertex\"\n)",
            "float[] primvars:uv = [0.25]",
        ],
    ),
];

const LIGHT: &[Idea] = &[
    (
        "intensity",
        &["float inputs:intensity = 3", "float inputs:intensity = 0"],
    ),
    (
        "light color",
        &[
            "color3f inputs:color = (1, 0.5, 0)",
            "color3f inputs:color = (0, 0, 0)",
        ],
    ),
    (
        "temperature",
        &["bool inputs:enableColorTemperature = 1\nfloat inputs:colorTemperature = 3000"],
    ),
    (
        "width",
        &["float inputs:width = 2", "float inputs:width = 0"],
    ),
    (
        "light radius",
        &["float inputs:radius = 2", "float inputs:radius = 0"],
    ),
    (
        "angle",
        &["float inputs:angle = 30", "float inputs:angle = nan"],
    ),
    ("normalize", &["bool inputs:normalize = 1"]),
    (
        "cone",
        &[
            "float inputs:shaping:cone:angle = 30",
            "float inputs:shaping:cone:angle = 30\nfloat inputs:shaping:cone:softness = 0.5",
        ],
    ),
    (
        "focus",
        &["float inputs:shaping:focus = 2\ncolor3f inputs:shaping:focusTint = (1, 0, 0)"],
    ),
    (
        "texture",
        &[
            "asset inputs:texture:file = @sky.exr@",
            "asset inputs:texture:file = @@",
            picture!("texture:file", "tiles.png"),
            picture!("texture:file", "fmt_8bit.png"),
            concat!(
                picture!("texture:file", "tiles.png"),
                " (\ncolorSpace = \"raw\"\n)"
            ),
        ],
    ),
    (
        "layout",
        &[
            "token inputs:texture:format = \"mirroredBall\"",
            "token inputs:texture:format = \"latlong\"",
        ],
    ),
    (
        "pole",
        &[
            "uniform token poleAxis = \"Y\"",
            "uniform token poleAxis = \"Z\"",
        ],
    ),
    (
        "links",
        &[
            "rel collection:lightLink:excludes = </World>",
            "rel collection:shadowLink:excludes = </World>",
        ],
    ),
];

const CAMERA: &[Idea] = &[
    (
        "focalLength",
        &[
            "float focalLength = 20",
            "float focalLength = 35",
            "float focalLength = 0",
        ],
    ),
    ("fStop", &["float fStop = 2.8", "float fStop = 0"]),
    ("projection", &["token projection = \"orthographic\""]),
];

const BINDING: &[Idea] = &[
    (
        "material",
        &[
            "rel material:binding = </Looks/Paint>",
            "rel material:binding = </Looks/Cloth>",
            "rel material:binding = </Looks/Stone>",
            "rel material:binding = </Looks/Colored>",
            "rel material:binding = </Nowhere>",
            "rel material:binding = None",
        ],
    ),
    (
        "best material",
        &[
            "rel material:binding:full = </Looks/Stone>",
            "rel material:binding:full = None",
        ],
    ),
];

/// Some faces of a mesh.
const PART: &[Idea] = &[
    (
        "indices",
        &[
            "int[] indices = [0]",
            "int[] indices = [1]",
            "int[] indices = [0, 1]",
            "int[] indices = [2, 0]",
            "int[] indices = []",
            "int[] indices = [9, -1]",
        ],
    ),
    (
        "elements",
        &[
            "uniform token elementType = \"face\"",
            "uniform token elementType = \"point\"",
        ],
    ),
    (KIND, &["def GeomSubset", "def Xform", "over"]),
];

/// Values that materials ask for.
const VALUES: &[Idea] = &[
    (
        "st",
        &[
            "texCoord2f[] primvars:st = [(0.5, 0.5)] (\ninterpolation = \"constant\"\n)",
            "texCoord2f[] primvars:st = [(0, 0), (1, 0), (1, 1), (0, 1)] (\ninterpolation = \"vertex\"\n)",
            "float2[] primvars:st = [(0, 0), (1, 0), (2, 1), (0, 1), (3, 1), (3, 0), (1, 1)] (\ninterpolation = \"vertex\"\n)",
            "texCoord2f[] primvars:st = [(0, nan)] (\ninterpolation = \"constant\"\n)",
            "float[] primvars:st = [1] (\ninterpolation = \"constant\"\n)",
            "string[] primvars:st = [\"no number\"]",
            "texCoord2f[] primvars:st = None",
        ],
    ),
    (
        "uv",
        &[
            "texCoord2f[] primvars:uv = [(0, 0), (1, 0), (1, 1)] (\nelementSize = 1\ninterpolation = \"uniform\"\n)",
        ],
    ),
    (
        "dirt",
        &[
            "color3f[] primvars:dirt = [(1, 0, 0)]",
            "color3f[] primvars:dirt = [(1, 0, 0), (0, 1, 0), (0, 0, 1)] (\ninterpolation = \"uniform\"\n)",
            "color3f[] primvars:dirt = [(1, 0, 0), (0, 1, 0)] (\ninterpolation = \"uniform\"\n)",
            "float[] primvars:dirt = [0.5]",
        ],
    ),
];

/// Connections stay within their material. USD demands that, and OpenUSD does not follow
/// changes in what is outside.
const LINKS: &[Idea] = &[
    (
        "color of the material",
        &[
            "color3f inputs:diffuseColor.connect = None",
            "color3f inputs:diffuseColor.connect = </Looks/Cloth/Pattern.outputs:rgb>",
            "color3f inputs:diffuseColor.connect = </Looks/Cloth/Pattern.outputs:nothing>",
            "color3f inputs:diffuseColor.connect = </Looks/Cloth/Nowhere.outputs:rgb>",
        ],
    ),
    (
        "bumps",
        &[
            "normal3f inputs:normal.connect = None",
            "normal3f inputs:normal.connect = </Looks/Cloth/Pattern.outputs:rgb>",
        ],
    ),
    (
        "roughness",
        &["float inputs:roughness.connect = </Looks/Cloth/Pattern.outputs:g>"],
    ),
    (
        "opacity",
        &["float inputs:opacity.connect = </Looks/Cloth/Pattern.outputs:r>"],
    ),
];

const PREVIEW: &[Idea] = &[
    (
        "color of the material",
        &[
            "color3f inputs:diffuseColor = (0.2, 0.4, 0.6)",
            "color3f inputs:diffuseColor = (0.2, nan, 0.6)",
        ],
    ),
    (
        "roughness",
        &["float inputs:roughness = 0", "float inputs:roughness = 0.3"],
    ),
    (
        "opacity",
        &[
            "float inputs:opacity = 0.5",
            "float inputs:opacity = 0.5\nfloat inputs:opacityThreshold = 0.6",
        ],
    ),
    ("glow", &["color3f inputs:emissiveColor = (3, 2, 1)"]),
    (
        "shine",
        &[
            "int inputs:useSpecularWorkflow = 1\ncolor3f inputs:specularColor = (0.2, 0.1, 0)",
            "float inputs:metallic = 1",
            "float inputs:clearcoat = 0.5",
        ],
    ),
    ("ior", &["float inputs:ior = 1.8", "float inputs:ior = inf"]),
    (
        "id",
        &[
            "uniform token info:id = \"UsdPreviewSurface\"",
            "uniform token info:id = \"MyOwnSurface\"",
            "uniform token info:id = \"ND_surface_unlit\"\ncolor3f inputs:emission_color = (0, 1, 0)",
        ],
    ),
];

const PLACES: &[Idea] = &[(
    "name of the places",
    &[
        "string inputs:varname = \"uv\"",
        "string inputs:varname = \"displayColor\"",
        "string inputs:varname = \"nothing\"",
        "token inputs:varname = \"st\"",
    ],
)];

const PICTURE: &[Idea] = &[
    (
        "file",
        &[
            picture!("file", "tiles.png"),
            picture!("file", "fmt_8bit.png"),
            picture!("file", "leaf_rgba.png"),
            picture!("file", "tile_normal.png"),
            picture!("file", "udim.<UDIM>.png"),
            picture!("file", "nowhere.png"),
            "asset inputs:file = @@",
        ],
    ),
    (
        "meaning",
        &[
            "token inputs:sourceColorSpace = \"raw\"",
            "token inputs:sourceColorSpace = \"sRGB\"",
            "token inputs:sourceColorSpace = \"auto\"",
        ],
    ),
    (
        "wrap",
        &[
            "token inputs:wrapS = \"black\"",
            "token inputs:wrapS = \"clamp\"\ntoken inputs:wrapT = \"mirror\"",
        ],
    ),
    (
        "scale",
        &[
            "float4 inputs:scale = (0.5, 0.5, 0.5, 1)",
            "float4 inputs:bias = (0.1, 0, 0, 0)",
        ],
    ),
    ("fallback", &["float4 inputs:fallback = (1, 0, 1, 1)"]),
];

const OPEN_PBR: &[Idea] = &[
    (
        "base",
        &[
            "color3f inputs:base_color = (0.1, 0.7, 0.2)\ncolor3f inputs:base_color.connect = None",
            "color3f inputs:base_color.connect = </Looks/Stone/Dirt.outputs:out>",
            "color3f inputs:base_color.connect = </Looks/Stone/Surface.outputs:out>",
        ],
    ),
    (
        "weights",
        &[
            "float inputs:base_metalness = 1",
            "float inputs:coat_weight = 0.7",
            "float inputs:transmission_weight = 1",
            "float inputs:geometry_opacity = 0.3",
        ],
    ),
    (
        "id",
        &[
            "uniform token info:id = \"ND_standard_surface_surfaceshader\"",
            "uniform token info:id = \"ND_surface_unlit\"",
            "uniform token info:id = \"ND_nonsense\"",
        ],
    ),
];

const NAMED_VALUE: &[Idea] = &[
    (
        "name of the value",
        &[
            "string inputs:geomprop = \"displayColor\"",
            "string inputs:geomprop = \"st\"",
            "string inputs:geomprop = \"nothing\"",
            "string inputs:geomprop = \"\"",
        ],
    ),
    (
        "without the value",
        &["color3f inputs:default = (0.9, 0.9, 0.1)"],
    ),
    (
        "id",
        &[
            "uniform token info:id = \"ND_geompropvalue_vector2\"",
            "uniform token info:id = \"ND_constant_color3\"\ncolor3f inputs:value = (0, 1, 1)",
        ],
    ),
];

/// No link leads out of the material that it is in. USD does not allow that, and OpenUSD does not
/// notice when something changes there.
const MATERIAL: &[Idea] = &[
    ("surface", &["token outputs:surface.connect = None"]),
    (
        "other surface",
        &["token outputs:mtlx:surface.connect = None"],
    ),
    (
        "displacement",
        &[
            "token outputs:displacement.connect = <Surface.outputs:displacement>",
            "token outputs:mtlx:displacement.connect = <Surface.outputs:displacement>",
        ],
    ),
    (KIND, &["def Material", "def Xform", "over"]),
    ("active", &["active = false"]),
];

/// The same surface for other renderers.
const CLOTH: &[Idea] = &[(
    "other surface",
    &[
        "token outputs:mtlx:surface.connect = </Looks/Cloth/Surface.outputs:surface>",
        "token outputs:mtlx:surface.connect = </Looks/Cloth/Pattern.outputs:rgb>",
        "token outputs:surface.connect = None\ntoken outputs:ri:surface.connect = </Looks/Cloth/Surface.outputs:surface>",
    ],
)];

/// A graph with a graph in it, and a node that the file does not have.
const GRAPH: &[Idea] = &[
    (
        "color",
        &[
            "color3f inputs:color = (0, 0.5, 1)\ncolor3f inputs:color.connect = None",
            "color3f inputs:color = (1, 0, 0.5) (\ncolorSpace = \"srgb_rec709_scene\"\n)\ncolor3f inputs:color.connect = None",
        ],
    ),
    (
        "way out",
        &[
            "color3f outputs:out.connect = <Inner.outputs:out>",
            "color3f outputs:out.connect = <New.outputs:out>",
            "color3f outputs:out.connect = <Times.outputs:nothing>",
            "color3f outputs:out.connect = None",
        ],
    ),
];

const TIMES: &[Idea] = &[
    (
        "in1",
        &[
            "color3f inputs:in1.connect = <../Inner.outputs:out>",
            "color3f inputs:in1.connect = <../New.outputs:out>",
            "color3f inputs:in1 = (0.25, 1, 0.5)\ncolor3f inputs:in1.connect = None",
        ],
    ),
    (
        "in2",
        &[
            "color3f inputs:in2.connect = <../New.outputs:out>",
            "color3f inputs:in2.connect = <../Nowhere.outputs:out>",
            "color3f inputs:in2 = (1, 0, 1)",
        ],
    ),
    (
        "id",
        &[
            "uniform token info:id = \"ND_add_color3\"",
            "uniform token info:id = \"ND_subtract_color3\"",
        ],
    ),
    ("active", &["active = false"]),
];

const COLOR: &[Idea] = &[
    (
        "value",
        &[
            "color3f inputs:value = (0, 0.5, 1)",
            "color3f inputs:value = (1, 0.5, 0)",
            "color3f inputs:value = (1, 0.5, 0) (\ncolorSpace = \"srgb_rec709_scene\"\n)",
            "color3f inputs:value.timeSamples = { 1: (0, 0, 0), 7: (1, 1, 1) }",
        ],
    ),
    (
        "id",
        &[
            "uniform token info:id = \"ND_constant_color3\"\ncolor3f outputs:out",
            "uniform token info:id = \"ND_nonsense\"",
        ],
    ),
    (KIND, &["def Shader", "def NodeGraph", "def Xform", "over"]),
    ("active", &["active = false", "active = true"]),
];

const ANIMATED_PART: &[Idea] = &[(
    "indices",
    &[
        "int[] indices.timeSamples = { 1: [0], 7: [1] }",
        "int[] indices.timeSamples = { 2: [], 10: [1, 0] }",
        "int[] indices = [1]",
    ],
)];

/// What counts for everything below.
const COLOR_SPACE: &[Idea] = &[(
    "color space",
    &[
        "uniform token colorSpace:name = \"lin_ap1_scene\"",
        "uniform token colorSpace:name = \"srgb_rec709_scene\"",
        "uniform token colorSpace:name = \"raw\"",
        "uniform token colorSpace:name = None",
    ],
)];

/// A skeleton, or something with bones: which motion it has, and how it stands without one.
const BONES: &[Idea] = &[
    (
        "motion",
        &[
            "rel skel:animationSource = </Arm/Bones/Bend>",
            "rel skel:animationSource = </Slow>",
            "rel skel:animationSource = </Nowhere>",
            "rel skel:animationSource = None",
        ],
    ),
    (
        "rest",
        &[
            "uniform matrix4d[] restTransforms = [((1, 0, 0, 0), (0, 1, 0, 0), (0, 0, 1, 0), (0, 0, 0, 1)), ((0, 1, 0, 0), (-1, 0, 0, 0), (0, 0, 1, 0), (1, 0, 0, 1))]",
            "uniform matrix4d[] restTransforms = [((1, 0, 0, 0), (0, 1, 0, 0), (0, 0, 1, 0), (0, 0, 0, 1))]",
        ],
    ),
    (
        "bind",
        &[
            "uniform matrix4d[] bindTransforms = [((1, 0, 0, 0), (0, 1, 0, 0), (0, 0, 1, 0), (0, 0, 0, 1)), ((1, 0, 0, 0), (0, 1, 0, 0), (0, 0, 1, 0), (2, 0, 0, 1))]",
        ],
    ),
];

const MOTION: &[Idea] = &[
    (
        "rotations",
        &[
            "quatf[] rotations = [(1, 0, 0, 0), (0, 0, 0, 1)]",
            "quatf[] rotations.timeSamples = { 1: [(1, 0, 0, 0), (0, 0, 0, 1)], 7: [(0, 1, 0, 0), (1, 0, 0, 0)] }",
        ],
    ),
    (
        "translations",
        &[
            "float3[] translations = [(0, 0, 0), (3, 0, 0)]",
            "float3[] translations.timeSamples = { 1: [(0, 0, 0), (1, 0, 0)], 7: [(0, 5, 0), (1, 0, 0)] }",
        ],
    ),
    (
        "weights",
        &[
            "float[] blendShapeWeights = [0.5]",
            "float[] blendShapeWeights.timeSamples = { 1: [1], 7: [0] }",
        ],
    ),
];

/// A mesh that hangs on bones.
const SKIN: &[Idea] = &[
    (
        "skeleton",
        &[
            "rel skel:skeleton = </Arm/Bones>",
            "rel skel:skeleton = </Face/Bones>",
            "rel skel:skeleton = </Nowhere>",
            "rel skel:skeleton = None",
        ],
    ),
    (
        "own list",
        &[
            "uniform token[] skel:joints = [\"Upper/Lower\", \"Upper\"]",
            "uniform token[] skel:joints = [\"Upper\", \"Nothing\"]",
        ],
    ),
    (
        "held",
        &[
            "int[] primvars:skel:jointIndices:indices = [0, 0, 0, 0, 0, 0]",
            "int[] primvars:skel:jointIndices:indices = [0, 1, 0, 1, 0, 1]",
            "int[] primvars:skel:jointIndices:indices = [0, 1, 0, 1, 0, 99]",
            "int[] primvars:skel:jointIndices:indices = None",
        ],
    ),
    (
        "bent",
        &[
            "uniform token primvars:skel:skinningMethod = \"dualQuaternion\"",
            "uniform token primvars:skel:skinningMethod = None",
        ],
    ),
    (
        "names",
        &[
            "uniform token[] skel:blendShapes = [\"open\"]",
            "uniform token[] skel:blendShapes = [\"shut\"]",
        ],
    ),
    (
        "shapes",
        &[
            "rel skel:blendShapeTargets = </Face/Mouth/Open>",
            "rel skel:blendShapeTargets = None",
        ],
    ),
    (
        "strengths",
        &[
            "float[] primvars:skel:jointWeights = [0, 1, 0, 1, 0, 1, 1, 0, 1, 0, 1, 0]",
            "float[] primvars:skel:jointWeights = [1, 0]",
        ],
    ),
    (
        "hung",
        &[
            "matrix4d primvars:skel:geomBindTransform = ((1, 0, 0, 0), (0, 1, 0, 0), (0, 0, 1, 0), (0, 3, 0, 1))",
        ],
    ),
    (
        "normals",
        &[
            "normal3f[] normals = [(0, 0, 1), (0, 0, 1), (0, 0, 1), (0, 0, 1), (0, 0, 1), (0, 0, 1)]",
            "normal3f[] normals = None",
        ],
    ),
    (
        "other normals",
        &[
            "normal3f[] primvars:normals = [(0, 1, 0), (0, 0, 1)] (\ninterpolation = \"vertex\"\n)\nint[] primvars:normals:indices = [0, 1, 0, 1, 0, 1]",
            "int[] primvars:normals:indices = [1, 1, 1, 0, 0, 0]",
            "int[] primvars:normals:indices = [1, 1, 1, 0, 0, 2]",
            "int[] primvars:normals:indices = None",
            "normal3f[] primvars:normals = None",
        ],
    ),
    (
        "shape",
        &["point3f[] points = [(0, 0, 0), (1, 0, 0), (2, 0, 0), (0, 0, 1), (1, 0, 1), (2, 0, 9)]"],
    ),
];

const OFFSETS: &[Idea] = &[(
    "offsets",
    &[
        "uniform vector3f[] offsets = [(0, 0, 7)]",
        "uniform int[] pointIndices = [1]",
    ],
)];

const HIDDEN: &[Idea] = &[("visibility", &["token visibility = \"invisible\""])];

/// About the scene itself, which OpenUSD then reads again.
const ORDER: &[Idea] = &[(
    "order",
    &[
        "reorder rootPrims = [\"World\", \"Shared\", \"Looks\", \"Box\"]",
        "reorder rootPrims = [\"Shared\", \"Box\", \"Looks\", \"World\"]",
    ],
)];

const SETTINGS: &[Idea] = &[
    (
        "resolution",
        &[
            "uniform int2 resolution = (100, 100)",
            "uniform int2 resolution = (7, 9)",
        ],
    ),
    (
        "camera",
        &["rel camera = </Nowhere>", "rel camera = </World/Camera>"],
    ),
];

fn ideas(kind: &str) -> &'static [Idea] {
    match kind {
        "mesh" => MESH,
        "instancer" => INSTANCER,
        "camera" => CAMERA,
        "renderSettings" => SETTINGS,
        "geomSubset" => PART,
        "sphere" | "cube" | "cylinder" | "cone" | "capsule" | "plane" => SOLID,
        light if light.ends_with("Light") => LIGHT,
        _ => ANYTHING,
    }
}

fn place(random: &mut Random) -> DAffine3 {
    let mut number = || random.below(5) as f64 - 2.0;
    let turn = DMat3::from_rotation_z(number()) * DMat3::from_rotation_x(number());
    let size = DVec3::new(1.0, 0.5, number());
    DAffine3::from_mat3_translation(
        turn * DMat3::from_diagonal(size),
        DVec3::new(number(), number(), number()),
    )
}

/// A scene, and what else can be said about things in it. Some of these Hydra does not show,
/// because they are only there to be copied, or are parts of a material.
pub struct Start {
    pub open: fn() -> Stage,
    more: &'static [(&'static str, &'static [Idea])],
    /// How many of twenty changes are among these.
    share: usize,
}

/// Changes things in a scene, always in the same way for the same seed.
pub struct Changes {
    random: Random,
    /// Things in the scene, and what Hydra says they are.
    paths: Vec<(String, String)>,
    more: &'static [(&'static str, &'static [Idea])],
    share: usize,
    /// What is there can become something else.
    turns_into_others: bool,
    edits: Edits,
    /// What was put somewhere, and where it was before.
    placed: Vec<(String, Placed)>,
    /// The layer over the file.
    pub text: String,
}

impl Changes {
    pub fn new(start: &Start, seed: u64, turns_into_others: bool) -> Self {
        let mut following = (start.open)().follow::<Plain>();
        following.update(&mut Plain::default()).unwrap();
        let mut paths: Vec<_> = following
            .things
            .iter()
            .map(|(_, thing)| (thing.prim.source.clone(), thing.prim.kind.clone()))
            .filter(|(path, _)| path.len() > 1 && path.starts_with('/'))
            .collect();
        // Some things are new.
        for number in 0..3 {
            let (parent, _) = &paths[number * paths.len() / 3];
            paths.push((format!("{parent}/New{number}"), String::new()));
        }
        paths.sort();
        paths.dedup();
        Self {
            random: Random(seed),
            paths,
            more: start.more,
            share: start.share,
            turns_into_others,
            edits: Edits::default(),
            placed: Vec::new(),
            text: String::new(),
        }
    }

    /// Changes a few things at once.
    pub fn make(&mut self, stage: &mut Stage) {
        for _ in 0..=self.random.below(3) {
            self.change_something(stage);
        }
        self.text = self.edits.text();
        stage.overlay(&self.text);
    }

    fn change_something(&mut self, stage: &mut Stage) {
        let Self { random, .. } = self;
        let (path, kind) = random.one_of(&self.paths).clone();
        match random.below(20) {
            0..3 => stage.show_frame(*random.one_of(&[0.0, 1.0, 2.5, 7.0, 10.0, 24.0])),
            4 if let Some((path, placed)) = self.placed.pop() => {
                // It can be gone by now, or have become a part of something.
                let _ = stage.put_back(&path, &placed);
            }
            3 | 4 => {
                let before = stage.placed(&path);
                match stage.place(&path, place(random)) {
                    Ok(()) => self.placed.push((path, before)),
                    Err(Error::Place { .. }) => {}
                    Err(error) => panic!("{error}"),
                }
            }
            5..7 => self.edits.forget(&path),
            choice if choice < 7 + self.share => {
                let (path, ideas) = *random.one_of(self.more);
                self.say(path, ideas);
            }
            10..14 => self.say(&path, ideas(&kind)),
            _ => self.say(&path, ANYTHING),
        }
    }

    fn say(&mut self, path: &str, ideas: &[Idea]) {
        let (topic, statements) = *self.random.one_of(ideas);
        if topic != KIND || self.turns_into_others || path.contains("/New") {
            let what = *self.random.one_of(statements);
            self.edits.say(path, topic, what);
        }
    }
}

fn follow_a_row(start: &Start, seed: u64, turns_into_others: bool, steps: usize) {
    let mut live = Live::new((start.open)());
    let mut changes = Changes::new(start, seed, turns_into_others);
    // Another row, so that the changes are the same with and without failures.
    let mut failures = Random(!seed);
    for step in 1..=steps {
        let before = changes.text.clone();
        changes.make(&mut live.stage);
        let stop = |why: String| -> ! {
            panic!(
                "row {seed}, after change {step}: {why}\n--- before ---\n{before}\n--- now ---\n{}",
                changes.text
            )
        };
        if failures.below(10) == 0 {
            // Wherever this stops, the next update repairs everything.
            live.target.works_for = Some(failures.below(12));
            let _ = live.follow();
            live.target.works_for = None;
        }
        if let Err(error) = live.follow() {
            stop(error.to_string());
        }
        let followed = live.scene();
        let check = |what: &str, stage: &mut Stage| {
            let read = stage.read().map_err(|error| error.to_string());
            if let Err(difference) = read.and_then(|read| compare(&followed, &read)) {
                stop(format!("compared with {what}:\n{difference}"));
            }
        };
        check("the same stage", &mut live.stage);
        // OpenUSD itself loses copies when an instancer becomes something else and is an
        // instancer again later. A new stage has them.
        if !turns_into_others {
            check("a new stage", &mut live.stage.again());
        }
    }
}

fn run(start: &Start, seed: u64, steps: usize) {
    follow_a_row(start, seed, true, steps);
    follow_a_row(start, seed, false, steps);
}

pub const COPIES: Start = Start {
    open: || Stage::open(scene_of_the_proof("copies.usda")).unwrap(),
    more: &[
        ("/", ORDER),
        ("/Box", ANYTHING),
        ("/Box/Cube", ANYTHING),
        ("/Box/Cube", SOLID),
        ("/Box/Lid/Cube", SOLID),
        ("/Wall/Windows", INSTANCER),
        ("/World/Mixed", INSTANCER),
        ("/World/Outer", INSTANCER),
        ("/World/Outer/Tree", INSTANCER),
        ("/ShortList/Row", INSTANCER),
        (
            "/World/Elsewhere",
            &[(
                "prototypes",
                &[
                    "rel prototypes = [</World/Original>, </World/Outer/House>]",
                    "rel prototypes = [</World/Red>, </World/Painted>, </World/Original>]",
                    "rel prototypes = []",
                ],
            )],
        ),
        (
            "/World/Original",
            &[(
                "references",
                &[
                    "references = </Wall>",
                    "references = </Box>",
                    "references = </World/Outer>",
                ],
            )],
        ),
    ],
    share: 3,
};

const LIGHTS: Start = Start {
    open: || Stage::open(scene_of_the_proof("lights.usda")).unwrap(),
    more: &[
        ("/Lamp", ANYTHING),
        ("/Lamp/Light", LIGHT),
        ("/Lamp/Camera", CAMERA),
        ("/Points", INSTANCER),
        ("/Points/Dome", LIGHT),
        ("/OldDome", LIGHT),
        ("/SceneDome", LIGHT),
    ],
    share: 3,
};

const SHAPES: Start = Start {
    open: || Stage::open(scene_of_the_proof("shapes.usda")).unwrap(),
    more: &[],
    share: 0,
};

const EVERYTHING_MOVES: Start = Start {
    open: || Stage::open(MOVING).unwrap(),
    more: &[
        ("/Prop", ANYTHING),
        ("/Prop/Cube", SOLID),
        ("/World/Swarm", INSTANCER),
    ],
    share: 3,
};

const VARIANTS: Start = Start {
    open: || {
        let folder = "fixtures/usd/openusd/pxr/usdImaging/usdImagingGL/testenv";
        let file = "testUsdImagingGLPointInstancer/ni_pi_variant.usda";
        Stage::open(repository(&format!("{folder}/{file}"))).unwrap()
    },
    more: &[(
        "/Root",
        &[(
            "variants",
            &[
                "variants = {\nstring modelingVariant = \"ALL_VARIANTS\"\n}",
                "variants = {\nstring modelingVariant = \"VAR_S\"\n}",
                "variants = {\nstring modelingVariant = \"VAR_L\"\n}",
            ],
        )],
    )],
    share: 3,
};

pub const ROOM: Start = Start {
    open: || Stage::open(repository("fixtures/usd/n3/room.usda")).unwrap(),
    more: &[("/Shared/Box", ANYTHING), ("/Shared/Box/Mesh", MESH)],
    share: 3,
};

/// Everything has a material, and all of them change.
pub const LOOKS: Start = Start {
    open: || Stage::open(MATERIALS).unwrap(),
    more: &[
        ("/", ORDER),
        ("/Sky", LIGHT),
        ("/Looks/Paint", MATERIAL),
        ("/Looks/Paint/Surface", PREVIEW),
        ("/Looks/Cloth", MATERIAL),
        ("/Looks/Cloth", CLOTH),
        ("/Looks/Cloth/Surface", PREVIEW),
        ("/Looks/Cloth/Surface", LINKS),
        ("/Looks/Cloth/Places", PLACES),
        ("/Looks/Cloth/Pattern", PICTURE),
        ("/Looks/Cloth/Bumps", PICTURE),
        ("/Looks/Stone", MATERIAL),
        ("/Looks/Stone/Surface", OPEN_PBR),
        ("/Looks/Stone/Dirt", NAMED_VALUE),
        ("/Looks/Colored/Color", PLACES),
        ("/Room", BINDING),
        ("/Room", VALUES),
        ("/Room/Table", BINDING),
        ("/Room/Table", VALUES),
        ("/Room/Table", MESH),
        ("/Room/Table/Left", BINDING),
        ("/Room/Table/Left", PART),
        ("/Room/Table/Right", BINDING),
        ("/Room/Table/Right", PART),
        ("/Room/Table/Center", BINDING),
        ("/Room/Table/Center", PART),
        ("/Room/Box", BINDING),
        ("/Room/Ball", BINDING),
        ("/Room/Ball", VALUES),
        ("/Room/Napkins", INSTANCER),
        ("/Room/Napkins/Square", BINDING),
        ("/Room/Napkins/Square", VALUES),
        ("/Room/Napkins/Bead", BINDING),
    ],
    share: 3,
};

const GRAPHS_AND_PARTS: Start = Start {
    open: || Stage::open(GRAPHS).unwrap(),
    more: &[
        ("/", ORDER),
        ("/World/Looks/Paint", GRAPH),
        ("/World/Looks/Paint", MATERIAL),
        ("/World/Looks/Paint/Outer", GRAPH),
        ("/World/Looks/Paint/Outer/Times", TIMES),
        ("/World/Looks/Paint/Outer/New", COLOR),
        ("/World/Looks/Paint/Outer/New", COLOR),
        ("/World/Looks/Paint/Outer/Inner", COLOR),
        ("/World/Looks/Paint/Outer/Inner/Color", COLOR),
        ("/World/Looks/Glaze/Tint", ANYTHING),
        ("/Shared/Tint/Times", TIMES),
        ("/Shared/Tint/Color", COLOR),
        ("/Shared/Stool/Varnish/Pattern/Color", COLOR),
        ("/Shared/Stool/Seat/Part", ANIMATED_PART),
        ("/World/Table/Left", ANIMATED_PART),
        ("/World/Table/Left", PART),
        ("/World", COLOR_SPACE),
        ("/World/Looks", COLOR_SPACE),
        ("/World/Looks/Paint", COLOR_SPACE),
        ("/World/Looks/Paint/Outer", COLOR_SPACE),
        ("/World/Sky", LIGHT),
        ("/World/Sky", HIDDEN),
    ],
    share: 11,
};

const BONES_AND_SKINS: Start = Start {
    open: || Stage::open(SKELETONS).unwrap(),
    more: &[
        ("/Arm/Bones", BONES),
        ("/Arm/Bones/Bend", MOTION),
        ("/Arm/Sleeve", SKIN),
        ("/Arm/Sleeve", MESH),
        ("/Arm/Glove", SKIN),
        ("/Arm/Lining", SKIN),
        ("/Arm/Watch", SKIN),
        ("/Fish", SKIN),
        ("/Fish/Skin", MESH),
        ("/Slow", MOTION),
        ("/Fast", MOTION),
        ("/Pond/First", BONES),
        ("/Pond/Second", BONES),
        ("/Face/Bones/Speak", MOTION),
        ("/Face/Mouth", SKIN),
        ("/Face/Mouth/Open", OFFSETS),
    ],
    share: 11,
};

#[test]
fn copies_of_all_kinds() {
    run(&COPIES, 1, 200);
}

#[test]
fn lights_and_cameras() {
    run(&LIGHTS, 2, 200);
}

#[test]
fn shapes_and_colors() {
    run(&SHAPES, 3, 200);
}

#[test]
fn a_scene_in_which_everything_moves() {
    run(&EVERYTHING_MOVES, 4, 200);
}

#[test]
fn variants() {
    run(&VARIANTS, 5, 100);
}

#[test]
fn materials() {
    run(&LOOKS, 7, 300);
}

#[test]
fn node_graphs_and_animated_parts() {
    run(&GRAPHS_AND_PARTS, 8, 300);
}

#[test]
fn bones_and_skins() {
    run(&BONES_AND_SKINS, 9, 200);
}

/// Many more rows than anybody wants to wait for each time:
/// `N3_TEST_SEEDS=100..200 cargo test -p n3-hydra --release -- --ignored many_rows`
#[test]
#[ignore = "takes minutes"]
fn many_rows() {
    let all = [
        &LOOKS,
        &GRAPHS_AND_PARTS,
        &COPIES,
        &LIGHTS,
        &SHAPES,
        &EVERYTHING_MOVES,
        &VARIANTS,
        &ROOM,
        &BONES_AND_SKINS,
    ];
    for seed in seeds() {
        for start in all {
            run(start, seed, 60);
        }
    }
}

/// Where the rows of a long test start.
pub fn seeds() -> Range<u64> {
    let seeds = std::env::var("N3_TEST_SEEDS").unwrap_or_else(|_| "100..120".to_owned());
    let (from, to) = seeds.split_once("..").expect("two numbers with .. between");
    from.parse().unwrap()..to.parse().unwrap()
}

#[test]
fn the_room() {
    run(&ROOM, 6, 100);
}
