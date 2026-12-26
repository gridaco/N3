use crate::Error;
use crate::gpu::{Gpu, GrowingBuffer, storage_entries};
use crate::scene::{Geometry, Stored};

use super::{Placements, put, rows};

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
/// - The object list has no gaps, because wgpu counts objects without them
///   (gfx-rs/wgpu#10777). Hits report a number we give each object instead.
#[derive(Debug)]
pub(crate) struct Hardware {
    layout: wgpu::BindGroupLayout,
    shapes: Vec<Option<Shape>>,
    objects: wgpu::Tlas,
    capacity: usize,
    placed: GrowingBuffer<PlacedShape>,
    /// The points and triangles of all shapes.
    corners: [wgpu::Buffer; 2],
    /// The object list changed and is not built yet.
    stale: bool,
    /// Everything was placed the last time, and no shape has changed since then.
    is_known: bool,
}

#[derive(Debug)]
struct Shape {
    blas: wgpu::Blas,
    size: wgpu::BlasTriangleGeometrySizeDescriptor,
    first_point: u32,
    first_triangle: u32,
    built: bool,
}

/// Matches `PlacedShape` in `trace_hardware.wgsl`.
#[derive(Debug, Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
#[repr(C)]
struct PlacedShape {
    to_shape: [f32; 12],
    first_point: u32,
    first_triangle: u32,
    role: u32,
    padding: u32,
}

impl Hardware {
    pub fn new(gpu: &Gpu, layout: &wgpu::BindGroupLayout) -> Self {
        let capacity = 16;
        let placed = GrowingBuffer::new(gpu, "placed shapes", wgpu::BufferUsages::empty());
        // As long as nothing is placed, nobody looks for corners.
        let nothing = placed.buffer().clone();
        Self {
            layout: layout.clone(),
            shapes: Vec::new(),
            objects: object_list(gpu, capacity),
            capacity,
            placed,
            corners: [nothing.clone(), nothing],
            stale: true,
            is_known: false,
        }
    }

    pub fn set_shape(&mut self, gpu: &Gpu, index: u32, stored: &Stored) -> Result<(), Error> {
        let size = wgpu::BlasTriangleGeometrySizeDescriptor {
            vertex_format: wgpu::VertexFormat::Float32x3,
            vertex_count: stored.points.len() as u32,
            index_format: Some(wgpu::IndexFormat::Uint32),
            index_count: Some(stored.triangles.len() as u32 * 3),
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
        let shape = Shape {
            blas,
            size,
            first_point: stored.points.start as u32,
            first_triangle: stored.triangles.start as u32,
            built: false,
        };
        if put(&mut self.shapes, index, shape).is_some() {
            self.is_known = false;
        }
        Ok(())
    }

    pub fn remove_shape(&mut self, index: u32) {
        self.shapes[index as usize] = None;
    }

    pub fn build_again(&mut self) {
        for shape in self.shapes.iter_mut().flatten() {
            shape.built = false;
        }
        self.is_known = false;
    }

    /// The hardware takes all objects or none.
    pub fn place(
        &mut self,
        gpu: &Gpu,
        geometry: &Geometry,
        objects: &Placements,
        changed: Option<&[u32]>,
    ) -> Result<(), Error> {
        let is_known = std::mem::replace(&mut self.is_known, false);
        if !is_known || changed.is_none_or(|changed| !changed.is_empty()) {
            self.place_all(gpu, geometry, objects)?;
        }
        self.is_known = true;
        Ok(())
    }

    fn place_all(
        &mut self,
        gpu: &Gpu,
        geometry: &Geometry,
        objects: &Placements,
    ) -> Result<(), Error> {
        self.build_new_shapes(gpu, geometry)?;
        let count = objects.all().count();
        // A list that shrank is replaced as well, or its old end would stay visible.
        if count > self.capacity || self.objects.get().iter().flatten().count() > count {
            self.capacity = self.capacity.max(count.next_power_of_two());
            self.objects = object_list(gpu, self.capacity);
        }
        let mut placed: Vec<PlacedShape> = vec![bytemuck::Zeroable::zeroed(); objects.end as usize];
        for (slot, (number, object)) in objects.all().enumerate() {
            let shape = self.shapes[object.shape as usize].as_ref();
            let shape = shape.expect("placed shapes are not removed");
            placed[number as usize] = PlacedShape {
                to_shape: rows(&object.to_world.inverse()),
                first_point: shape.first_point,
                first_triangle: shape.first_triangle,
                role: object.role,
                padding: 0,
            };
            let mut instance =
                wgpu::TlasInstance::from_blas_transformed(&shape.blas, rows(&object.to_world));
            instance.custom_data = number;
            // The rays that see it are in the lowest bits. No ray has any of the others.
            instance.mask = object.role as u8;
            self.objects[slot] = Some(instance);
        }
        self.stale = true;
        self.corners = [geometry.points.buffer(), geometry.triangles.buffer()].map(Clone::clone);
        self.placed.replace(gpu, &placed)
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
            .flatten()
            .filter(|shape| !shape.built)
            .map(|shape| wgpu::BlasBuildEntry {
                blas: &shape.blas,
                geometry: wgpu::BlasGeometries::TriangleGeometries(vec![
                    wgpu::BlasTriangleGeometry {
                        size: &shape.size,
                        vertex_buffer: geometry.points.buffer(),
                        first_vertex: shape.first_point,
                        vertex_stride: size_of::<[f32; 4]>() as u64,
                        index_buffer: Some(geometry.triangles.buffer()),
                        first_index: Some(shape.first_triangle * 3),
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
        gpu.run(encoder)?;
        for shape in self.shapes.iter_mut().flatten() {
            shape.built = true;
        }
        Ok(())
    }

    pub fn bind_group(&self, gpu: &Gpu) -> wgpu::BindGroup {
        let [points, triangles] = &self.corners;
        let buffers = [self.placed.buffer(), points, triangles];
        let mut entries = vec![wgpu::BindGroupEntry {
            binding: 0,
            resource: self.objects.as_binding(),
        }];
        entries.extend(
            (1..)
                .zip(buffers)
                .map(|(binding, buffer)| wgpu::BindGroupEntry {
                    binding,
                    resource: buffer.as_entire_binding(),
                }),
        );
        gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("ray search"),
            layout: &self.layout,
            entries: &entries,
        })
    }
}

pub(super) fn layout(gpu: &Gpu) -> wgpu::BindGroupLayout {
    let mut entries = vec![wgpu::BindGroupLayoutEntry {
        binding: 0,
        visibility: wgpu::ShaderStages::COMPUTE,
        ty: wgpu::BindingType::AccelerationStructure {
            vertex_return: false,
        },
        count: None,
    }];
    entries.extend(storage_entries(1..4, true));
    gpu.device
        .create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("ray search"),
            entries: &entries,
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
