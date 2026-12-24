use crate::Error;
use crate::gpu::Gpu;
use crate::scene::{Geometry, ShapeRange};

use super::{Placement, rows};

/// Ray search by the graphics card, through wgpu's experimental ray queries.
///
/// Four wgpu 31 bugs on Metal shape this code:
/// - New shapes are built in a submission of their own, and we wait for it. wgpu's barrier
///   for them does nothing (gfx-rs/wgpu#9215), and Metal is not told that the object list
///   reads them, so the card would start on half-built shapes and drop the work.
/// - The object list is built in the same command buffer that first searches it. wgpu
///   keeps the shapes in the card's memory for a command buffer that binds the list,
///   but not for one that only builds it, and then the list comes out empty.
/// - Shapes are never built with a transform of their own (gfx-rs/wgpu#11430).
/// - The object list has no gaps, or hits would name the wrong object
///   (gfx-rs/wgpu#10777).
#[derive(Debug)]
pub(crate) struct Hardware {
    layout: wgpu::BindGroupLayout,
    shapes: Vec<Shape>,
    objects: wgpu::Tlas,
    capacity: usize,
    /// The object list changed and is not built yet.
    stale: bool,
}

#[derive(Debug)]
struct Shape {
    blas: wgpu::Blas,
    size: wgpu::BlasTriangleGeometrySizeDescriptor,
    range: ShapeRange,
    built: bool,
}

impl Hardware {
    pub fn new(gpu: &Gpu, layout: &wgpu::BindGroupLayout) -> Self {
        let capacity = 16;
        Self {
            layout: layout.clone(),
            shapes: Vec::new(),
            objects: object_list(gpu, capacity),
            capacity,
            stale: true,
        }
    }

    pub fn add_shape(&mut self, gpu: &Gpu, range: ShapeRange) -> Result<(), Error> {
        let size = wgpu::BlasTriangleGeometrySizeDescriptor {
            vertex_format: wgpu::VertexFormat::Float32x3,
            vertex_count: range.points,
            index_format: Some(wgpu::IndexFormat::Uint32),
            index_count: Some(range.triangles * 3),
            flags: wgpu::AccelerationStructureGeometryFlags::OPAQUE,
        };
        let blas = gpu.checked("a shape to search", || {
            gpu.device.create_blas(
                &wgpu::CreateBlasDescriptor {
                    label: Some("shape"),
                    flags: wgpu::AccelerationStructureFlags::PREFER_FAST_TRACE,
                    update_mode: wgpu::AccelerationStructureUpdateMode::Build,
                },
                wgpu::BlasGeometrySizeDescriptors::Triangles {
                    descriptors: vec![size.clone()],
                },
            )
        })?;
        self.shapes.push(Shape {
            blas,
            size,
            range,
            built: false,
        });
        Ok(())
    }

    pub fn place(
        &mut self,
        gpu: &Gpu,
        geometry: &Geometry,
        objects: &[Placement],
    ) -> Result<(), Error> {
        self.build_new_shapes(gpu, geometry)?;
        // A list that shrank is replaced as well, or its old end would stay visible.
        if objects.len() > self.capacity
            || self.objects.get().iter().flatten().count() > objects.len()
        {
            self.capacity = self.capacity.max(objects.len().next_power_of_two());
            self.objects = object_list(gpu, self.capacity);
        }
        for (slot, object) in objects.iter().enumerate() {
            self.objects[slot] = Some(wgpu::TlasInstance::from_blas_transformed(
                &self.shapes[object.shape].blas,
                rows(&object.to_world),
            ));
        }
        self.stale = true;
        Ok(())
    }

    /// Has to be followed by a pass that searches, in the same encoder.
    pub fn record_changes(&mut self, encoder: &mut wgpu::CommandEncoder) {
        if self.stale {
            encoder.build_acceleration_structures([], [&self.objects]);
            self.stale = false;
        }
    }

    fn build_new_shapes(&mut self, gpu: &Gpu, geometry: &Geometry) -> Result<(), Error> {
        let entries: Vec<_> = self
            .shapes
            .iter()
            .filter(|shape| !shape.built)
            .map(|shape| wgpu::BlasBuildEntry {
                blas: &shape.blas,
                geometry: wgpu::BlasGeometries::TriangleGeometries(vec![
                    wgpu::BlasTriangleGeometry {
                        size: &shape.size,
                        vertex_buffer: geometry.points.buffer(),
                        first_vertex: shape.range.first_point,
                        vertex_stride: size_of::<[f32; 4]>() as u64,
                        index_buffer: Some(geometry.triangles.buffer()),
                        first_index: Some(shape.range.first_triangle * 3),
                        transform_buffer: None,
                        transform_buffer_offset: None,
                    },
                ]),
            })
            .collect();
        if entries.is_empty() {
            return Ok(());
        }
        let mut encoder = gpu.device.create_command_encoder(&Default::default());
        encoder.build_acceleration_structures(&entries, []);
        gpu.submit_and_wait(encoder)?;
        for shape in &mut self.shapes {
            shape.built = true;
        }
        Ok(())
    }

    pub fn bind_group(&self, gpu: &Gpu) -> wgpu::BindGroup {
        gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("ray search"),
            layout: &self.layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: self.objects.as_binding(),
            }],
        })
    }
}

pub(super) fn layout(gpu: &Gpu) -> wgpu::BindGroupLayout {
    gpu.device
        .create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("ray search"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::COMPUTE,
                ty: wgpu::BindingType::AccelerationStructure {
                    vertex_return: false,
                },
                count: None,
            }],
        })
}

fn object_list(gpu: &Gpu, capacity: usize) -> wgpu::Tlas {
    gpu.device.create_tlas(&wgpu::CreateTlasDescriptor {
        label: Some("placed objects"),
        max_instances: capacity as u32,
        flags: wgpu::AccelerationStructureFlags::PREFER_FAST_TRACE,
        update_mode: wgpu::AccelerationStructureUpdateMode::Build,
    })
}
