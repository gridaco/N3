//! Small shaders that answer questions, so tests can ask any shader function.

use std::sync::OnceLock;

use bytemuck::{AnyBitPattern, NoUninit};
use wgpu::util::DeviceExt;

use super::{Gpu, Needs, shader_module, storage_entries};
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

/// Asks the function `answer(question: Question) -> Answer` in `shader` every question.
/// The shader declares both types, and they match `Q` and `A`.
///
/// `before` holds the bind groups the shader uses besides, from group 0 on, and `record`
/// may add commands in front.
pub(crate) fn ask<Q: NoUninit, A: AnyBitPattern>(
    gpu: &Gpu,
    shader: &[&str],
    before: &[(&wgpu::BindGroupLayout, &wgpu::BindGroup)],
    record: impl FnOnce(&mut wgpu::CommandEncoder),
    questions: &[Q],
) -> Vec<A> {
    let group = before.len();
    let entry = format!(
        "
@group({group}) @binding(0) var<storage, read> questions: array<Question>;
@group({group}) @binding(1) var<storage, read_write> answers: array<Answer>;

@compute @workgroup_size(64)
fn ask(@builtin(global_invocation_id) id: vec3u) {{
    if id.x < arrayLength(&questions) {{
        answers[id.x] = answer(questions[id.x]);
    }}
}}"
    );
    let parts: Vec<&str> = shader.iter().copied().chain([entry.as_str()]).collect();
    let device = &gpu.device;
    let module = shader_module(device, "ask", &parts);
    let mut entries = storage_entries(0..1, true);
    entries.extend(storage_entries(1..2, false));
    let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("ask"),
        entries: &entries,
    });
    let layouts: Vec<_> = before
        .iter()
        .map(|(layout, _)| Some(*layout))
        .chain([Some(&layout)])
        .collect();
    let pipeline = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
        label: Some("ask"),
        layout: Some(
            &device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some("ask"),
                bind_group_layouts: &layouts,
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
    let ours = gpu.bind_group("ask", &layout, &[&asked, &answers]);
    let mut encoder = device.create_command_encoder(&Default::default());
    record(&mut encoder);
    {
        let mut pass = encoder.begin_compute_pass(&Default::default());
        pass.set_pipeline(&pipeline);
        for (index, (_, group)) in before.iter().enumerate() {
            pass.set_bind_group(index as u32, *group, &[]);
        }
        pass.set_bind_group(group as u32, &ours, &[]);
        pass.dispatch_workgroups(questions.len().div_ceil(64) as u32, 1, 1);
    }
    gpu.queue.submit([encoder.finish()]);
    gpu.read(&answers).expect("the card did not answer")
}
