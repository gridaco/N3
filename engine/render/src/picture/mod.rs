//! A picture that gets better the longer it is drawn.

mod pace;
mod receipts;
mod tiles;

use std::ops::Range;
use std::time::Duration;

use bytemuck::AnyBitPattern;
use glam::{Affine3A, DVec3, UVec2, Vec3};

use crate::gpu::Gpu;
use crate::scene::Key;
use crate::trace::rows;
use crate::{Camera, Error, LightId, ObjectId, Projection};

pub(crate) use pace::FULL_LOAD;
use pace::{MOST_PATHS, Pace};
use receipts::{Receipts, Ticket};
use tiles::{CELLS_PER_TILE, step_between, tiles_in};

/// A picture of a scene, on the graphics card. Every sample makes it less noisy.
///
/// A changed camera, setting or scene starts it over.
#[derive(Debug)]
pub struct Picture {
    gpu: Gpu,
    size: UVec2,
    camera: Camera,
    bounces: u32,
    seed: u32,

    view: wgpu::Buffer,
    slice: wgpu::Buffer,
    film: wgpu::Buffer,
    first_hits: wgpu::Buffer,
    size_on_card: wgpu::Buffer,

    /// The scene's version the samples so far belong to.
    scene: Option<u64>,
    samples: u32,
    next_cell: u32,

    pace: Pace,
    receipts: Receipts,
}

/// What the middle of a pixel shows. What is only partly there counts when it hides more than
/// half of what is behind it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FirstHit {
    /// Meters straight ahead of the camera, not along the line of sight. [`f32::MAX`] for a
    /// sun, and where nothing is met.
    pub depth: f32,
    pub seen: Option<Seen>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Seen {
    Object(ObjectId),
    Light(LightId),
}

/// Light that bounced this often carries nothing any more, except between surfaces that
/// swallow almost none. And every bounce takes the card some time, even when no path is
/// left.
const MOST_BOUNCES: u32 = 128;

/// Beyond this, adding one more sample to the sum would round off too much of it.
const MOST_SAMPLES: u32 = 1 << 16;

pub(crate) const FIRST_HIT_SHADER: &str = include_str!("../shaders/first_hit.wgsl");

impl FirstHit {
    /// The size of `FirstHit` in the shader.
    const BYTES: u64 = 16;

    fn new([depth, kind, index, serial]: [u32; 4]) -> Self {
        let name = Key { index, serial };
        Self {
            depth: f32::from_bits(depth),
            seen: match kind {
                1 => Some(Seen::Object(ObjectId(name))),
                2 => Some(Seen::Light(LightId(name))),
                _ => None,
            },
        }
    }
}

/// Matches `View` in `paths.wgsl`.
#[derive(Debug, Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
#[repr(C)]
struct ViewRow {
    to_world: [f32; 12],
    window_low: [f32; 2],
    window_high: [f32; 2],
    size: [u32; 2],
    near: f32,
    far: f32,
    max_bounces: u32,
    seed: u32,
    parallel: u32,
    tile_step: u32,
}

/// Matches `Slice` in `paths.wgsl`.
#[derive(Debug, Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
#[repr(C)]
struct SliceRow {
    first_cell: u32,
    count: u32,
    sample: u32,
    serial: u32,
}

/// One more sample for a part of the picture.
#[derive(Debug)]
pub(crate) struct Slice {
    first_cell: u32,
    sample: u32,
    pub ticket: Ticket,
    /// The picture begins from nothing.
    starts_over: bool,
    pub bounces: u32,
}

impl Slice {
    /// The first sample also notes what each pixel shows.
    pub fn looks(&self) -> bool {
        self.sample == 0
    }
}

impl Picture {
    pub(crate) fn new(gpu: &Gpu, size: UVec2, camera: Camera) -> Result<Self, Error> {
        /// The sum of all samples, and how many there are.
        const FILM_BYTES: u64 = 16;
        let what = "the picture";
        if size.min_element() == 0 {
            return Err(Error::NoPixels);
        }
        let pixels = u64::from(size.x) * u64::from(size.y);
        if pixels > gpu.largest_buffer() / FILM_BYTES.max(FirstHit::BYTES) {
            return Err(Error::OutOfMemory { what });
        }
        gpu.checked(what, || {
            let uniform = |label, size| {
                gpu.device.create_buffer(&wgpu::BufferDescriptor {
                    label: Some(label),
                    size,
                    usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                    mapped_at_creation: false,
                })
            };
            let storage = |label, size| {
                gpu.device.create_buffer(&wgpu::BufferDescriptor {
                    label: Some(label),
                    size,
                    usage: wgpu::BufferUsages::STORAGE
                        | wgpu::BufferUsages::COPY_SRC
                        | wgpu::BufferUsages::COPY_DST,
                    mapped_at_creation: false,
                })
            };
            let size_on_card = uniform("size", size_of::<UVec2>() as u64);
            gpu.write(&size_on_card, 0, bytemuck::bytes_of(&size.to_array()));
            Self {
                gpu: gpu.clone(),
                size,
                camera,
                bounces: 16,
                seed: 0,
                view: uniform("view", size_of::<ViewRow>() as u64),
                slice: uniform("slice", size_of::<SliceRow>() as u64),
                film: storage("film", FILM_BYTES * pixels),
                first_hits: storage("first hits", FirstHit::BYTES * pixels),
                size_on_card,
                scene: None,
                samples: 0,
                next_cell: 0,
                pace: Pace::new(),
                receipts: Receipts::new(gpu),
            }
        })
    }

    pub fn size(&self) -> UVec2 {
        self.size
    }

    pub fn camera(&self) -> &Camera {
        &self.camera
    }

    pub fn set_camera(&mut self, camera: Camera) {
        if camera != self.camera {
            self.camera = camera;
            self.start_over();
        }
    }

    /// How often light may bounce between surfaces before it is given up. Zero shows
    /// only light that comes straight from lights and sky. More than 128 count as 128.
    pub fn set_bounces(&mut self, bounces: u32) {
        let bounces = bounces.min(MOST_BOUNCES);
        if bounces != self.bounces {
            self.bounces = bounces;
            self.start_over();
        }
    }

    /// Another seed gives another pattern of noise around the same picture.
    pub fn set_seed(&mut self, seed: u32) {
        if seed != self.seed {
            self.seed = seed;
            self.start_over();
        }
    }

    /// How many samples every pixel has, 65,536 at most. The pixels of the next sample may
    /// already be partly drawn.
    pub fn samples(&self) -> u32 {
        self.samples
    }

    /// Samples that went wrong since the picture was made, so that their light is not a
    /// number. They are left out. Anything but zero is a mistake in the renderer, or comes
    /// from numbers in the scene that are too large to count with.
    pub fn broken_samples(&self) -> u32 {
        self.receipts.broken_samples()
    }

    /// The first sample has begun, and some pixels still wait for it.
    pub(crate) fn is_underway(&self) -> bool {
        self.samples == 0 && self.next_cell > 0
    }

    /// Whether every pixel shows this state of the world.
    pub(crate) fn shows(&self, (camera, scene_version): (Camera, u64)) -> bool {
        self.samples > 0 && self.camera == camera && self.scene == Some(scene_version)
    }

    /// How long the card needs for the first sample of every pixel after a change, as far
    /// as known.
    pub(crate) fn time_after_a_change(&self) -> Duration {
        self.pace.time_after_a_change(self.cells())
    }

    /// Useful when `other` shows the same.
    pub(crate) fn learn_pace_from(&mut self, other: &Self) {
        self.pace = other.pace;
    }

    pub(crate) fn start_over(&mut self) {
        self.scene = None;
        self.samples = 0;
        self.next_cell = 0;
        self.pace.changed();
        self.receipts.outdate();
    }

    /// Starts over, whatever the card still does with it.
    pub(crate) fn forget(&mut self) {
        self.start_over();
        self.receipts.forget();
    }

    /// View, slice, film, first hits and receipt.
    pub(crate) fn buffers(&self) -> [&wgpu::Buffer; 5] {
        [
            &self.view,
            &self.slice,
            &self.film,
            &self.first_hits,
            self.receipts.written(),
        ]
    }

    /// Pixels, and some more beyond the edge that stay empty.
    fn cells(&self) -> u32 {
        CELLS_PER_TILE * tiles_in(self.size)
    }

    /// The largest slice this picture will ever ask for.
    pub(crate) fn most_paths(&self) -> u32 {
        self.cells().min(MOST_PATHS)
    }

    /// Hands out the next slice, until the card has work for `budget` or the picture has
    /// `samples`.
    pub(crate) fn next_slice(
        &mut self,
        scene_version: u64,
        budget: Duration,
        samples: u32,
    ) -> Option<Slice> {
        let starts_over = self.scene != Some(scene_version);
        if starts_over {
            self.start_over();
        }
        if self.samples >= samples.min(MOST_SAMPLES) {
            return None;
        }
        let paths = self.pace.next_slice(self.receipts.load(), budget)?;
        let paths = paths.min(self.cells() - self.next_cell);
        self.scene = Some(scene_version);
        let ticket = self.receipts.next_ticket(&self.gpu, paths);
        let slice = Slice {
            first_cell: self.next_cell,
            sample: self.samples,
            ticket,
            starts_over,
            bounces: self.bounces,
        };
        self.next_cell += paths;
        if self.next_cell == self.cells() {
            self.next_cell = 0;
            self.samples += 1;
        }
        Some(slice)
    }

    /// Prepares the buffers for a slice. `origin` is where the scene's coordinates start.
    pub(crate) fn begin(&self, slice: &Slice, origin: DVec3, encoder: &mut wgpu::CommandEncoder) {
        let mut to_world = self.camera.to_world;
        to_world.translation -= origin;
        let view = ViewRow {
            to_world: rows(&Affine3A::from(to_world.as_affine3())),
            window_low: self.camera.window_low.into(),
            window_high: self.camera.window_high.into(),
            size: self.size.into(),
            near: self.camera.near.max(0.0),
            far: self.camera.far.min(f32::MAX),
            max_bounces: self.bounces,
            seed: self.seed,
            parallel: (self.camera.projection == Projection::Parallel).into(),
            tile_step: step_between(tiles_in(self.size)),
        };
        let row = SliceRow {
            first_cell: slice.first_cell,
            count: slice.ticket.paths,
            sample: slice.sample,
            serial: slice.ticket.serial,
        };
        let gpu = &self.gpu;
        gpu.write_within(encoder, &self.view, bytemuck::bytes_of(&view));
        gpu.write_within(encoder, &self.slice, bytemuck::bytes_of(&row));
        if slice.starts_over {
            encoder.clear_buffer(&self.film, 0, None);
        }
    }

    pub(crate) fn film(&self) -> &wgpu::Buffer {
        &self.film
    }

    pub(crate) fn first_hits(&self) -> &wgpu::Buffer {
        &self.first_hits
    }

    /// The picture's width and height in a uniform buffer.
    pub(crate) fn size_on_card(&self) -> &wgpu::Buffer {
        &self.size_on_card
    }

    /// Hands the slice to the card.
    pub(crate) fn submit(
        &mut self,
        slice: Slice,
        encoder: wgpu::CommandEncoder,
    ) -> Result<(), Error> {
        self.receipts.submit(&self.gpu, encoder, slice.ticket)
    }

    pub(crate) fn eye(&self) -> DVec3 {
        self.camera.to_world.translation
    }

    /// Takes in what the card has finished, and learns from it how fast it is.
    pub(crate) fn collect(&mut self) -> Result<(), Error> {
        for measured in self.receipts.collect(&self.gpu)? {
            self.pace.measured(measured);
        }
        Ok(())
    }

    /// The oldest slice the card still works on.
    pub(crate) fn oldest_slice(&self) -> Option<wgpu::SubmissionIndex> {
        self.receipts.oldest()
    }

    /// The picture so far, as linear light. Rows start at the top.
    pub fn read_color(&self) -> Result<Vec<Vec3>, Error> {
        let film: Vec<[f32; 4]> = self.read(&self.film, 0..self.film.size())?;
        Ok(film
            .iter()
            .map(|&[r, g, b, samples]| Vec3::new(r, g, b) / samples.max(1.0))
            .collect())
    }

    /// What each pixel shows. Known after the first sample.
    pub fn read_first_hits(&self) -> Result<Vec<FirstHit>, Error> {
        let rows: Vec<_> = self.read(&self.first_hits, 0..self.first_hits.size())?;
        Ok(rows.into_iter().map(FirstHit::new).collect())
    }

    /// What one pixel shows, for example the one somebody clicked on. Known after the
    /// first sample.
    pub fn read_first_hit(&self, pixel: UVec2) -> Result<FirstHit, Error> {
        assert!(pixel.cmplt(self.size).all(), "the picture has no {pixel}");
        let index = u64::from(pixel.y) * u64::from(self.size.x) + u64::from(pixel.x);
        let first = FirstHit::BYTES * index;
        let part = first..first + FirstHit::BYTES;
        let row = self.read(&self.first_hits, part)?;
        Ok(FirstHit::new(row[0]))
    }

    /// Copies back what the slices have written.
    fn read<T: AnyBitPattern>(
        &self,
        buffer: &wgpu::Buffer,
        part: Range<u64>,
    ) -> Result<Vec<T>, Error> {
        let values = self.gpu.read_part(buffer, part)?;
        // By now, the card has either finished all slices or lost some.
        self.receipts.check(&self.gpu)?;
        Ok(values)
    }

    /// As if the card was restarted while it worked on a slice.
    #[cfg(test)]
    pub(crate) fn lose_a_slice(&mut self) {
        let ticket = self.receipts.next_ticket(&self.gpu, 1);
        let nothing = self.gpu.device.create_command_encoder(&Default::default());
        let submitted = self.receipts.submit(&self.gpu, nothing, ticket);
        submitted.expect("the device is still there");
    }
}
