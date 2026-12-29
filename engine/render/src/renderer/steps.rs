//! What happens to paths, one small program for each step. `paths.wgsl` tells the story.

use std::sync::{Arc, OnceLock};

use super::later::Later;
use super::sampling;
use crate::gpu::{Gpu, shader_module};
use crate::picture::{FILM_SHADER, FIRST_HIT_SHADER, SHARES_SHADER, WORK_SHADER};
use crate::scene::{self, Demands, Kind, Kinds};
use crate::trace::{RAY_SHADER, Search, WHOLE_SHADER};
use crate::{Error, openpbr};

const PATHS: &str = include_str!("../shaders/paths.wgsl");
const DICE: &str = include_str!("../shaders/dice.wgsl");
const TRAITS: &str = include_str!("../shaders/traits.wgsl");
const NOTES: &str = include_str!("../shaders/notes.wgsl");
const GUIDES: &str = include_str!("../shaders/guides.wgsl");
const VOLUME: &str = include_str!("../shaders/volume.wgsl");
const STARTS: &str = include_str!("../shaders/starts.wgsl");
const INSIDES: &str = include_str!("../shaders/insides.wgsl");
const SKIN: &str = include_str!("../shaders/skin.wgsl");
const STOP_AT_SURFACE: &str = include_str!("../shaders/stop_at_surface.wgsl");

/// The programs that do nearly all of the work.
#[derive(Debug, Clone, Copy)]
pub(super) struct Sources<'a> {
    pub search: &'a str,
    pub shade: &'a str,
    pub walk_below: &'a str,
}

/// A test may change them, to see that others notice.
pub(super) const SOURCES: Sources = Sources {
    search: include_str!("../shaders/search.wgsl"),
    shade: concat!(
        include_str!("../shaders/optical.wgsl"),
        include_str!("../shaders/shade.wgsl"),
    ),
    walk_below: include_str!("../shaders/walk_below.wgsl"),
};

/// How the steps see things. Each has a bind group, in this order: the paths, the scene,
/// and what only some of them need.
#[derive(Debug)]
pub(super) struct Layouts<'a> {
    pub paths: &'a wgpu::BindGroupLayout,
    pub scene: &'a wgpu::BindGroupLayout,
    pub count: &'a wgpu::BindGroupLayout,
    pub guides: &'a wgpu::BindGroupLayout,
    pub sort: &'a wgpu::BindGroupLayout,
}

#[derive(Debug)]
pub(super) struct Steps {
    pub start: wgpu::ComputePipeline,
    pub count: wgpu::ComputePipeline,
    pub count_kinds: wgpu::ComputePipeline,
    pub begin: wgpu::ComputePipeline,
    pub note: wgpu::ComputePipeline,
    pub sort: wgpu::ComputePipeline,
    pub finish: wgpu::ComputePipeline,
    searching: Searching,
    searches: Known<Searches>,
    shading: Shading,
    /// For each kind of material, one for each of `Skills::ALL`.
    shades: [[Later<wgpu::ComputePipeline>; Skills::ALL.len()]; Kind::ALL.len()],
    /// The steps that only scenes need in which surfaces can choose what glows. The first of `glows`
    /// is for things whose glow nothing covers.
    seeks: Known<wgpu::ComputePipeline>,
    glows: [Later<wgpu::ComputePipeline>; 2],
    /// Only for scenes in which light changes in things.
    look_around: Later<LookAround>,
    /// Follows light below the skin of things. Only for scenes with skin.
    walk_below: Later<wgpu::ComputePipeline>,
}

/// The steps that ask what rays meet.
#[derive(Debug)]
pub(super) struct Searches {
    pub look: wgpu::ComputePipeline,
    pub search: wgpu::ComputePipeline,
    pub shadow: wgpu::ComputePipeline,
}

/// The steps that find out what paths are in when they begin.
#[derive(Debug)]
pub(super) struct LookAround {
    /// What is around the camera.
    pub eye: wgpu::ComputePipeline,
    /// What is around the start of each path, once this is known.
    pub starts: wgpu::ComputePipeline,
}

/// What a program that searches has to look for. Whoever needs less is better off with a program
/// that knows less.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Knowledge {
    rays: RayKnowledge,
    /// Light gets to the other side of some surfaces, so it matters what touches them.
    touch: bool,
}

impl Knowledge {
    /// The least that is enough.
    fn enough_for(demands: Demands) -> Self {
        Self {
            rays: RayKnowledge::enough_for(demands),
            touch: demands.touch,
        }
    }

    fn constants(self) -> Vec<(&'static str, f64)> {
        let mut constants = self.rays.constants();
        constants.push(("TOUCHES", f64::from(u8::from(self.touch))));
        constants
    }
}

/// What a program that searches knows about the ways of rays. Each knows everything that the ones
/// before it know, too, and takes longer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum RayKnowledge {
    /// Rays stop at the first thing.
    Solid,
    /// They go on through holes.
    Holes,
    /// Some rays do not meet everything.
    Roles,
    /// Some surfaces are in front of others in the same place.
    Orders,
}

impl RayKnowledge {
    const ALL: [Self; 4] = [Self::Solid, Self::Holes, Self::Roles, Self::Orders];

    fn enough_for(demands: Demands) -> Self {
        match demands {
            Demands { orders: true, .. } => Self::Orders,
            Demands { roles: true, .. } => Self::Roles,
            Demands { holes: true, .. } => Self::Holes,
            _ => Self::Solid,
        }
    }

    /// What `holes.wgsl` wants to know. It takes the place of `solid.wgsl` for all but the first.
    fn constants(self) -> Vec<(&'static str, f64)> {
        let knows = |name, what| (name, f64::from(u8::from(self >= what)));
        match self {
            Self::Solid => Vec::new(),
            _ => vec![
                knows("HAS_ROLES", Self::Roles),
                knows("ORDERED", Self::Orders),
            ],
        }
    }
}

/// A program for each [`Knowledge`]: first those that do not know what touches what.
#[derive(Debug)]
struct Known<T>([[Later<T>; RayKnowledge::ALL.len()]; 2]);

impl<T: Send + 'static> Known<T> {
    fn new() -> Self {
        Self([(); 2].map(|()| RayKnowledge::ALL.map(|_| Later::Missing)))
    }

    /// The one that knows this and nothing else.
    fn exactly(&mut self, knowledge: Knowledge) -> &mut Later<T> {
        &mut self.0[usize::from(knowledge.touch)][knowledge.rays as usize]
    }

    /// The first that is ready and knows enough.
    fn enough(&self, knowledge: Knowledge) -> Option<&T> {
        let all = self.0[usize::from(knowledge.touch)..].iter();
        let enough = all.flat_map(|programs| &programs[knowledge.rays as usize..]);
        enough.filter_map(Later::get).next()
    }

    fn iter_mut(&mut self) -> impl Iterator<Item = &mut Later<T>> {
        self.0.iter_mut().flatten()
    }
}

/// What a program that shades can do, besides knowing one kind of material. Whoever needs less is
/// better off with a program that can do less.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(super) struct Skills {
    /// Surfaces can choose things that glow, as they choose lamps.
    pub glow: bool,
    /// Light changes on its way through things.
    pub insides: bool,
    /// Light goes below the skin of things.
    pub skin: bool,
}

impl Skills {
    /// Those with fewer come first.
    const ALL: [Self; 8] = {
        let mut all = [Self::from_index(0); 8];
        let mut index = 0;
        while index < all.len() {
            all[index] = Self::from_index(index);
            index += 1;
        }
        all
    };

    const fn from_index(index: usize) -> Self {
        Self {
            glow: index & 1 != 0,
            insides: index & 2 != 0,
            skin: index & 4 != 0,
        }
    }

    /// Where it is in the list of all.
    fn index(self) -> usize {
        usize::from(self.glow) + 2 * usize::from(self.insides) + 4 * usize::from(self.skin)
    }

    fn are_enough_for(self, needed: Self) -> bool {
        let has = |own: bool, needed: bool| own || !needed;
        has(self.glow, needed.glow)
            && has(self.insides, needed.insides)
            && has(self.skin, needed.skin)
    }

    /// Those of them that make a difference to things of this kind.
    fn about(self, kind: Kind) -> Self {
        let may_have_skin = !matches!(kind, Kind::Matte | Kind::Hair | Kind::Cloud | Kind::Exit);
        Self {
            skin: self.skin && may_have_skin,
            ..self
        }
    }

    /// Whether paths can meet such things where no more than these are needed.
    fn meet(self, kind: Kind) -> bool {
        match kind {
            Kind::Cloud => self.insides,
            Kind::Exit => self.skin,
            _ => true,
        }
    }
}

impl Steps {
    pub fn new(gpu: &Gpu, search: &Search, layouts: &Layouts, sources: Sources) -> Self {
        let Layouts {
            paths,
            scene,
            count,
            guides,
            sort,
        } = layouts;
        let counting = Program::new(
            gpu,
            "count",
            &[paths, scene, count],
            &[
                RAY_SHADER,
                FIRST_HIT_SHADER,
                FILM_SHADER,
                WORK_SHADER,
                sampling::SHADER,
                VOLUME,
                PATHS,
                include_str!("../shaders/count.wgsl"),
            ],
        );
        let sorting = Program::new(
            gpu,
            "sort",
            &[paths, scene, sort],
            &[
                RAY_SHADER,
                FIRST_HIT_SHADER,
                FILM_SHADER,
                WORK_SHADER,
                sampling::SHADER,
                VOLUME,
                PATHS,
                DICE,
                NOTES,
                SHARES_SHADER,
                include_str!("../shaders/sort.wgsl"),
            ],
        );
        let searching = Searching {
            gpu: gpu.clone(),
            shader: search.shader(),
            source: sources.search.into(),
            walk_below: sources.walk_below.into(),
            groups: [paths, scene, search.layout()].map(Clone::clone),
        };
        let shading = Shading::new(gpu, [paths, scene, guides], sources.shade);
        let solid = Knowledge {
            rays: RayKnowledge::Solid,
            touch: false,
        };
        let mut searches = Known::new();
        *searches.exactly(solid) = Later::Ready(searching.searches(solid));
        Self {
            start: counting.step(gpu, "start", &[]),
            count: counting.step(gpu, "count", &[]),
            count_kinds: counting.step(gpu, "count_kinds", &[]),
            begin: shading.matte.step(gpu, "begin", &[]),
            note: shading.matte.step(gpu, "note", &[]),
            sort: sorting.step(gpu, "sort", &[]),
            finish: shading.matte.step(gpu, "finish", &[]),
            searches,
            searching,
            shades: Kind::ALL.map(|kind| {
                Skills::ALL.map(|skills| match (kind, skills.index()) {
                    (Kind::Matte, 0) => Later::Ready(shading.shade(kind, skills)),
                    _ => Later::Missing,
                })
            }),
            seeks: Known::new(),
            glows: [Later::Missing, Later::Missing],
            look_around: Later::Missing,
            walk_below: Later::Missing,
            shading,
        }
    }

    /// Makes the programs that a scene asks for, and returns what is ready. That can take
    /// about a second, and this only waits for it when it is told to.
    pub fn prepare(&mut self, demands: Demands, wait: bool) -> Result<Demands, Error> {
        let gpu = &self.shading.gpu;
        let knowledge = Knowledge::enough_for(demands);
        let searching = self.searching.clone();
        let program = self.searches.exactly(knowledge);
        program.start(gpu, move || searching.searches(knowledge));
        let glow = !demands.glow.is_empty();
        let needed = Skills {
            glow,
            insides: demands.insides,
            skin: demands.skin,
        };
        // Whoever waits does not need those without any in the meantime.
        let none = Skills::default();
        let first = (!wait && needed != none).then_some(none);
        for skills in first.into_iter().chain([needed]) {
            let kinds = demands.kinds.iter();
            for kind in kinds.filter(|kind| skills.meet(*kind)) {
                let shading = self.shading.clone();
                let skills = skills.about(kind);
                self.shades[kind as usize][skills.index()]
                    .start(gpu, move || shading.shade(kind, skills));
            }
        }
        if glow {
            let searching = self.searching.clone();
            let program = self.seeks.exactly(knowledge);
            program.start(gpu, move || searching.seek(knowledge));
            let shading = self.shading.clone();
            let is_covered = !is_bare(demands.glow);
            self.glows[usize::from(is_covered)].start(gpu, move || shading.glow(is_covered));
        }
        if demands.insides {
            let (shading, shader) = (self.shading.clone(), self.searching.shader);
            let search = self.searching.groups[2].clone();
            self.look_around
                .start(gpu, move || shading.look_around(shader, &search));
        }
        if demands.skin {
            let searching = self.searching.clone();
            self.walk_below.start(gpu, move || searching.walk_below());
        }
        for searches in self.searches.iter_mut() {
            searches.receive(wait)?;
        }
        let shades = self.shades.iter_mut().flatten();
        let others = self.seeks.iter_mut().chain(&mut self.glows);
        for step in shades.chain(others).chain([&mut self.walk_below]) {
            step.receive(wait)?;
        }
        self.look_around.receive(wait)?;
        let can = |needed: Skills| {
            let mut kinds = demands.kinds.iter().filter(|kind| needed.meet(*kind));
            kinds.all(|kind| self.shade(kind, needed).is_some())
        };
        let mut known = none;
        known.glow = true;
        let can_choose =
            can(known) && self.seek(demands).is_some() && self.searches(demands).is_some();
        // Each of the others only counts together with those before it.
        known.glow = glow && can_choose;
        known.insides = true;
        let insides = can(known) && self.look_around().is_some();
        known.insides = demands.insides && insides;
        known.skin = true;
        let skin = can(known) && self.walk_below().is_some();
        let all = Kind::ALL.into_iter();
        let bright = all.clone().filter(|kind| {
            let only_this = std::iter::once(*kind).collect();
            can_choose && self.glow(only_this).is_some()
        });
        let know = |rays, touch| {
            let knowledge = Knowledge { rays, touch };
            self.searches.enough(knowledge).is_some()
        };
        Ok(Demands {
            kinds: all
                .filter(|kind| self.shade(*kind, none).is_some())
                .collect(),
            holes: know(RayKnowledge::Holes, false),
            roles: know(RayKnowledge::Roles, false),
            orders: know(RayKnowledge::Orders, false),
            touch: self.searches(demands).is_some(),
            glow: bright.collect(),
            insides,
            skin,
        })
    }

    /// `None` until [`Self::prepare`] has said that it is ready, like the other steps below. It does
    /// not hurt if the program can do more than it has to.
    pub fn shade(&self, kind: Kind, needed: Skills) -> Option<&wgpu::ComputePipeline> {
        let needed = needed.about(kind);
        let steps = self.shades[kind as usize].iter().zip(Skills::ALL);
        steps
            .filter(|(_, skills)| skills.are_enough_for(needed))
            .find_map(|(step, _)| step.get())
    }

    /// Does what the search for shadow rays does, also for those that lead to things that glow.
    pub fn seek(&self, demands: Demands) -> Option<&wgpu::ComputePipeline> {
        self.seeks.enough(Knowledge::enough_for(demands))
    }

    /// For things of these kinds that glow.
    pub fn glow(&self, kinds: Kinds) -> Option<&wgpu::ComputePipeline> {
        let [bare, covered] = self.glows.each_ref().map(Later::get);
        if is_bare(kinds) {
            bare.or(covered)
        } else {
            covered
        }
    }

    pub fn look_around(&self) -> Option<&LookAround> {
        self.look_around.get()
    }

    pub fn walk_below(&self) -> Option<&wgpu::ComputePipeline> {
        self.walk_below.get()
    }

    /// The steps that search. More knowledge than necessary does not hurt.
    pub fn searches(&self, demands: Demands) -> Option<&Searches> {
        self.searches.enough(Knowledge::enough_for(demands))
    }
}

/// Makes the programs that search.
#[derive(Debug, Clone)]
struct Searching {
    gpu: Gpu,
    /// How to look for what one ray meets, in two parts. The first goes before everything else.
    shader: (&'static str, &'static str),
    source: Arc<str>,
    walk_below: Arc<str>,
    groups: [wgpu::BindGroupLayout; 3],
}

impl Searching {
    fn searches(&self, knowledge: Knowledge) -> Searches {
        let program = self.program(knowledge);
        let step = |entry, more: &[_]| {
            let constants = [&knowledge.constants(), more].concat();
            program.step(&self.gpu, entry, &constants)
        };
        Searches {
            look: step("look", &[]),
            search: step("search", &[]),
            shadow: step("search", &[("TO_LAMPS", 1.0)]),
        }
    }

    fn seek(&self, knowledge: Knowledge) -> wgpu::ComputePipeline {
        let mut constants = knowledge.constants();
        constants.extend([("TO_LAMPS", 1.0), ("TO_GLOW", 1.0)]);
        let program = self.program(knowledge);
        program.step(&self.gpu, "search", &constants)
    }

    /// This one has a search of its own.
    fn walk_below(&self) -> wgpu::ComputePipeline {
        let (enables, search) = self.shader;
        let parts = [
            enables,
            RAY_SHADER,
            WORK_SHADER,
            sampling::SHADER,
            scene::TABLES_SHADER,
            search,
            FIRST_HIT_SHADER,
            FILM_SHADER,
            VOLUME,
            PATHS,
            STARTS,
            DICE,
            WHOLE_SHADER,
            &self.walk_below,
        ];
        let program = Program::new(&self.gpu, "walk below", &self.groups.each_ref(), &parts);
        program.step(&self.gpu, "walk", &[("EXITS_FIRST", 1.0)])
    }

    fn program(&self, knowledge: Knowledge) -> Program {
        let (enables, search) = self.shader;
        let mut parts = vec![
            enables,
            RAY_SHADER,
            WORK_SHADER,
            sampling::SHADER,
            scene::TABLES_SHADER,
            search,
            FIRST_HIT_SHADER,
            FILM_SHADER,
            VOLUME,
            PATHS,
            STARTS,
            include_str!("../shaders/glowing_triangles.wgsl"),
            &self.source,
        ];
        if knowledge.rays == RayKnowledge::Solid {
            parts.extend([include_str!("../shaders/solid.wgsl"), WHOLE_SHADER]);
        } else {
            parts.insert(0, scene::ENABLE_TEXTURES);
            parts.extend([DICE, scene::SURFACE_SHADER, scene::HOLES_SHADER]);
        }
        Program::new(&self.gpu, "search", &self.groups.each_ref(), &parts)
    }
}

/// Makes the programs that shade.
#[derive(Debug, Clone)]
struct Shading {
    gpu: Gpu,
    shade: Arc<str>,
    matte: Program,
    /// For all other kinds of surfaces, made when the first of them is needed.
    layers: Arc<OnceLock<Program>>,
    hair: Arc<OnceLock<Program>>,
    /// Also only made when there are clouds, or skin.
    clouds: Arc<OnceLock<Program>>,
    exits: Arc<OnceLock<Program>>,
    groups: [wgpu::BindGroupLayout; 3],
}

impl Shading {
    fn new(gpu: &Gpu, groups: [&wgpu::BindGroupLayout; 3], shade: &str) -> Self {
        Self {
            gpu: gpu.clone(),
            shade: shade.into(),
            matte: shading_program(gpu, &groups, &[MATTE, STOP_AT_SURFACE], shade),
            layers: Arc::default(),
            hair: Arc::default(),
            clouds: Arc::default(),
            exits: Arc::default(),
            groups: groups.map(Clone::clone),
        }
    }

    fn shade(&self, kind: Kind, skills: Skills) -> wgpu::ComputePipeline {
        self.step("shade", kind, skills)
    }

    /// One of these programs is for all kinds of things that glow. What a material does not have
    /// makes no difference to its glow, and neither does anything that only the last kind has.
    fn glow(&self, is_covered: bool) -> wgpu::ComputePipeline {
        let kind = if is_covered {
            Kind::LayeredGlass
        } else {
            Kind::Matte
        };
        let skills = Skills {
            glow: true,
            ..Default::default()
        };
        self.step("glow", kind, skills)
    }

    /// Has to search as well, so it takes the two parts of the shader for that and their bind
    /// group.
    fn look_around(
        &self,
        (enables, search): (&str, &str),
        group: &wgpu::BindGroupLayout,
    ) -> LookAround {
        let [paths, scene, _] = &self.groups;
        let before = [
            scene::ENABLE_TEXTURES,
            enables,
            RAY_SHADER,
            WORK_SHADER,
            sampling::SHADER,
            scene::TABLES_SHADER,
            scene::SURFACE_SHADER,
            scene::LOOK_SHADER,
            search,
            FIRST_HIT_SHADER,
            FILM_SHADER,
            VOLUME,
            PATHS,
            DICE,
            TRAITS,
            INSIDES,
            SKIN,
            WHOLE_SHADER,
        ];
        let last = include_str!("../shaders/around_eye.wgsl");
        let parts = [&before[..], &LAYERS, &[last]].concat();
        let program = Program::new(&self.gpu, "look around", &[paths, scene, group], &parts);
        let step = |entry| program.step(&self.gpu, entry, &switches(Kind::Glass));
        LookAround {
            eye: step("look_around"),
            starts: step("go_to_start"),
        }
    }

    fn step(&self, entry: &str, kind: Kind, skills: Skills) -> wgpu::ComputePipeline {
        let all = [
            ("KIND", f64::from(kind as u32)),
            ("WORK", work_of(kind)),
            ("CHOOSES_GLOW", f64::from(u8::from(skills.glow))),
            ("HAS_INSIDES", f64::from(u8::from(skills.insides))),
            ("HAS_CLOUDS", f64::from(u8::from(skills.insides))),
            ("HAS_SKIN", f64::from(u8::from(skills.skin))),
        ];
        let make = |scatter: &[&str]| {
            shading_program(&self.gpu, &self.groups.each_ref(), scatter, &self.shade)
        };
        match kind {
            Kind::Matte => self.matte.step(&self.gpu, entry, &all),
            Kind::Hair => {
                let program = self
                    .hair
                    .get_or_init(|| make(&[include_str!("../shaders/hair.wgsl"), STOP_AT_SURFACE]));
                program.step(&self.gpu, entry, &all)
            }
            Kind::Cloud => {
                let program = self.clouds.get_or_init(|| make(&[CLOUD]));
                program.step(&self.gpu, entry, &all)
            }
            Kind::Exit => {
                let program = self.exits.get_or_init(|| make(&OUT_OF_SKIN));
                let constants: Vec<_> = switches(kind).into_iter().chain(all).collect();
                program.step(&self.gpu, entry, &constants)
            }
            _ => {
                let program = self
                    .layers
                    .get_or_init(|| make(&[&LAYERS[..], &[STOP_AT_SURFACE]].concat()));
                let constants: Vec<_> = switches(kind).into_iter().chain(all).collect();
                program.step(&self.gpu, entry, &constants)
            }
        }
    }
}

/// What Adobe's code has to do for materials of this kind. The names are its own.
fn switches(kind: Kind) -> [(&'static str, f64); 6] {
    let (metal, layers, glass) = match kind {
        Kind::Matte | Kind::Hair | Kind::Cloud => (false, false, false),
        Kind::Exit => (false, true, false),
        Kind::Plain => (true, false, false),
        Kind::Layered => (true, true, false),
        Kind::Glass => (true, false, true),
        Kind::LayeredGlass | Kind::Everything => (true, true, true),
    };
    let rare = kind == Kind::Everything;
    let all = [
        ("EnableMetallic", metal),
        ("EnableSheenAndCoat", layers),
        ("EnableTranslucency", glass),
        ("EnableThinWall", glass),
        ("EnableThinFilm", rare),
        ("EnableDispersion", rare),
    ];
    all.map(|(name, is_on)| (name, f64::from(u8::from(is_on))))
}

/// Whether all light that such things give off gets out of them. A coat and fuzz keep some of it,
/// and glass only glows to the outside.
fn is_bare(kinds: Kinds) -> bool {
    let mut kinds = kinds.iter();
    kinds.all(|kind| matches!(kind, Kind::Matte | Kind::Plain))
}

/// About how much work it is to find out what light does at one surface, in the unit of
/// `work.wgsl`. Measured with rooms in which everything is of the same kind.
fn work_of(kind: Kind) -> f64 {
    match kind {
        Kind::Matte => 5.0,
        Kind::Plain => 12.0,
        Kind::Layered => 60.0,
        Kind::Glass => 30.0,
        Kind::LayeredGlass => 90.0,
        Kind::Everything => 500.0,
        Kind::Hair => 70.0,
        Kind::Cloud => 8.0,
        Kind::Exit => 60.0,
    }
}

const MATTE: &str = include_str!("../shaders/matte.wgsl");
const LAYERS: [&str; 4] = [
    openpbr::SHADER,
    openpbr::INPUTS_SHADER,
    include_str!("../shaders/axes.wgsl"),
    include_str!("../shaders/layers.wgsl"),
];
const CLOUD: &str = include_str!("../shaders/cloud.wgsl");
const OUT_OF_SKIN: [&str; 4] = [
    openpbr::SHADER,
    openpbr::INPUTS_SHADER,
    include_str!("../shaders/axes.wgsl"),
    include_str!("../shaders/out_of_skin.wgsl"),
];

/// `scatter` says what light does where a path stops.
fn shading_program(
    gpu: &Gpu,
    groups: &[&wgpu::BindGroupLayout],
    scatter: &[&str],
    shade: &str,
) -> Program {
    let before = [
        scene::ENABLE_TEXTURES,
        RAY_SHADER,
        WORK_SHADER,
        sampling::SHADER,
        scene::TABLES_SHADER,
        scene::SURFACE_SHADER,
        scene::LOOK_SHADER,
        scene::LIGHT_SHADER,
        FIRST_HIT_SHADER,
        FILM_SHADER,
        VOLUME,
        PATHS,
        DICE,
        TRAITS,
        NOTES,
        GUIDES,
        INSIDES,
        SKIN,
    ];
    let parts: Vec<&str> = before
        .into_iter()
        .chain(scatter.iter().copied())
        .chain([shade])
        .collect();
    Program::new(gpu, "shade", groups, &parts)
}

/// A shader module whose steps all use the same bind groups.
#[derive(Debug, Clone)]
struct Program {
    module: wgpu::ShaderModule,
    layout: wgpu::PipelineLayout,
}

impl Program {
    fn new(gpu: &Gpu, label: &str, groups: &[&wgpu::BindGroupLayout], parts: &[&str]) -> Self {
        let groups: Vec<_> = groups.iter().map(|group| Some(*group)).collect();
        let layout = wgpu::PipelineLayoutDescriptor {
            label: Some(label),
            bind_group_layouts: &groups,
            immediate_size: 0,
        };
        Self {
            module: shader_module(&gpu.device, label, parts),
            layout: gpu.device.create_pipeline_layout(&layout),
        }
    }

    fn step(&self, gpu: &Gpu, entry: &str, constants: &[(&str, f64)]) -> wgpu::ComputePipeline {
        gpu.device
            .create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
                label: Some(entry),
                layout: Some(&self.layout),
                module: &self.module,
                entry_point: Some(entry),
                compilation_options: wgpu::PipelineCompilationOptions {
                    constants,
                    ..Default::default()
                },
                cache: None,
            })
    }
}
