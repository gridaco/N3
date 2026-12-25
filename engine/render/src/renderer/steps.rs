//! What happens to paths, one small program for each step. `paths.wgsl` tells the story.

use std::sync::{Arc, OnceLock};

use super::later::Later;
use super::sampling;
use crate::gpu::{Gpu, shader_module};
use crate::picture::{FIRST_HIT_SHADER, WORK_SHADER};
use crate::scene::{self, Demands, Kind, Kinds};
use crate::trace::{RAY_SHADER, Search};
use crate::{Error, openpbr};

const PATHS: &str = include_str!("../shaders/paths.wgsl");
const DICE: &str = include_str!("../shaders/dice.wgsl");
const TRAITS: &str = include_str!("../shaders/traits.wgsl");
const GUIDES: &str = include_str!("../shaders/guides.wgsl");

/// The two programs that do nearly all of the work.
#[derive(Debug, Clone, Copy)]
pub(super) struct Sources<'a> {
    pub search: &'a str,
    pub shade: &'a str,
}

/// A test may change them, to see that others notice.
pub(super) const SOURCES: Sources = Sources {
    search: include_str!("../shaders/search.wgsl"),
    shade: include_str!("../shaders/shade.wgsl"),
};

/// How the steps see things. Each has a bind group, in this order: the paths, the scene,
/// and what only some of them need.
#[derive(Debug)]
pub(super) struct Layouts<'a> {
    pub paths: &'a wgpu::BindGroupLayout,
    pub scene: &'a wgpu::BindGroupLayout,
    pub count: &'a wgpu::BindGroupLayout,
    pub guides: &'a wgpu::BindGroupLayout,
}

#[derive(Debug)]
pub(super) struct Steps {
    pub start: wgpu::ComputePipeline,
    pub count: wgpu::ComputePipeline,
    pub count_kinds: wgpu::ComputePipeline,
    pub begin: wgpu::ComputePipeline,
    pub note: wgpu::ComputePipeline,
    pub finish: wgpu::ComputePipeline,
    searching: Searching,
    solid: Searches,
    holes: Later<Searches>,
    shading: Shading,
    /// One for each kind of material.
    shades: Shades,
    /// The same for scenes in which surfaces can choose what glows, and the steps that only they
    /// need. The first of `seeks` is for scenes without holes, and the first of `glows` for things
    /// whose glow nothing covers.
    glowing_shades: Shades,
    seeks: [Later<wgpu::ComputePipeline>; 2],
    glows: [Later<wgpu::ComputePipeline>; 2],
}

type Shades = [Later<wgpu::ComputePipeline>; Kind::ALL.len()];

/// The steps that ask what rays meet.
#[derive(Debug)]
pub(super) struct Searches {
    pub look: wgpu::ComputePipeline,
    pub search: wgpu::ComputePipeline,
    pub shadow: wgpu::ComputePipeline,
}

impl Steps {
    pub fn new(gpu: &Gpu, search: &Search, layouts: &Layouts, sources: Sources) -> Self {
        let Layouts {
            paths,
            scene,
            count,
            guides,
        } = layouts;
        let counting = Program::new(
            gpu,
            "count",
            &[paths, scene, count],
            &[
                RAY_SHADER,
                FIRST_HIT_SHADER,
                WORK_SHADER,
                PATHS,
                include_str!("../shaders/count.wgsl"),
            ],
        );
        let searching = Searching {
            gpu: gpu.clone(),
            shader: search.shader(),
            source: sources.search.into(),
            groups: [paths, scene, search.layout()].map(Clone::clone),
        };
        let shading = Shading::new(gpu, [paths, scene, guides], sources.shade);
        Self {
            start: counting.step(gpu, "start", &[]),
            count: counting.step(gpu, "count", &[]),
            count_kinds: counting.step(gpu, "count_kinds", &[]),
            begin: shading.matte.step(gpu, "begin", &[]),
            note: shading.matte.step(gpu, "note", &[]),
            finish: shading.matte.step(gpu, "finish", &[]),
            solid: searching.searches(false),
            holes: Later::Missing,
            searching,
            shades: Kind::ALL.map(|kind| match kind {
                Kind::Matte => Later::Ready(shading.shade(kind, false)),
                _ => Later::Missing,
            }),
            glowing_shades: Kind::ALL.map(|_| Later::Missing),
            seeks: [Later::Missing, Later::Missing],
            glows: [Later::Missing, Later::Missing],
            shading,
        }
    }

    /// Makes the programs that a scene asks for, and returns what is ready. That can take
    /// about a second, and this only waits for it when it is told to.
    pub fn prepare(&mut self, demands: Demands, wait: bool) -> Result<Demands, Error> {
        let gpu = &self.shading.gpu;
        if demands.holes {
            let searching = self.searching.clone();
            self.holes.start(gpu, move || searching.searches(true));
        }
        self.holes.receive(wait)?;
        let glow = !demands.glow.is_empty();
        // Whoever waits for what glows does not need the others in the meantime.
        if !(glow && wait) {
            for kind in demands.kinds.iter() {
                let shading = self.shading.clone();
                self.shades[kind as usize].start(gpu, move || shading.shade(kind, false));
            }
        }
        if glow {
            for kind in demands.kinds.iter() {
                let shading = self.shading.clone();
                self.glowing_shades[kind as usize].start(gpu, move || shading.shade(kind, true));
            }
            let searching = self.searching.clone();
            let holes = demands.holes;
            self.seeks[usize::from(holes)].start(gpu, move || searching.seek(holes));
            let shading = self.shading.clone();
            let is_covered = !is_bare(demands.glow);
            self.glows[usize::from(is_covered)].start(gpu, move || shading.glow(is_covered));
        }
        let shades = self.shades.iter_mut().chain(&mut self.glowing_shades);
        let others = self.seeks.iter_mut().chain(&mut self.glows);
        for step in shades.chain(others) {
            step.receive(wait)?;
        }
        let holes = self.holes.get().is_some();
        let mut kinds = demands.kinds.iter();
        let can_choose = kinds.all(|kind| self.shade(kind, true).is_some())
            && self.seek(demands.holes).is_some()
            && (holes || !demands.holes);
        let all = Kind::ALL.into_iter();
        let glow = all.clone().filter(|kind| {
            let only_this = std::iter::once(*kind).collect();
            can_choose && self.glow(only_this).is_some()
        });
        Ok(Demands {
            kinds: all
                .filter(|kind| self.shade(*kind, false).is_some())
                .collect(),
            holes,
            glow: glow.collect(),
        })
    }

    /// `None` until [`Self::prepare`] has said that it is ready, like the other steps below.
    /// `glow`: surfaces have to choose things that glow. Otherwise it does not hurt if they can.
    pub fn shade(&self, kind: Kind, glow: bool) -> Option<&wgpu::ComputePipeline> {
        let with_glow = self.glowing_shades[kind as usize].get();
        if glow {
            return with_glow;
        }
        self.shades[kind as usize].get().or(with_glow)
    }

    /// Does what the search for shadow rays does, also for those that lead to things that glow.
    pub fn seek(&self, holes: bool) -> Option<&wgpu::ComputePipeline> {
        self.seeks[usize::from(holes)].get()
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

    /// The same for the steps that search.
    pub fn searches(&self, holes: bool) -> Option<&Searches> {
        if holes {
            self.holes.get()
        } else {
            Some(&self.solid)
        }
    }
}

/// Makes the programs that search.
#[derive(Debug, Clone)]
struct Searching {
    gpu: Gpu,
    /// How to look for what one ray meets, in two parts. The first goes before everything else.
    shader: (&'static str, &'static str),
    source: Arc<str>,
    groups: [wgpu::BindGroupLayout; 3],
}

impl Searching {
    fn searches(&self, holes: bool) -> Searches {
        let program = self.program(holes);
        let step = |entry, constants| program.step(&self.gpu, entry, constants);
        Searches {
            look: step("look", &[]),
            search: step("search", &[]),
            shadow: step("search", &[("TO_LAMPS", 1.0)]),
        }
    }

    fn seek(&self, holes: bool) -> wgpu::ComputePipeline {
        let constants = [("TO_LAMPS", 1.0), ("TO_GLOW", 1.0)];
        self.program(holes).step(&self.gpu, "search", &constants)
    }

    /// Looking for holes takes time, so scenes without any have a program that does not know
    /// about them.
    fn program(&self, holes: bool) -> Program {
        let (enables, search) = self.shader;
        let mut parts = vec![
            enables,
            RAY_SHADER,
            WORK_SHADER,
            sampling::SHADER,
            scene::TABLES_SHADER,
            search,
            FIRST_HIT_SHADER,
            PATHS,
            include_str!("../shaders/glowing_triangles.wgsl"),
            &self.source,
        ];
        if holes {
            parts.insert(0, scene::ENABLE_TEXTURES);
            parts.extend([DICE, scene::SURFACE_SHADER, scene::HOLES_SHADER]);
        } else {
            parts.push(include_str!("../shaders/solid.wgsl"));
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
    /// For all other kinds, made when the first of them is needed.
    layers: Arc<OnceLock<Program>>,
    groups: [wgpu::BindGroupLayout; 3],
}

impl Shading {
    fn new(gpu: &Gpu, groups: [&wgpu::BindGroupLayout; 3], shade: &str) -> Self {
        Self {
            gpu: gpu.clone(),
            shade: shade.into(),
            matte: shading_program(gpu, &groups, MATTE, shade),
            layers: Arc::default(),
            groups: groups.map(Clone::clone),
        }
    }

    fn shade(&self, kind: Kind, glow: bool) -> wgpu::ComputePipeline {
        self.step("shade", kind, glow)
    }

    /// One of these programs is for all kinds of things that glow. What a material does not have
    /// makes no difference to its glow, and neither does anything that only the last kind has.
    fn glow(&self, is_covered: bool) -> wgpu::ComputePipeline {
        let kind = if is_covered {
            Kind::LayeredGlass
        } else {
            Kind::Matte
        };
        self.step("glow", kind, true)
    }

    fn step(&self, entry: &str, kind: Kind, glow: bool) -> wgpu::ComputePipeline {
        let all = [
            ("KIND", f64::from(kind as u32)),
            ("WORK", work_of(kind)),
            ("CHOOSES_GLOW", f64::from(u8::from(glow))),
        ];
        let (metal, layers, glass) = match kind {
            Kind::Matte => return self.matte.step(&self.gpu, entry, &all),
            Kind::Plain => (true, false, false),
            Kind::Layered => (true, true, false),
            Kind::Glass => (true, false, true),
            Kind::LayeredGlass | Kind::Everything => (true, true, true),
        };
        let rare = kind == Kind::Everything;
        let program = self.layers.get_or_init(|| {
            shading_program(&self.gpu, &self.groups.each_ref(), LAYERS, &self.shade)
        });
        // The names are those of Adobe's code.
        let switches = [
            ("EnableMetallic", metal),
            ("EnableSheenAndCoat", layers),
            ("EnableTranslucency", glass),
            ("EnableThinWall", glass),
            ("EnableThinFilm", rare),
            ("EnableDispersion", rare),
        ]
        .map(|(name, is_on)| (name, f64::from(u8::from(is_on))));
        let constants: Vec<_> = switches.into_iter().chain(all).collect();
        program.step(&self.gpu, entry, &constants)
    }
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
    }
}

const MATTE: &[&str] = &[include_str!("../shaders/matte.wgsl")];
const LAYERS: &[&str] = &[
    openpbr::SHADER,
    openpbr::INPUTS_SHADER,
    include_str!("../shaders/layers.wgsl"),
];

/// `scatter` says what light does on surfaces.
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
        PATHS,
        DICE,
        TRAITS,
        GUIDES,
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
