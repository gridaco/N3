use std::ops::Range;

use super::Bounds;
use super::tables::{AttributeRow, ShapeRow, pack_direction};
use crate::gpu::{Gpu, Pool};
use crate::{Error, Shape};

/// The points, triangles and other values of every shape.
#[derive(Debug)]
pub(crate) struct Geometry {
    pub points: Pool<[f32; 4]>,
    pub triangles: Pool<[u32; 3]>,
    /// Normals and colors, in the packing `shaders/surface.wgsl` expects.
    pub words: Pool<u32>,
}

/// Where the parts of one shape are.
#[derive(Debug, Clone)]
pub(crate) struct Stored {
    pub points: Range<usize>,
    pub triangles: Range<usize>,
    normals: Range<usize>,
    colors: Range<usize>,
    pub(super) row: ShapeRow,
    pub(super) bounds: Bounds,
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
            points: Pool::new(gpu, "points", for_ray_hardware),
            triangles: Pool::new(gpu, "triangles", for_ray_hardware),
            words: Pool::new(gpu, "shape values", wgpu::BufferUsages::empty()),
        }
    }

    /// Takes a copy of a shape that was checked before.
    pub fn add(&mut self, gpu: &Gpu, shape: &Shape) -> Result<Stored, Error> {
        let mut stored = Stored {
            points: 0..0,
            triangles: 0..0,
            normals: 0..0,
            colors: 0..0,
            row: ShapeRow::EMPTY,
            bounds: Bounds::of_points(shape.points).expect("a checked shape has points"),
        };
        match self.store(gpu, shape, &mut stored) {
            Ok(()) => Ok(stored),
            Err(error) => {
                self.remove(stored);
                Err(error)
            }
        }
    }

    pub fn remove(&mut self, stored: Stored) {
        self.points.remove(stored.points);
        self.triangles.remove(stored.triangles);
        self.words.remove(stored.normals);
        self.words.remove(stored.colors);
    }

    fn store(&mut self, gpu: &Gpu, shape: &Shape, stored: &mut Stored) -> Result<(), Error> {
        let padded: Vec<[f32; 4]> = shape.points.iter().map(|p| p.extend(0.0).into()).collect();
        stored.points = self.points.add(gpu, &padded)?;
        stored.row.first_point = stored.points.start as u32;
        stored.triangles = self.triangles.add(gpu, shape.triangles)?;
        stored.row.first_triangle = stored.triangles.start as u32;
        if let Some(values) = &shape.normals {
            let packed: Vec<u32> = values
                .as_slice()
                .iter()
                .map(|n| pack_direction(*n))
                .collect();
            stored.normals = self.words.add(gpu, &packed)?;
            stored.row.normals = AttributeRow::new(stored.normals.start, values);
        }
        if let Some(values) = &shape.colors {
            let words = bytemuck::cast_slice(values.as_slice());
            stored.colors = self.words.add(gpu, words)?;
            stored.row.colors = AttributeRow::new(stored.colors.start, values);
        }
        Ok(())
    }
}
