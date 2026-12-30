//! Display the picture's first surface without materials. This does not ask
//! the path tracer for guides, which can follow glass and mirrors.

use glam::{Mat4, UVec2, Vec3};

use super::{Gpu, Picture, Projection, Renderer, data};
use crate::{Error, gpu::shader_module};

/// The starting point for inspection overlays. Wireframe leaves a faint
/// silhouette so that objects without a control mesh are still visible.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Shading {
    #[default]
    Rendered,
    Solid,
    Wireframe,
}

/// A grid on the plane through the world origin spanned by two perpendicular
/// unit vectors. Spacing between major lines is in meters.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Grid {
    pub axes: [Vec3; 2],
    pub spacing: f32,
}

/// Draws views of a picture's depth into the same transparent RGBA8Unorm
/// attachment as [`crate::Inspection`]. No scene or camera changes.
#[derive(Debug)]
pub struct InspectionView {
    gpu: Gpu,
    pipeline: wgpu::RenderPipeline,
}

#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
#[repr(C)]
struct View {
    to_world: [[f32; 4]; 4],
    low: [f32; 2],
    high: [f32; 2],
    image: [u32; 2],
    target: [u32; 2],
    parallel: u32,
    shading: u32,
    near: f32,
    far: f32,
    first: [f32; 3],
    spacing: f32,
    second: [f32; 3],
    scale: f32,
}

impl Renderer {
    /// Prepare once, on first request for neutral shading or a grid.
    pub fn inspection_view(&self) -> Result<InspectionView, Error> {
        let gpu = &self.gpu;
        let label = "inspect first surface";
        gpu.checked(label, || {
            let shader = shader_module(
                &gpu.device,
                label,
                &[
                    include_str!("../../shaders/first_hit.wgsl"),
                    include_str!("../../shaders/inspect_view.wgsl"),
                ],
            );
            let pipeline = gpu
                .device
                .create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                    label: Some(label),
                    layout: None,
                    vertex: wgpu::VertexState {
                        module: &shader,
                        entry_point: Some("cover"),
                        compilation_options: Default::default(),
                        buffers: &[],
                    },
                    fragment: Some(wgpu::FragmentState {
                        module: &shader,
                        entry_point: Some("show"),
                        compilation_options: Default::default(),
                        targets: &[Some(wgpu::ColorTargetState {
                            format: wgpu::TextureFormat::Rgba8Unorm,
                            blend: None,
                            write_mask: wgpu::ColorWrites::ALL,
                        })],
                    }),
                    primitive: Default::default(),
                    depth_stencil: None,
                    multisample: Default::default(),
                    multiview_mask: None,
                    cache: None,
                });
            InspectionView {
                gpu: gpu.clone(),
                pipeline,
            }
        })
    }
}

impl InspectionView {
    /// Paint before drawing any control polygons. In Rendered mode only
    /// the grid has coverage. Size is the attachment size in physical pixels.
    pub fn paint(
        &self,
        picture: &Picture,
        size: UVec2,
        pixels_per_point: f32,
        shading: Shading,
        grid: Option<Grid>,
        pass: &mut wgpu::RenderPass,
    ) {
        if !picture.is_from(&self.gpu) || picture.samples() == 0 || size.min_element() == 0 {
            return;
        }
        let camera = picture.camera();
        let grid = grid.unwrap_or(Grid {
            axes: [Vec3::X, Vec3::Z],
            spacing: 0.,
        });
        let row = View {
            to_world: Mat4::from(camera.to_world.as_affine3()).to_cols_array_2d(),
            low: camera.window_low.into(),
            high: camera.window_high.into(),
            image: picture.size().into(),
            target: size.into(),
            parallel: (camera.projection == Projection::Parallel).into(),
            shading: match shading {
                Shading::Rendered => 0,
                Shading::Solid => 1,
                Shading::Wireframe => 2,
            },
            near: camera.near.max(0.),
            far: camera.far,
            first: grid.axes[0].into(),
            spacing: grid.spacing,
            second: grid.axes[1].into(),
            scale: pixels_per_point,
        };
        let uniform = data(&self.gpu, &[row], wgpu::BufferUsages::UNIFORM);
        let layout = self.pipeline.get_bind_group_layout(0);
        let group = super::programs::bind(&self.gpu, &layout, [&uniform, picture.first_hits()]);
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(0, &group, &[]);
        pass.draw(0..3, 0..1);
    }
}
