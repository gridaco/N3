use std::time::Duration;

use glam::UVec2;

use crate::gpu::{Gpu, shader_module, storage_entries, uniform_entry};
use crate::picture::{FIRST_HIT_SHADER, FULL_LOAD, Slice};
use crate::scene::{self, Bound};
use crate::trace::{RAY_SHADER, Search};
use crate::{Camera, Error, LivePicture, ObjectId, Picture, RaySearch, Scene, filter};

mod painter;
mod sampling;

use painter::Painter;

/// Draws scenes with the graphics device its caller opened. One for each device is enough
/// for any number of scenes and pictures.
///
/// The device must offer what [`crate::Needs`] lists.
#[derive(Debug)]
pub struct Renderer {
    gpu: Gpu,
    search: Search,
    scene_layout: wgpu::BindGroupLayout,
    path_layout: wgpu::BindGroupLayout,
    steps: Steps,
    filter: wgpu::Buffer,
    waiting: Waiting,
    painter: Painter,
}

impl Renderer {
    pub fn new(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        search: RaySearch,
    ) -> Result<Self, Error> {
        let gpu = Gpu::new(device, queue);
        gpu.checked("the renderer", || {
            let search = Search::new(&gpu, search);
            let scene_layout = scene::layout(&gpu);
            let path_layout = path_layout(&gpu);
            let table = filter::table();
            let filter = gpu.device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("pixel filter"),
                size: size_of_val(table.as_slice()) as u64,
                usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
            gpu.queue
                .write_buffer(&filter, 0, bytemuck::cast_slice(&table));
            Self {
                steps: Steps::new(&gpu, &search, &scene_layout, &path_layout, SHADE),
                waiting: Waiting::new(&gpu, 1),
                painter: Painter::new(&gpu),
                gpu: gpu.clone(),
                search,
                scene_layout,
                path_layout,
                filter,
            }
        })
    }

    /// An empty scene for this renderer.
    pub fn new_scene(&self) -> Result<Scene, Error> {
        self.gpu.checked("the scene", || {
            Scene::new(&self.gpu, &self.search, &self.scene_layout)
        })
    }

    /// A picture for this renderer. Nothing is drawn yet.
    pub fn new_picture(&self, size: UVec2, camera: Camera) -> Result<Picture, Error> {
        Picture::new(&self.gpu, size, camera)
    }

    /// Like [`Self::new_picture`], for a window.
    pub fn new_live_picture(&self, size: UVec2, camera: Camera) -> Result<LivePicture, Error> {
        LivePicture::new(self, size, camera)
    }

    /// Gives the graphics card work on the picture for about `budget`, and returns without
    /// waiting for it. What is left from earlier calls counts, so a card that cannot keep
    /// up gets less. Meant to be called once per frame, for as long as the picture should
    /// get better. See [`Picture::samples`] for the end of that.
    pub fn advance(
        &mut self,
        scene: &mut Scene,
        picture: &mut Picture,
        budget: Duration,
    ) -> Result<(), Error> {
        self.poll(wgpu::PollType::Poll)?;
        self.submit(scene, picture, budget, u32::MAX)
    }

    /// Draws until every pixel has `samples`, and waits for it.
    pub fn finish(
        &mut self,
        scene: &mut Scene,
        picture: &mut Picture,
        samples: u32,
    ) -> Result<(), Error> {
        loop {
            self.submit(scene, picture, FULL_LOAD, samples)?;
            let Some(oldest) = picture.oldest_slice() else {
                return Ok(());
            };
            self.poll(wgpu::PollType::Wait {
                submission_index: Some(oldest),
                timeout: None,
            })?;
        }
    }

    /// Paints the picture so far over all of `target`, as a step in the caller's own list
    /// of commands. `format` is the one `target` was made with.
    ///
    /// The colors are linear light without any film look, so a format with 16 or 32 bits
    /// for each fits best. Where nothing is drawn yet, the target becomes see-through.
    pub fn paint(
        &mut self,
        picture: &Picture,
        encoder: &mut wgpu::CommandEncoder,
        target: &wgpu::TextureView,
        format: wgpu::TextureFormat,
    ) {
        self.painter
            .paint(&self.gpu, picture, encoder, target, format);
    }

    /// Like [`Self::paint`], but paints ones where one of `objects` is the first thing that
    /// the middle of a pixel shows, and zeros everywhere else.
    pub fn paint_mask(
        &mut self,
        picture: &Picture,
        objects: &[ObjectId],
        encoder: &mut wgpu::CommandEncoder,
        target: &wgpu::TextureView,
        format: wgpu::TextureFormat,
    ) {
        self.painter
            .mask(&self.gpu, picture, objects, encoder, target, format);
    }

    fn poll(&self, how: wgpu::PollType) -> Result<(), Error> {
        self.gpu
            .device
            .poll(how)
            .map(drop)
            .map_err(|error| Error::Device(error.to_string()))
    }

    fn submit(
        &mut self,
        scene: &mut Scene,
        picture: &mut Picture,
        budget: Duration,
        samples: u32,
    ) -> Result<(), Error> {
        let done = self.try_to_submit(scene, picture, budget, samples);
        if done.is_err() {
            // Nobody knows what is in it now.
            picture.forget();
        }
        done
    }

    fn try_to_submit(
        &mut self,
        scene: &mut Scene,
        picture: &mut Picture,
        budget: Duration,
        samples: u32,
    ) -> Result<(), Error> {
        picture.collect()?;
        picture.camera().check()?;
        if self.waiting.room() < picture.most_paths() {
            self.waiting = self.gpu.checked("the waiting paths", || {
                Waiting::new(&self.gpu, picture.most_paths())
            })?;
        }
        let version = scene.version();
        let bound = scene.bind(picture.eye())?;
        picture.write_view(bound.origin);
        let picture_bound = self.bind_picture(picture);
        while let Some(slice) = picture.next_slice(version, budget, samples) {
            let mut encoder = self.gpu.device.create_command_encoder(&Default::default());
            if slice.starts_over {
                encoder.clear_buffer(picture.film(), 0, None);
            }
            scene.record_changes(&mut encoder);
            self.record(&mut encoder, &slice, &bound, &picture_bound);
            picture.submit(slice, encoder)?;
        }
        Ok(())
    }

    /// In the order of the second bind group in `paths.wgsl`.
    fn bind_picture(&self, picture: &Picture) -> wgpu::BindGroup {
        let [view, slice, film, first_hits, receipt] = picture.buffers();
        let Waiting {
            paths,
            hits,
            shadow_rays,
            round,
            ..
        } = &self.waiting;
        let buffers = [
            view,
            slice,
            &self.filter,
            paths,
            hits,
            shadow_rays,
            film,
            first_hits,
            receipt,
            round,
        ];
        self.gpu.bind_group("picture", &self.path_layout, &buffers)
    }

    /// Follows the slice's paths from the camera to their ends.
    ///
    /// One pass is enough: its dispatches run one after the other, and each sees what
    /// the ones before it wrote.
    fn record(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        slice: &Slice,
        scene: &Bound,
        picture: &wgpu::BindGroup,
    ) {
        let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor {
            label: Some("slice"),
            timestamp_writes: slice.ticket.stopwatch.on_pass(),
        });
        pass.set_bind_group(1, picture, &[]);
        let Waiting { workgroups, .. } = &self.waiting;
        let mut run = |step: &wgpu::ComputePipeline, group: &wgpu::BindGroup, visits: Visits| {
            pass.set_pipeline(step);
            pass.set_bind_group(0, group, &[]);
            match visits {
                Visits::Once => pass.dispatch_workgroups(1, 1, 1),
                Visits::Slice => {
                    pass.dispatch_workgroups(slice.ticket.paths.div_ceil(64), 1, 1);
                }
                Visits::Paths => pass.dispatch_workgroups_indirect(workgroups, 0),
                Visits::ShadowRays => pass.dispatch_workgroups_indirect(workgroups, 12),
            }
        };
        let steps = &self.steps;
        let count = &self.waiting.count;
        // Forgets what an unfinished slice may have left behind.
        run(&steps.count, count, Visits::Once);
        run(&steps.begin, &scene.tables, Visits::Slice);
        if slice.looks {
            run(&steps.look, &scene.search, Visits::Slice);
            run(&steps.note, &scene.tables, Visits::Slice);
        }
        run(&steps.count, count, Visits::Once);
        // The camera sees one surface, and every bounce leads to one more.
        for _ in 0..=slice.bounces {
            run(&steps.search, &scene.search, Visits::Paths);
            run(&steps.shade, &scene.tables, Visits::Paths);
            run(&steps.count, count, Visits::Once);
            run(&steps.shadow, &scene.search, Visits::ShadowRays);
        }
        // The last stretch only picks up light.
        run(&steps.search, &scene.search, Visits::Paths);
        run(&steps.shade, &scene.tables, Visits::Paths);
        run(&steps.finish, &scene.tables, Visits::Slice);
    }
}

/// What a step works on.
#[derive(Debug, Clone, Copy)]
enum Visits {
    Once,
    /// Every path of the slice.
    Slice,
    /// The paths that go on.
    Paths,
    /// The shadow rays of this round.
    ShadowRays,
}

const SHADE: &str = include_str!("shaders/shade.wgsl");

/// What happens to paths, one small program for each step. `paths.wgsl` tells the story.
#[derive(Debug)]
struct Steps {
    count: wgpu::ComputePipeline,
    begin: wgpu::ComputePipeline,
    look: wgpu::ComputePipeline,
    note: wgpu::ComputePipeline,
    search: wgpu::ComputePipeline,
    shade: wgpu::ComputePipeline,
    shadow: wgpu::ComputePipeline,
    finish: wgpu::ComputePipeline,
}

impl Steps {
    /// `shade` is [`SHADE`], or what a test makes of it.
    fn new(
        gpu: &Gpu,
        search: &Search,
        scene_layout: &wgpu::BindGroupLayout,
        path_layout: &wgpu::BindGroupLayout,
        shade: &str,
    ) -> Self {
        let paths = include_str!("shaders/paths.wgsl");
        let counting = Program::new(
            gpu,
            "count",
            &[&count_layout(gpu), path_layout],
            &[
                RAY_SHADER,
                FIRST_HIT_SHADER,
                paths,
                include_str!("shaders/count.wgsl"),
            ],
        );
        let (enables, search_shader) = search.shader();
        let searching = Program::new(
            gpu,
            "search",
            &[search.layout(), path_layout],
            &[
                enables,
                RAY_SHADER,
                search_shader,
                FIRST_HIT_SHADER,
                paths,
                include_str!("shaders/search.wgsl"),
            ],
        );
        let shading = Program::new(
            gpu,
            "shade",
            &[scene_layout, path_layout],
            &[
                RAY_SHADER,
                sampling::SHADER,
                scene::LIGHT_SHADER,
                scene::SHADER,
                FIRST_HIT_SHADER,
                paths,
                shade,
            ],
        );
        Self {
            count: counting.step(gpu, "count"),
            begin: shading.step(gpu, "begin"),
            look: searching.step(gpu, "look"),
            note: shading.step(gpu, "note"),
            search: searching.step(gpu, "search"),
            shade: shading.step(gpu, "shade"),
            shadow: searching.step(gpu, "shadow"),
            finish: shading.step(gpu, "finish"),
        }
    }
}

/// A shader module whose steps all use the same bind groups.
struct Program {
    module: wgpu::ShaderModule,
    layout: wgpu::PipelineLayout,
}

impl Program {
    fn new(gpu: &Gpu, label: &str, groups: &[&wgpu::BindGroupLayout], parts: &[&str]) -> Self {
        let groups: Vec<_> = groups.iter().map(|group| Some(*group)).collect();
        Self {
            module: shader_module(&gpu.device, label, parts),
            layout: gpu
                .device
                .create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                    label: Some(label),
                    bind_group_layouts: &groups,
                    immediate_size: 0,
                }),
        }
    }

    fn step(&self, gpu: &Gpu, entry: &str) -> wgpu::ComputePipeline {
        gpu.device
            .create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
                label: Some(entry),
                layout: Some(&self.layout),
                module: &self.module,
                entry_point: Some(entry),
                compilation_options: Default::default(),
                cache: None,
            })
    }
}

/// What the steps of a slice leave for each other. All pictures take turns with it.
#[derive(Debug)]
struct Waiting {
    paths: wgpu::Buffer,
    hits: wgpu::Buffer,
    shadow_rays: wgpu::Buffer,
    /// Which paths take part in this round and in the next.
    round: wgpu::Buffer,
    /// How many workgroups that takes: three numbers for the paths, then three for the
    /// shadow rays.
    workgroups: wgpu::Buffer,
    /// Lets the `count` step write `workgroups`. The other steps must not hold a buffer
    /// that says how often they run.
    count: wgpu::BindGroup,
}

impl Waiting {
    /// The sizes of `Path`, `Hit`, `ShadowRay` and the start of `Waiting` in the shaders.
    const PATH: u64 = 64;
    const HIT: u64 = 24;
    const SHADOW_RAY: u64 = 48;
    const ROUND: u64 = 20;

    fn new(gpu: &Gpu, paths: u32) -> Self {
        let buffer = |label, size, usage| {
            gpu.device.create_buffer(&wgpu::BufferDescriptor {
                label: Some(label),
                size,
                usage: wgpu::BufferUsages::STORAGE | usage,
                mapped_at_creation: false,
            })
        };
        let paths = u64::from(paths);
        let none = wgpu::BufferUsages::empty();
        let workgroups = buffer("workgroups", 2 * 12, wgpu::BufferUsages::INDIRECT);
        Self {
            paths: buffer("waiting paths", Self::PATH * paths, none),
            hits: buffer("waiting hits", Self::HIT * paths, none),
            shadow_rays: buffer("waiting shadow rays", Self::SHADOW_RAY * paths, none),
            // Two lists that name paths, one for this round and one for the next.
            round: buffer("round", Self::ROUND + 2 * 4 * paths, none),
            count: gpu.bind_group("count", &count_layout(gpu), &[&workgroups]),
            workgroups,
        }
    }

    /// For how many paths there is room.
    fn room(&self) -> u32 {
        (self.paths.size() / Self::PATH) as u32
    }
}

/// Matches the first bind group in `count.wgsl`.
fn count_layout(gpu: &Gpu) -> wgpu::BindGroupLayout {
    gpu.device
        .create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("count"),
            entries: &storage_entries(0..1, false),
        })
}

/// Matches the second bind group in `paths.wgsl`.
fn path_layout(gpu: &Gpu) -> wgpu::BindGroupLayout {
    let mut entries = vec![uniform_entry(0), uniform_entry(1)];
    entries.extend(storage_entries(2..3, true));
    entries.extend(storage_entries(3..10, false));
    gpu.device
        .create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("paths"),
            entries: &entries,
        })
}

#[cfg(test)]
mod tests;
