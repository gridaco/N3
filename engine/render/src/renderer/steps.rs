//! What happens to paths, one small program for each step. `paths.wgsl` tells the story.

use std::sync::mpsc::{Receiver, TryRecvError, channel};
use std::sync::{Arc, OnceLock};

use super::sampling;
use crate::gpu::{Gpu, shader_module};
use crate::picture::FIRST_HIT_SHADER;
use crate::scene::{self, Kind, Kinds};
use crate::trace::{RAY_SHADER, Search};
use crate::{Error, openpbr};

const PATHS: &str = include_str!("../shaders/paths.wgsl");
pub(super) const SHADE: &str = include_str!("../shaders/shade.wgsl");

/// How the steps see things. Each has a bind group, in this order: the paths, the scene,
/// and what only some of them need.
#[derive(Debug)]
pub(super) struct Layouts<'a> {
    pub paths: &'a wgpu::BindGroupLayout,
    pub scene: &'a wgpu::BindGroupLayout,
    pub count: &'a wgpu::BindGroupLayout,
}

#[derive(Debug)]
pub(super) struct Steps {
    pub count: wgpu::ComputePipeline,
    pub count_kinds: wgpu::ComputePipeline,
    pub begin: wgpu::ComputePipeline,
    pub look: wgpu::ComputePipeline,
    pub note: wgpu::ComputePipeline,
    pub search: wgpu::ComputePipeline,
    pub shadow: wgpu::ComputePipeline,
    pub finish: wgpu::ComputePipeline,
    shading: Shading,
    /// One for each kind of material.
    shades: [Shade; Kind::ALL.len()],
}

/// The program that shades one kind of material.
#[derive(Debug)]
enum Shade {
    Missing,
    /// Another thread is making it.
    Coming(Receiver<Result<wgpu::ComputePipeline, Error>>),
    Ready(wgpu::ComputePipeline),
}

impl Steps {
    /// `shade` is [`SHADE`], or what a test makes of it.
    pub fn new(gpu: &Gpu, search: &Search, layouts: &Layouts, shade: &str) -> Self {
        let Layouts {
            paths,
            scene,
            count,
        } = layouts;
        let counting = Program::new(
            gpu,
            "count",
            &[paths, scene, count],
            &[
                RAY_SHADER,
                FIRST_HIT_SHADER,
                PATHS,
                include_str!("../shaders/count.wgsl"),
            ],
        );
        let (enables, search_shader) = search.shader();
        let searching = Program::new(
            gpu,
            "search",
            &[paths, scene, search.layout()],
            &[
                enables,
                RAY_SHADER,
                sampling::SHADER,
                scene::LIGHT_SHADER,
                scene::TABLES_SHADER,
                search_shader,
                FIRST_HIT_SHADER,
                PATHS,
                include_str!("../shaders/search.wgsl"),
            ],
        );
        let shading = Shading::new(gpu, paths, scene, shade);
        Self {
            count: counting.step(gpu, "count", &[]),
            count_kinds: counting.step(gpu, "count_kinds", &[]),
            begin: shading.matte.step(gpu, "begin", &[]),
            look: searching.step(gpu, "look", &[]),
            note: shading.matte.step(gpu, "note", &[]),
            search: searching.step(gpu, "search", &[]),
            shadow: searching.step(gpu, "shadow", &[]),
            finish: shading.matte.step(gpu, "finish", &[]),
            shades: Kind::ALL.map(|kind| match kind {
                Kind::Matte => Shade::Ready(shading.shade(kind)),
                _ => Shade::Missing,
            }),
            shading,
        }
    }

    /// Makes the programs for some kinds of materials, and returns all that are ready. One
    /// takes about a second, so other threads do it, and this only waits for them when it
    /// is told to.
    pub fn prepare(&mut self, kinds: Kinds, wait: bool) -> Result<Kinds, Error> {
        for kind in kinds.iter() {
            let shade = &mut self.shades[kind as usize];
            if let Shade::Missing = shade {
                let (done, coming) = channel();
                let shading = self.shading.clone();
                std::thread::spawn(move || {
                    let make = || shading.shade(kind);
                    let made = shading.gpu.checked("the programs for materials", make);
                    // Nobody is listening when the renderer is gone.
                    let _ = done.send(made);
                });
                *shade = Shade::Coming(coming);
            }
        }
        for shade in &mut self.shades {
            let Shade::Coming(coming) = shade else {
                continue;
            };
            let made = if wait {
                coming.recv().map_err(|_| TryRecvError::Disconnected)
            } else {
                coming.try_recv()
            };
            *shade = match made {
                Ok(Ok(made)) => Shade::Ready(made),
                Err(TryRecvError::Empty) => continue,
                Ok(Err(error)) => {
                    *shade = Shade::Missing;
                    return Err(error);
                }
                Err(TryRecvError::Disconnected) => {
                    *shade = Shade::Missing;
                    let what = "a program for materials could not be made";
                    return Err(Error::Device(what.into()));
                }
            };
        }
        let kinds = Kind::ALL.into_iter();
        Ok(kinds.filter(|kind| self.shade(*kind).is_some()).collect())
    }

    /// `None` until [`Self::prepare`] has said that it is ready.
    pub fn shade(&self, kind: Kind) -> Option<&wgpu::ComputePipeline> {
        match &self.shades[kind as usize] {
            Shade::Ready(shade) => Some(shade),
            _ => None,
        }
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
    groups: [wgpu::BindGroupLayout; 2],
}

impl Shading {
    fn new(
        gpu: &Gpu,
        paths: &wgpu::BindGroupLayout,
        scene: &wgpu::BindGroupLayout,
        shade: &str,
    ) -> Self {
        Self {
            gpu: gpu.clone(),
            shade: shade.into(),
            matte: shading_program(gpu, [paths, scene], MATTE, shade),
            layers: Arc::default(),
            groups: [paths.clone(), scene.clone()],
        }
    }

    fn shade(&self, kind: Kind) -> wgpu::ComputePipeline {
        let number = ("KIND", f64::from(kind as u32));
        let (metal, layers, glass) = match kind {
            Kind::Matte => return self.matte.step(&self.gpu, "shade", &[number]),
            Kind::Plain => (true, false, false),
            Kind::Layered => (true, true, false),
            Kind::Glass => (true, false, true),
            Kind::LayeredGlass | Kind::Everything => (true, true, true),
        };
        let rare = kind == Kind::Everything;
        let program = self.layers.get_or_init(|| {
            let [paths, scene] = &self.groups;
            shading_program(&self.gpu, [paths, scene], LAYERS, &self.shade)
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
        let constants: Vec<_> = switches.into_iter().chain([number]).collect();
        program.step(&self.gpu, "shade", &constants)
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
    groups: [&wgpu::BindGroupLayout; 2],
    scatter: &[&str],
    shade: &str,
) -> Program {
    let before = [
        scene::ENABLE_TEXTURES,
        RAY_SHADER,
        sampling::SHADER,
        scene::LIGHT_SHADER,
        scene::TABLES_SHADER,
        scene::SURFACE_SHADER,
        FIRST_HIT_SHADER,
        PATHS,
    ];
    let parts: Vec<&str> = before
        .into_iter()
        .chain(scatter.iter().copied())
        .chain([shade])
        .collect();
    Program::new(gpu, "shade", &groups, &parts)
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
