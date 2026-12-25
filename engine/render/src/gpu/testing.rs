//! Small shaders that answer questions, so tests can ask any shader function.

use std::sync::OnceLock;
use std::time::Duration;

use bytemuck::{AnyBitPattern, NoUninit};
use wgpu::util::DeviceExt;

use super::{Gpu, Needs, Stopwatch, shader_module, storage_entries};
use crate::RaySearch;

/// The ways of searching that tests go through. The ray hardware hung a computer once, so
/// it only takes part when asked for: `N3_TEST_RAY_HARDWARE=1 cargo test`.
pub(crate) fn searches() -> Vec<RaySearch> {
    let mut searches = vec![RaySearch::Software];
    if std::env::var_os("N3_TEST_RAY_HARDWARE").is_some() {
        searches.push(RaySearch::Hardware);
    }
    searches
}

/// One real device, shared by all tests so they do not each open their own.
pub(crate) fn test_gpu() -> Gpu {
    static GPU: OnceLock<Gpu> = OnceLock::new();
    GPU.get_or_init(|| open_gpu(|limits| limits)).clone()
}

/// Opens a device with the limits the renderer asks for, after `change` went over them.
pub(crate) fn open_gpu(change: impl FnOnce(wgpu::Limits) -> wgpu::Limits) -> Gpu {
    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
    let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
        power_preference: wgpu::PowerPreference::HighPerformance,
        ..Default::default()
    }))
    .expect("these tests need a graphics card");
    let hardware = searches().contains(&RaySearch::Hardware);
    let (search, experimental_features) = if hardware {
        // SAFETY: ray queries are the only experimental part we use. Whoever asks for
        // them accepts that they can hang the computer.
        let enabled = unsafe { wgpu::ExperimentalFeatures::enabled() };
        (RaySearch::Hardware, enabled)
    } else {
        (RaySearch::Software, wgpu::ExperimentalFeatures::disabled())
    };
    let needs = Needs::of(&adapter, search);
    let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
        label: Some("render tests"),
        required_features: needs.features,
        required_limits: change(needs.limits),
        experimental_features,
        ..Default::default()
    }))
    .expect("the graphics card refused what the renderer needs");
    Gpu::new(&device, &queue)
}

/// `WORK_SHADER` for threads that do not add up their work. There is no picture that could leave
/// out something either.
pub(crate) const LONELY_WORK_SHADER: &str = concat!(
    include_str!("../shaders/work.wgsl"),
    "fn share_work(work: u32, steps: u32) -> bool { return true; }\n",
    "fn is_object_left_out(object: u32) -> bool { return false; }\n",
    "fn is_light_left_out(light: u32) -> bool { return false; }\n",
);

/// How many questions one group of threads answers.
const GROUP: usize = 64;

const ASK: &str = "
@group(3) @binding(0) var<storage, read> questions: array<Question>;
@group(3) @binding(1) var<storage, read_write> answers: array<Answer>;

@compute @workgroup_size(64)
fn ask(@builtin(global_invocation_id) id: vec3u) {
    if id.x < arrayLength(&questions) {
        answers[id.x] = answer(questions[id.x]);
    }
}";

/// A card that is busy with one piece of work for about a second counts as hung, and the system
/// restarts it for every program. So pieces grow only until they take this long.
const PIECE: Duration = Duration::from_millis(5);

/// Asks the function `answer(question: Question) -> Answer` in `shader` every question.
/// The shader declares both types, and they match `Q` and `A`. A single answer has to be quick,
/// because nothing can split it.
///
/// `groups` are the bind groups 0 to 2, as far as the shader uses them, and `record` may add
/// commands in front.
pub(crate) fn ask<Q: NoUninit, A: AnyBitPattern>(
    gpu: &Gpu,
    shader: &[&str],
    groups: [Option<(&wgpu::BindGroupLayout, &wgpu::BindGroup)>; 3],
    record: impl FnOnce(&mut wgpu::CommandEncoder),
    questions: &[Q],
) -> Vec<A> {
    let parts: Vec<&str> = shader.iter().copied().chain([ASK]).collect();
    let device = &gpu.device;
    let module = shader_module(device, "ask", &parts);
    let mut entries = storage_entries(0..1, true);
    entries.extend(storage_entries(1..2, false));
    let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("ask"),
        entries: &entries,
    });
    let [a, b, c] = groups.map(|group| group.map(|(layout, _)| layout));
    let pipeline = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
        label: Some("ask"),
        layout: Some(
            &device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some("ask"),
                bind_group_layouts: &[a, b, c, Some(&layout)],
                immediate_size: 0,
            }),
        ),
        module: &module,
        entry_point: Some("ask"),
        compilation_options: Default::default(),
        cache: None,
    });
    let asked = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("questions"),
        contents: bytemuck::cast_slice(questions),
        usage: wgpu::BufferUsages::STORAGE,
    });
    let answers = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("answers"),
        size: size_of::<A>() as u64 * questions.len() as u64,
        usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC,
        mapped_at_creation: false,
    });
    let stopwatch = Stopwatch::new(gpu);
    let mut record = Some(record);
    let (mut first, mut count) = (0, GROUP);
    while first < questions.len() {
        count = count.min(questions.len() - first);
        let part = |buffer, item: usize| wgpu::BufferBinding {
            buffer,
            offset: (first * item) as u64,
            size: wgpu::BufferSize::new((count * item) as u64),
        };
        let parts = [part(&asked, size_of::<Q>()), part(&answers, size_of::<A>())];
        let entries = parts.map(wgpu::BindingResource::Buffer);
        let ours = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("ask"),
            layout: &layout,
            entries: &std::array::from_fn::<_, 2, _>(|i| wgpu::BindGroupEntry {
                binding: i as u32,
                resource: entries[i].clone(),
            }),
        });
        let mut encoder = device.create_command_encoder(&Default::default());
        if let Some(record) = record.take() {
            record(&mut encoder);
        }
        let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor {
            label: Some("ask"),
            timestamp_writes: stopwatch.on_pass(),
        });
        pass.set_pipeline(&pipeline);
        for (index, (_, group)) in (0..).zip(groups).filter_map(|(i, group)| Some((i, group?))) {
            pass.set_bind_group(index, group, &[]);
        }
        pass.set_bind_group(3, &ours, &[]);
        pass.dispatch_workgroups(count.div_ceil(GROUP) as u32, 1, 1);
        drop(pass);
        gpu.run(encoder).expect("the card did not answer");
        first += count;
        if stopwatch.time(gpu).is_some_and(|took| 2 * took < PIECE) {
            count *= 2;
        }
    }
    gpu.read(&answers).expect("the card did not answer")
}
