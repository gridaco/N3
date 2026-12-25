use glam::{UVec2, uvec2};

use crate::Error;
use crate::gpu::{Gpu, shader_module, uniform_entry};

/// A table has at most so many cells from one pole to the other. Each is as high as a third
/// of the real sun then.
const MOST_ROWS: u32 = 1024;

/// For every way to face there is another table, and these are their numbers. `facings.wgsl` has
/// the same ones, and tells what they mean.
const FACINGS: u32 = 33;
const TABLE: u32 = 8;
const TABLE_LEVELS: u32 = 4;

/// So many pixels one piece of work may read. That takes the card about a millisecond.
const MOST_READS: u32 = 1 << 23;

/// What shaders need for choosing a direction of a sky with a picture. All of it is on textures.
#[derive(Debug, Clone, Copy)]
pub(crate) struct SkyTables<T> {
    /// How much light comes from each direction.
    pub chances: T,
    /// How often surfaces should choose each part of the sky, for every way to face.
    pub facings: T,
}

/// Makes [`SkyTables`]. `chances.wgsl` tells how.
#[derive(Debug)]
pub(super) struct Chances {
    layout: wgpu::BindGroupLayout,
    weigh: wgpu::ComputePipeline,
    weigh_for_surfaces: wgpu::ComputePipeline,
    add_up: wgpu::ComputePipeline,
}

impl Chances {
    pub fn new(gpu: &Gpu) -> Self {
        let device = &gpu.device;
        let texture = |binding, ty| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::COMPUTE,
            ty,
            count: None,
        };
        let source = wgpu::BindingType::Texture {
            sample_type: wgpu::TextureSampleType::Float { filterable: false },
            view_dimension: wgpu::TextureViewDimension::D2,
            multisampled: false,
        };
        let level = wgpu::BindingType::StorageTexture {
            access: wgpu::StorageTextureAccess::WriteOnly,
            format: FORMAT,
            view_dimension: wgpu::TextureViewDimension::D2,
        };
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("chances"),
            entries: &[texture(0, source), texture(1, level), uniform_entry(2)],
        });
        let module = shader_module(
            device,
            "chances",
            &[
                include_str!("../shaders/octahedron.wgsl"),
                include_str!("../shaders/facings.wgsl"),
                include_str!("../shaders/chances.wgsl"),
            ],
        );
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("chances"),
            bind_group_layouts: &[Some(&layout)],
            immediate_size: 0,
        });
        let step = |entry| {
            device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
                label: Some(entry),
                layout: Some(&pipeline_layout),
                module: &module,
                entry_point: Some(entry),
                compilation_options: Default::default(),
                cache: None,
            })
        };
        Self {
            weigh: step("weigh"),
            weigh_for_surfaces: step("weigh_for_surfaces"),
            add_up: step("add_up"),
            layout,
        }
    }

    /// Makes the tables for a picture. Does not wait for the card.
    pub fn of(
        &self,
        gpu: &Gpu,
        picture: &wgpu::TextureView,
    ) -> Result<SkyTables<wgpu::TextureView>, Error> {
        let picture_size = picture.texture().size();
        let picture_size = uvec2(picture_size.width, picture_size.height);
        let rows = rows_for(picture_size);
        // Each pixel has four cells, and there are twice as many longitudes as latitudes.
        let size = uvec2(rows, rows / 2);
        let chances = texture_with(gpu, "chances", size, size.x.ilog2() + 1);
        let first_level = level_of(&chances, 0);
        let strip = rows_at_once(picture_size, size);
        for first_row in (0..size.y).step_by(strip as usize) {
            let group = self.bind(gpu, picture, &first_level, first_row);
            let rows = strip.min(size.y - first_row);
            self.submit(gpu, &self.weigh, [(group, in_groups(uvec2(size.x, rows)))])?;
        }
        self.add_up(gpu, &chances)?;

        // So fine that there are sixteen cells for each part of the sky, if the picture is.
        let fine = (size.y / (4 * TABLE)).max(1).ilog2();
        let ways = FACINGS * uvec2(1, 2);
        let facings = texture_with(gpu, "facings", ways * uvec2(2 * TABLE, TABLE), TABLE_LEVELS);
        let group = self.bind(gpu, &level_of(&chances, fine), &level_of(&facings, 0), 0);
        self.submit(gpu, &self.weigh_for_surfaces, [(group, ways)])?;
        self.add_up(gpu, &facings)?;

        Ok(SkyTables {
            chances: chances.create_view(&Default::default()),
            facings: facings.create_view(&Default::default()),
        })
    }

    /// Makes the other levels from the first one. All of them together are smaller.
    fn add_up(&self, gpu: &Gpu, table: &wgpu::Texture) -> Result<(), Error> {
        let size = uvec2(table.width(), table.height());
        let sums = (1..table.mip_level_count()).map(|to| {
            let group = self.bind(gpu, &level_of(table, to - 1), &level_of(table, to), 0);
            (group, in_groups((size >> to).max(UVec2::ONE)))
        });
        self.submit(gpu, &self.add_up, sums)
    }

    fn bind(
        &self,
        gpu: &Gpu,
        source: &wgpu::TextureView,
        level: &wgpu::TextureView,
        first_row: u32,
    ) -> wgpu::BindGroup {
        // Uniform buffers come in steps of 16 bytes.
        let content = [first_row, 0, 0, 0];
        let strip = gpu.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("strip"),
            size: size_of_val(&content) as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        gpu.write(&strip, 0, bytemuck::bytes_of(&content));
        let entry = |binding, resource| wgpu::BindGroupEntry { binding, resource };
        gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("chances"),
            layout: &self.layout,
            entries: &[
                entry(0, wgpu::BindingResource::TextureView(source)),
                entry(1, wgpu::BindingResource::TextureView(level)),
                entry(2, strip.as_entire_binding()),
            ],
        })
    }

    /// Runs a step for each of these, one after the other, in so many groups of threads.
    fn submit(
        &self,
        gpu: &Gpu,
        step: &wgpu::ComputePipeline,
        all: impl IntoIterator<Item = (wgpu::BindGroup, UVec2)>,
    ) -> Result<(), Error> {
        let step = step.clone();
        let all: Vec<_> = all.into_iter().collect();
        gpu.send(move |encoder| {
            let mut pass = encoder.begin_compute_pass(&Default::default());
            pass.set_pipeline(&step);
            for (bound, groups) in &all {
                pass.set_bind_group(0, bound, &[]);
                pass.dispatch_workgroups(groups.x, groups.y, 1);
            }
        });
        // Not together with the next step, so that each piece of work stays short.
        gpu.hand_in()
    }
}

const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba32Float;

fn texture_with(gpu: &Gpu, label: &str, size: UVec2, levels: u32) -> wgpu::Texture {
    gpu.device.create_texture(&wgpu::TextureDescriptor {
        label: Some(label),
        size: wgpu::Extent3d {
            width: size.x,
            height: size.y,
            depth_or_array_layers: 1,
        },
        mip_level_count: levels,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: FORMAT,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::STORAGE_BINDING,
        view_formats: &[],
        texture_binding_view_dimension: None,
    })
}

fn level_of(texture: &wgpu::Texture, level: u32) -> wgpu::TextureView {
    texture.create_view(&wgpu::TextureViewDescriptor {
        base_mip_level: level,
        mip_level_count: Some(1),
        ..Default::default()
    })
}

/// How many pixels most groups of `chances.wgsl` work on, along each side.
const GROUP: u32 = 8;

fn in_groups(pixels: UVec2) -> UVec2 {
    pixels.map(|side| side.div_ceil(GROUP))
}

/// How many cells from pole to pole do a picture justice. Two for each pixel, because next to
/// the sun a pixel is much brighter on one side than on the other.
fn rows_for(picture: UVec2) -> u32 {
    let rows = 2 * picture.y.max(picture.x.div_ceil(2));
    rows.clamp(2 * TABLE, MOST_ROWS).next_power_of_two()
}

/// How many rows of the first level can be done in one short piece of work.
fn rows_at_once(picture: UVec2, first_level: UVec2) -> u32 {
    let cells = 2 * first_level;
    // The pixels a cell may touch, with one more on each side.
    let touched = picture.as_vec2() / cells.as_vec2();
    let touched = touched.ceil().as_uvec2() + 2;
    let reads = 4 * first_level.x * touched.element_product();
    (MOST_READS / reads).max(1).next_multiple_of(GROUP)
}
