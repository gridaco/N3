use glam::Vec3;

use crate::Error;
use crate::gpu::{Gpu, GrowingBuffer};

/// The points, triangles and other values of every shape, one shape after the other.
#[derive(Debug)]
pub(crate) struct Geometry {
    pub points: GrowingBuffer<[f32; 4]>,
    pub triangles: GrowingBuffer<[u32; 3]>,
    /// Normals and colors, in the packing `shaders/surface.wgsl` expects.
    pub words: GrowingBuffer<u32>,
}

/// Where one shape's points and triangles are.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct ShapeRange {
    pub first_point: u32,
    pub points: u32,
    pub first_triangle: u32,
    pub triangles: u32,
}

impl Geometry {
    pub fn new(gpu: &Gpu) -> Self {
        let for_ray_hardware = if gpu
            .device
            .features()
            .contains(wgpu::Features::EXPERIMENTAL_RAY_QUERY)
        {
            wgpu::BufferUsages::BLAS_INPUT
        } else {
            wgpu::BufferUsages::empty()
        };
        Self {
            points: GrowingBuffer::new(gpu, "points", for_ray_hardware),
            triangles: GrowingBuffer::new(gpu, "triangles", for_ray_hardware),
            words: GrowingBuffer::new(gpu, "shape values", wgpu::BufferUsages::empty()),
        }
    }

    pub fn add(
        &mut self,
        gpu: &Gpu,
        points: &[Vec3],
        triangles: &[[u32; 3]],
    ) -> Result<ShapeRange, Error> {
        let padded: Vec<[f32; 4]> = points.iter().map(|p| p.extend(0.0).into()).collect();
        Ok(ShapeRange {
            first_point: self.points.extend(gpu, &padded)? as u32,
            points: points.len() as u32,
            first_triangle: self.triangles.extend(gpu, triangles)? as u32,
            triangles: triangles.len() as u32,
        })
    }
}
