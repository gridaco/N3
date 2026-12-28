use std::ops::Range;

use glam::{Vec3, Vec4};

use super::Bounds;
use super::light::tree::{Glow, LightNode, LightTree, Source};
use super::names::Names;
use super::past::{Moment, Past};
use super::tables::{NamedRow, ShapeRow, pack_direction};
use crate::gpu::{Gpu, Pool};
use crate::{Curves, Error, NamedValues, Shape, Values};

/// The points, triangles and other values of every shape.
#[derive(Debug)]
pub(crate) struct Geometry {
    pub points: Pool<[f32; 4]>,
    pub triangles: Pool<[u32; 3]>,
    /// Normals and named values, in the packing `shaders/surface.wgsl` expects.
    pub words: Pool<u32>,
    /// Those of the named values.
    pub(super) names: Names,
    /// The trees that surfaces choose lights from: one over all lights in the scene, and one over
    /// the triangles of each shape that glows.
    pub(super) light_nodes: Pool<LightNode>,
    /// Points that no shape has any more.
    past: Past<Range<usize>>,
}

/// Where the parts of one shape are.
#[derive(Debug, Clone)]
pub(crate) struct Stored {
    /// The moment when it came.
    since: u64,
    pub points: Range<usize>,
    pub triangles: Range<usize>,
    words: Range<usize>,
    light_nodes: Range<usize>,
    pub(super) row: ShapeRow,
    pub(super) bounds: Bounds,
    /// Known as soon as there is a tree over its triangles.
    pub(super) glow: Option<Glow>,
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
            light_nodes: Pool::new(gpu, "light trees", wgpu::BufferUsages::empty()),
            past: Past::default(),
        }
    }

    /// Takes a copy of a shape that was checked before.
    pub fn add(&mut self, gpu: &Gpu, shape: &Shape) -> Result<Stored, Error> {
        let bounds = Bounds::of_points(shape.points).expect("a checked shape has points");
        let padded: Vec<[f32; 4]> = shape.points.iter().map(|p| p.extend(0.0).into()).collect();
        self.add_with(bounds, |this, stored| {
            stored.triangles = this.triangles.add(gpu, shape.triangles)?;
            stored.row.first_triangle = stored.triangles.start as u32;
            this.store(gpu, stored, &padded, shape.normals.as_ref(), shape.named)
        })
    }

    pub fn add_curves(&mut self, gpu: &Gpu, curves: &Curves) -> Result<Stored, Error> {
        // The fourth number of a point was padding. Keep the radius there, also for ray search.
        let points: Vec<[f32; 4]> = curves
            .points
            .iter()
            .zip(curves.radii)
            .map(|(&point, &radius)| point.extend(radius).into())
            .collect();
        let bounds = curves
            .points
            .iter()
            .zip(curves.radii)
            .map(|(p, &r)| Bounds {
                low: p.as_dvec3() - f64::from(r),
                high: p.as_dvec3() + f64::from(r),
            })
            .reduce(Bounds::and)
            .expect("checked curves have points");
        self.add_with(bounds, |this, stored| {
            this.store(gpu, stored, &points, None, curves.named)
        })
    }

    fn add_with(
        &mut self,
        bounds: Bounds,
        write: impl FnOnce(&mut Self, &mut Stored) -> Result<(), Error>,
    ) -> Result<Stored, Error> {
        for points in self.past.let_go() {
            self.points.remove(points);
        }
        let mut stored = Stored {
            since: **self.past.now(),
            points: 0..0,
            triangles: 0..0,
            words: 0..0,
            light_nodes: 0..0,
            row: bytemuck::Zeroable::zeroed(),
            bounds,
            glow: None,
        };
        match write(self, &mut stored) {
            Ok(()) => Ok(stored),
            Err(error) => {
                self.remove(stored);
                Err(error)
            }
        }
    }

    /// For a picture that shows the shapes as they are now. As long as it holds on to this, their
    /// points stay where they are.
    pub fn moment(&self) -> Moment {
        self.past.now().clone()
    }

    pub fn remove(&mut self, stored: Stored) {
        if let Some(points) = self.past.keep(stored.since, stored.points) {
            self.points.remove(points);
        }
        self.triangles.remove(stored.triangles);
        self.words.remove(stored.words);
        self.light_nodes.remove(stored.light_nodes);
    }

    /// The points of some shapes, one shape behind the other, and their triangles. Waits for the
    /// card.
    pub(super) fn read<'a>(
        &self,
        gpu: &Gpu,
        shapes: impl Iterator<Item = &'a Stored> + Clone,
    ) -> Result<(Vec<Vec3>, Vec<[u32; 3]>), Error> {
        let points = shapes.clone().map(|shape| &shape.points);
        let points = self.points.read(gpu, points)?.into_iter();
        let points = points.map(|point| Vec4::from(point).truncate()).collect();
        let triangles = shapes.map(|shape| &shape.triangles);
        Ok((points, self.triangles.read(gpu, triangles)?))
    }

    /// Makes a tree of lights over the triangles of a shape.
    pub(super) fn grow_light_tree(
        &mut self,
        gpu: &Gpu,
        stored: &mut Stored,
        points: &[Vec3],
        triangles: &[[u32; 3]],
    ) -> Result<(), Error> {
        let corners = |triangle: &[u32; 3]| triangle.map(|point| points[point as usize]);
        let sources = (0..).zip(triangles);
        let sources =
            sources.map(|(number, triangle)| Source::of_triangle(corners(triangle), number));
        let tree = LightTree::over(sources.collect());
        stored.light_nodes = self.light_nodes.make_room(gpu, tree.nodes.len())?;
        let Range { start, end } = stored.light_nodes;
        self.light_nodes.write(gpu, start, &tree.after(start).nodes);
        stored.row.light_nodes = [start as u32, end as u32];
        stored.glow = Some(Glow::of(triangles.iter().map(corners)));
        Ok(())
    }

    fn store(
        &mut self,
        gpu: &Gpu,
        stored: &mut Stored,
        points: &[[f32; 4]],
        normals: Option<&Values<Vec3>>,
        named_values: &[(&str, NamedValues)],
    ) -> Result<(), Error> {
        stored.points = self.points.add(gpu, points)?;
        stored.row.first_point = stored.points.start as u32;
        stored.row.point_count = stored.points.len() as u32;

        // The normals, then a list of the named values, then these themselves.
        let mut words: Vec<u32> = Vec::new();
        if let Some(normals) = normals {
            words.extend(normals.as_slice().iter().copied().map(pack_direction));
            stored.row.normals_spread = normals.spread();
        }
        let list = words.len();
        let named = named_values.len();
        let values = list + named * size_of::<NamedRow>() / size_of::<u32>();
        let len = named_values
            .iter()
            .map(|(_, values)| values.numbers().len());
        stored.words = self.words.make_room(gpu, values + len.sum::<usize>())?;
        let start = stored.words.start;
        let mut first_word = start + values;
        for (name, values) in named_values {
            let row = NamedRow {
                name: self.names.number_of(name),
                first_word: first_word as u32,
                spread_and_width: values.spread() | (values.width() as u32) << 8,
            };
            words.extend_from_slice(bytemuck::cast_slice(&[row]));
            first_word += values.numbers().len();
        }
        for (_, values) in named_values {
            words.extend_from_slice(bytemuck::cast_slice(values.numbers()));
        }
        self.words.write(gpu, start, &words);
        stored.row.first_normal = start as u32;
        stored.row.first_named = (start + list) as u32;
        stored.row.named_count = named as u32;
        Ok(())
    }
}
