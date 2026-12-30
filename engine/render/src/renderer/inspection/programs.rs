use super::WHAT;
use crate::Error;
use crate::gpu::{Gpu, shader_module, storage_entries, uniform_entry};

#[derive(Debug)]
pub(in crate::renderer) struct Programs {
    project: wgpu::ComputePipeline,
    layout: wgpu::BindGroupLayout,
    pub lines: wgpu::RenderPipeline,
    pub dots: wgpu::RenderPipeline,
    pub fill: wgpu::RenderPipeline,
}

pub(super) fn bind<const N: usize>(
    gpu: &Gpu,
    layout: &wgpu::BindGroupLayout,
    buffers: [&wgpu::Buffer; N],
) -> wgpu::BindGroup {
    let entries: Vec<_> = buffers
        .iter()
        .enumerate()
        .map(|(i, b)| wgpu::BindGroupEntry {
            binding: i as u32,
            resource: b.as_entire_binding(),
        })
        .collect();
    gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some(WHAT),
        layout,
        entries: &entries,
    })
}

impl Programs {
    pub fn new(gpu: &Gpu) -> Self {
        let device = &gpu.device;
        let hits = include_str!("../../shaders/first_hit.wgsl");
        let module = shader_module(
            device,
            WHAT,
            &[hits, include_str!("../../shaders/project_points.wgsl")],
        );
        let project = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
            label: Some(WHAT),
            layout: None,
            module: &module,
            entry_point: Some("project"),
            compilation_options: Default::default(),
            cache: None,
        });
        let shader = shader_module(
            device,
            WHAT,
            &[hits, include_str!("../../shaders/inspection.wgsl")],
        );
        let mut entries = vec![uniform_entry(0)];
        entries.extend(storage_entries(1..5, true));
        for entry in &mut entries {
            entry.visibility = wgpu::ShaderStages::VERTEX_FRAGMENT;
        }
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some(WHAT),
            entries: &entries,
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some(WHAT),
            bind_group_layouts: &[Some(&layout)],
            immediate_size: 0,
        });
        let pipeline = |entry| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(entry),
                layout: Some(&pipeline_layout),
                vertex: wgpu::VertexState {
                    module: &shader,
                    entry_point: Some(entry),
                    compilation_options: Default::default(),
                    buffers: &[],
                },
                fragment: Some(wgpu::FragmentState {
                    module: &shader,
                    entry_point: Some("feedback"),
                    compilation_options: Default::default(),
                    targets: &[Some(wgpu::ColorTargetState {
                        format: wgpu::TextureFormat::Rgba8Unorm,
                        blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                        write_mask: wgpu::ColorWrites::ALL,
                    })],
                }),
                primitive: Default::default(),
                depth_stencil: None,
                multisample: Default::default(),
                multiview_mask: None,
                cache: None,
            })
        };
        Self {
            project,
            layout,
            lines: pipeline("edge"),
            dots: pipeline("marker"),
            fill: pipeline("face"),
        }
    }

    pub fn project(
        &self,
        gpu: &Gpu,
        buffers: [&wgpu::Buffer; 4],
        width: u32,
        height: u32,
    ) -> Result<(), Error> {
        let mut commands = gpu.device.create_command_encoder(&Default::default());
        let group = bind(gpu, &self.project.get_bind_group_layout(0), buffers);
        {
            let mut pass = commands.begin_compute_pass(&Default::default());
            pass.set_pipeline(&self.project);
            pass.set_bind_group(0, &group, &[]);
            pass.dispatch_workgroups(width, height, 1);
        }
        gpu.submit(commands).map(drop)
    }

    pub fn bind(&self, gpu: &Gpu, buffers: [&wgpu::Buffer; 5]) -> wgpu::BindGroup {
        bind(gpu, &self.layout, buffers)
    }
}
