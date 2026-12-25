//! Long rows of changes that nobody planned. The same rows every time.

use glam::{DAffine3, DMat3, DVec3};

use super::edits::{Edits, KIND};
use super::live::{Live, compare};
use super::{MOVING, repository, scene_of_the_proof};
use crate::stage::{Error, Stage};
use crate::target::Plain;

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
            "point3f[] positions = [(0, 0, 0), (1, 0, 0), (2, 0, 0), (3, 0, 0), (4, 0, 0)]",
            "point3f[] positions = [(0, 0, 0), (1, 0, 9), (2, 0, 0), (3, 0, 0), (4, 0, 0)]",
            "point3f[] positions = [(0, 0, 0), (1, 0, 0), (2, 0, 0)]",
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
    ("texture", &["asset inputs:texture:file = @sky.exr@"]),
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
        "sphere" | "cube" | "cylinder" | "cone" | "capsule" | "plane" => SOLID,
        light if light.ends_with("Light") => LIGHT,
        _ => ANYTHING,
    }
}

/// Always the same numbers for the same start.
struct Random(u64);

impl Random {
    /// SplitMix64, which is in the public domain.
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mixed = (self.0 ^ (self.0 >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        let mixed = (mixed ^ (mixed >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        mixed ^ (mixed >> 31)
    }

    fn below(&mut self, count: usize) -> usize {
        (self.next() % count as u64) as usize
    }

    fn one_of<'a, T>(&mut self, list: &'a [T]) -> &'a T {
        &list[self.below(list.len())]
    }

    fn place(&mut self) -> DAffine3 {
        let mut number = || self.below(5) as f64 - 2.0;
        let turn = DMat3::from_rotation_z(number()) * DMat3::from_rotation_x(number());
        let size = DVec3::new(1.0, 0.5, number());
        DAffine3::from_mat3_translation(
            turn * DMat3::from_diagonal(size),
            DVec3::new(number(), number(), number()),
        )
    }
}

/// A scene, and what else can be said about things in it. Some of these Hydra does not show,
/// because they are only there to be copied.
pub struct Start {
    pub open: fn() -> Stage,
    more: &'static [(&'static str, &'static [Idea])],
}

/// Changes things in a scene, always in the same way for the same seed.
pub struct Changes {
    random: Random,
    /// Things in the scene, and what Hydra says they are.
    paths: Vec<(String, String)>,
    more: &'static [(&'static str, &'static [Idea])],
    /// What is there can become something else.
    turns_into_others: bool,
    edits: Edits,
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
            turns_into_others,
            edits: Edits::default(),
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
            3 | 4 => match stage.place(&path, random.place()) {
                Ok(()) | Err(Error::Place { .. }) => {}
                Err(error) => panic!("{error}"),
            },
            5..7 => self.edits.forget(&path),
            7..10 if !self.more.is_empty() => {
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
    for step in 1..=steps {
        let before = changes.text.clone();
        changes.make(&mut live.stage);
        let stop = |why: String| -> ! {
            panic!(
                "after change {step}: {why}\n--- before ---\n{before}\n--- now ---\n{}",
                changes.text
            )
        };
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
};

const LIGHTS: Start = Start {
    open: || Stage::open(scene_of_the_proof("lights.usda")).unwrap(),
    more: &[
        ("/Lamp", ANYTHING),
        ("/Lamp/Light", LIGHT),
        ("/Lamp/Camera", CAMERA),
        ("/Points", INSTANCER),
    ],
};

const SHAPES: Start = Start {
    open: || Stage::open(scene_of_the_proof("shapes.usda")).unwrap(),
    more: &[],
};

const EVERYTHING_MOVES: Start = Start {
    open: || Stage::open(MOVING).unwrap(),
    more: &[
        ("/Prop", ANYTHING),
        ("/Prop/Cube", SOLID),
        ("/World/Swarm", INSTANCER),
    ],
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
};

pub const ROOM: Start = Start {
    open: || Stage::open(repository("fixtures/usd/n3/room.usda")).unwrap(),
    more: &[("/Shared/Box", ANYTHING), ("/Shared/Box/Mesh", MESH)],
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
fn the_room() {
    run(&ROOM, 6, 100);
}
