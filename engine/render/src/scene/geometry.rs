use std::ops::Range;

use super::Bounds;
use super::names::Names;
use super::tables::{NamedRow, ShapeRow, pack_direction};
use crate::gpu::{Gpu, Pool};
use crate::{Error, Shape};

/// The points, triangles and other values of every shape.
#[derive(Debug)]
pub(crate) struct Geometry {
    pub points: Pool<[f32; 4]>,
    pub triangles: Pool<[u32; 3]>,
    /// Normals and named values, in the packing `shaders/surface.wgsl` expects.
    pub words: Pool<u32>,
    /// Those of the named values.
    pub(super) names: Names,
}

/// Where the parts of one shape are.
#[derive(Debug, Clone)]
pub(crate) struct Stored {
    pub points: Range<usize>,
    pub triangles: Range<usize>,
    words: Range<usize>,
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
            names: Names::default(),
        }
    }

    /// Takes a copy of a shape that was checked before.
    pub fn add(&mut self, gpu: &Gpu, shape: &Shape) -> Result<Stored, Error> {
        let mut stored = Stored {
            points: 0..0,
            triangles: 0..0,
            words: 0..0,
            row: bytemuck::Zeroable::zeroed(),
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
        self.words.remove(stored.words);
    }

    fn store(&mut self, gpu: &Gpu, shape: &Shape, stored: &mut Stored) -> Result<(), Error> {
        let padded: Vec<[f32; 4]> = shape.points.iter().map(|p| p.extend(0.0).into()).collect();
        stored.points = self.points.add(gpu, &padded)?;
        stored.row.first_point = stored.points.start as u32;
        stored.triangles = self.triangles.add(gpu, shape.triangles)?;
        stored.row.first_triangle = stored.triangles.start as u32;

        // The normals, then a list of the named values, then these themselves.
        let mut words: Vec<u32> = Vec::new();
        if let Some(normals) = &shape.normals {
            words.extend(normals.as_slice().iter().copied().map(pack_direction));
            stored.row.normals_spread = normals.spread();
        }
        let list = words.len();
        let named = shape.named.len();
        let values = list + named * size_of::<NamedRow>() / size_of::<u32>();
        let len = shape.named.iter().map(|(_, values)| values.numbers().len());
        stored.words = self.words.make_room(gpu, values + len.sum::<usize>())?;
        let start = stored.words.start;
        let mut first_word = start + values;
        for (name, values) in shape.named {
            let row = NamedRow {
                name: self.names.number_of(name),
                first_word: first_word as u32,
                spread_and_width: values.spread() | (values.width() as u32) << 8,
            };
            words.extend_from_slice(bytemuck::cast_slice(&[row]));
            first_word += values.numbers().len();
        }
        for (_, values) in shape.named {
            words.extend_from_slice(bytemuck::cast_slice(values.numbers()));
        }
        self.words.write(gpu, start, &words);
        stored.row.first_normal = start as u32;
        stored.row.first_named = (start + list) as u32;
        stored.row.named_count = named as u32;
        Ok(())
    }
}
