//! A picture that gets better the longer it is drawn.

mod bounds;
mod guides;
mod left_out;
mod pace;
mod receipts;
mod sorted;
mod tiles;

use std::collections::{HashSet, VecDeque};
use std::ops::Range;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use bytemuck::AnyBitPattern;
use glam::{Affine3A, DVec3, UVec2, Vec2, Vec3, Vec4, Vec4Swizzles};

use crate::gpu::Gpu;
use crate::scene::{Bound, Key};
use crate::trace::rows;
use crate::{Camera, Error, Layer, LightId, ObjectId, Projection, Scene};

use guides::Kept;
pub use guides::{Guide, Guides};
pub(crate) use guides::{Place, ROW_BYTES};
use left_out::{LeftOut, Marks};
pub(crate) use pace::FULL_LOAD;
use pace::{MOST_PATHS, Pace};
use receipts::{Outcome, Receipts, Ticket};
pub(crate) use sorted::serials_of;
use sorted::{SHARES, Share, Sorted, covered_by};
use tiles::Tiles;

/// A picture of a scene, on the graphics card. Every sample makes it less noisy.
///
/// A changed camera, setting or scene starts it over, unless it is to show [several
/// moments](crate::Renderer::expose).
#[derive(Debug)]
pub struct Picture {
    gpu: Gpu,
    size: UVec2,
    tiles: Tiles,
    camera: Camera,
    bounces: u32,
    /// See [`Self::end_early`].
    ends_early: bool,
    optical_guides: bool,
    turns: Option<u32>,
    seed: u32,
    /// Where all samples are in their pixels, seen from the middle, unless they are spread.
    place_in_pixel: Option<Vec2>,
    left_out: LeftOut,
    edition: u64,

    view: wgpu::Buffer,
    slice: wgpu::Buffer,
    film: wgpu::Buffer,
    sorted: Sorted,
    first_hits: wgpu::Buffer,
    size_on_card: wgpu::Buffer,
    guides: Kept,
    marks: Marks,

    /// The scene's version the samples so far belong to.
    scene: Option<u64>,
    /// Those samples count, whatever the scene's version is now.
    goes_on: bool,
    /// How many samples are handed in for all cells, and where the next one goes on.
    handed_in: u32,
    next_cell: u32,
    /// Slices that the card gave up. They come first.
    again: VecDeque<Part>,

    pace: Pace,
    receipts: Receipts,

    /// Not all programs that its materials need were ready when it was last drawn.
    is_provisional: bool,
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

impl Seen {
    fn name(&self) -> Key {
        match self {
            Self::Object(ObjectId(name)) | Self::Light(LightId(name)) => *name,
        }
    }
}

/// Light that bounced this often carries nothing any more, except between surfaces that
/// swallow almost none. And every bounce takes the card some time, even when no path is
/// left.
const MOST_BOUNCES: u32 = 128;

/// The shaders can count to 250 for this and the bounces together.
const MOST_TURNS: u32 = 120;

/// See [`Picture::edition`].
fn new_edition() -> u64 {
    static LAST: AtomicU64 = AtomicU64::new(0);
    LAST.fetch_add(1, Ordering::Relaxed)
}

pub(crate) const FIRST_HIT_SHADER: &str = include_str!("../shaders/first_hit.wgsl");
pub(crate) const FILM_SHADER: &str = include_str!("../shaders/film.wgsl");
pub(crate) const SHARES_SHADER: &str = include_str!("../shaders/shares.wgsl");

/// Counts work. Whoever has loops of an unknown length needs it.
pub(crate) const WORK_SHADER: &str = include_str!("../shaders/work.wgsl");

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

/// What all samples of a pixel add up to. Matches `Exposed` in `film.wgsl`.
#[derive(Debug, Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
#[repr(C)]
pub(crate) struct Exposed {
    pub light: [f32; 3],
    /// How many samples there are.
    pub samples: u16,
    /// How many of them have seen something, or at least a backdrop.
    pub solid: u16,
}

impl Exposed {
    const BYTES: u64 = size_of::<Self>() as u64;

    /// Not zero, even when all samples went wrong.
    fn divisor(&self) -> f32 {
        self.samples.max(1).into()
    }

    /// Light and alpha: the mean of all samples.
    fn mean(&self) -> Vec4 {
        Vec3::from(self.light).extend(self.solid.into()) / self.divisor()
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
    place_in_pixel: [f32; 2],
    spread: f32,
    lens_radius: f32,
    one_by_focus: f32,
    first_light_left_out: u32,
    has_insides: u32,
    is_in_something: u32,
    max_turns: u32,
    max_turns_below: u32,
    has_starts: u32,
    optical_guides: u32,
}

/// Matches `Slice` in `paths.wgsl`.
#[derive(Debug, Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
#[repr(C)]
struct SliceRow {
    first_cell: u32,
    count: u32,
    sample: u32,
    serial: u32,
    most_work: u32,
    given_up: u32,
    patience: u32,
    few: u32,
}

/// Every pass takes some time even for a single path, and light between two mirrors, or inside
/// of glass, goes on for long. In a picture that ends early, the last paths of a slice do not go
/// on when fewer than one in so many is left of those that have met something.
const FEW: u32 = 1024;

/// But not before so many rounds, because the last ones can all belong to one small thing, like a
/// glass on a large table. In the fifth, one sees what is behind both of its walls.
const PATIENCE: u32 = 6;

/// One sample for some cells that follow each other. There is a path for each of them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Part {
    first_cell: u32,
    pub cells: u32,
    sample: u32,
}

/// Where paths begin among the things that change light on its way through them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Starts {
    InNothing,
    /// All of them begin in the same place.
    InTheSame,
    /// The camera sees in parallel, or through a lens, or only what is some way ahead. So one path
    /// can begin in something and another one beside it.
    Apart,
}

/// What the card gets to do at a time.
#[derive(Debug)]
pub(crate) struct Slice {
    pub ticket: Ticket,
    /// The picture begins from nothing.
    starts_over: bool,
    pub bounces: u32,
    pub optical_guides: bool,
    turns: u32,
}

impl Slice {
    /// The first sample also notes what each pixel shows.
    pub fn looks(&self) -> bool {
        self.ticket.part.sample == 0
    }

    /// How often its paths may turn in the clouds of a scene.
    pub fn turns_in(&self, scene: &Bound) -> u32 {
        if scene.has_clouds() { self.turns } else { 0 }
    }

    /// How often they may turn when they go below the skin of something that the camera sees. There,
    /// turns are quick. After the last one, light gets out as if the surface was flat. So near the
    /// edges of a box that is 50 ways wide, 2 % of it are missing after 64 turns, and 1 % after 256.
    fn turns_below(&self) -> u32 {
        (4 * self.turns).min(256)
    }
}

/// A buffer that the steps write, and that can be read back.
fn storage(gpu: &Gpu, label: &str, size: u64) -> wgpu::Buffer {
    gpu.device.create_buffer(&wgpu::BufferDescriptor {
        label: Some(label),
        size,
        usage: wgpu::BufferUsages::STORAGE
            | wgpu::BufferUsages::COPY_SRC
            | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    })
}

impl Picture {
    /// Adding more samples to the sum would round off too much of them.
    // And `Exposed` has 16 bits for the number.
    pub const MOST_SAMPLES: u32 = u16::MAX as u32;

    /// Whether a renderer that uses `gpu` has made it.
    pub(crate) fn is_from(&self, gpu: &Gpu) -> bool {
        self.gpu.is_same(gpu)
    }

    pub(crate) fn new(gpu: &Gpu, size: UVec2, camera: Camera) -> Result<Self, Error> {
        let what = "the picture";
        if size.min_element() == 0 {
            return Err(Error::NoPixels);
        }
        let pixels = u64::from(size.x) * u64::from(size.y);
        if pixels > gpu.largest_buffer() / Exposed::BYTES.max(FirstHit::BYTES) {
            return Err(Error::OutOfMemory { what });
        }
        let guides = Kept::new(gpu, Guides::None, pixels)?;
        gpu.checked(what, || {
            let uniform = |label, size| {
                gpu.device.create_buffer(&wgpu::BufferDescriptor {
                    label: Some(label),
                    size,
                    usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                    mapped_at_creation: false,
                })
            };
            let size_on_card = uniform("size", size_of::<UVec2>() as u64);
            gpu.write(&size_on_card, 0, bytemuck::bytes_of(&size.to_array()));
            Self {
                gpu: gpu.clone(),
                size,
                tiles: Tiles::over(size),
                camera,
                bounces: 16,
                ends_early: false,
                optical_guides: false,
                turns: None,
                seed: 0,
                place_in_pixel: None,
                left_out: LeftOut::default(),
                edition: new_edition(),
                view: uniform("view", size_of::<ViewRow>() as u64),
                slice: uniform("slice", size_of::<SliceRow>() as u64),
                film: storage(gpu, "film", Exposed::BYTES * pixels),
                sorted: Sorted::new(gpu),
                first_hits: storage(gpu, "first hits", FirstHit::BYTES * pixels),
                size_on_card,
                guides,
                marks: Marks::new(gpu),
                scene: None,
                goes_on: false,
                handed_in: 0,
                next_cell: 0,
                again: VecDeque::new(),
                pace: Pace::new(),
                receipts: Receipts::new(gpu),
                is_provisional: false,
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

    /// For a picture that is only looked at for a moment. See [`FEW`].
    pub(crate) fn end_early(&mut self) {
        self.ends_early = true;
    }

    /// How often light may turn inside of cloudy things, besides its bounces. After that, it
    /// goes on straight until it is out, and only loses what it would lose anyway. That is a
    /// shorter way than it should be, so deep clouds that swallow some light are too bright: one
    /// that is 60 turns wide by 11 to 34 % if light may turn 16 times, and by up to 5 % after 120.
    ///
    /// Without a number, this is as often as it may bounce. More than 120 count as 120.
    pub fn set_turns(&mut self, turns: Option<u32>) {
        if turns != self.turns {
            self.turns = turns;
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

    /// What to keep besides the light, for [`Renderer::paint_guide`]. When there is no room for
    /// it, the picture stays as it was.
    ///
    /// [`Renderer::paint_guide`]: crate::Renderer::paint_guide
    pub fn set_guides(&mut self, guides: Guides) -> Result<(), Error> {
        if guides != self.guides.guides {
            self.guides = Kept::new(&self.gpu, guides, self.pixels())?;
            self.start_over();
        }
        Ok(())
    }

    /// Whether the small picture has the colors seen through mirrors and windows, with
    /// a perspective lens still to apply. See [`LivePicture::use_optical_guides`](crate::LivePicture::use_optical_guides).
    pub fn uses_optical_guides(&self) -> bool {
        self.optical_guides
    }

    pub(crate) fn use_optical_guides(&mut self, yes: bool) {
        if self.optical_guides != yes {
            self.optical_guides = yes;
            self.start_over();
        }
    }

    pub fn guides(&self) -> Guides {
        self.guides.guides
    }

    /// Whether to keep what [artwork](Layer::Artwork) gives off apart from all other light, for
    /// [`Renderer::paint_layer`]. That takes another 16 bytes for each pixel, and a little time.
    /// When there is no room for it, the picture stays as it was.
    ///
    /// [`Renderer::paint_layer`]: crate::Renderer::paint_layer
    pub fn keep_layers(&mut self, keep: bool) -> Result<(), Error> {
        if keep != self.keeps_layers() {
            let pixels = self.pixels();
            self.sorted.keep_layers(&self.gpu, keep, pixels)?;
            self.start_over();
        }
        Ok(())
    }

    pub fn keeps_layers(&self) -> bool {
        self.sorted.keeps_layers
    }

    /// # Panics
    ///
    /// If the picture does not keep layers.
    pub(crate) fn expect_layers(&self) {
        assert!(self.keeps_layers(), "the picture does not keep layers");
    }

    /// Whether to keep how much of each pixel every object and light covers. Then the masks of
    /// [`Renderer::paint_mask`] and [`Self::read_mask`] have edges as smooth as those in the
    /// picture, know what is only partly there, and can be about anything: nobody has to know
    /// beforehand which ones will be asked for.
    ///
    /// That takes another 32 bytes for each pixel, and a little time. So it can begin and end while
    /// the picture goes on: nothing starts over. But only what is drawn from then on counts, and
    /// until that is [enough](Self::has_smooth_masks), masks are the same as without this. When
    /// there is no room for them, nothing changes.
    ///
    /// A pixel remembers four things, or three and the sky. Where more of them meet, the smallest
    /// ones share a place, and only the mean of some pixels is right for each of them.
    ///
    /// [`Renderer::paint_mask`]: crate::Renderer::paint_mask
    pub fn keep_masks(&mut self, keep: bool) -> Result<(), Error> {
        if keep != self.keeps_masks() {
            let pixels = self.pixels();
            // Some pixels may already have the one that is under way.
            let first = self.handed_in + u32::from(self.next_cell > 0);
            self.sorted.keep_masks(&self.gpu, keep, pixels, first)?;
        }
        Ok(())
    }

    pub fn keeps_masks(&self) -> bool {
        self.sorted.keeps_masks
    }

    /// Whether 16 samples have counted since the picture keeps masks. With fewer, smooth edges
    /// would flicker in a window, so until then they have steps, which do not.
    pub fn has_smooth_masks(&self) -> bool {
        self.sorted.has_smooth_masks(self.samples())
    }

    fn pixels(&self) -> u64 {
        u64::from(self.size.x) * u64::from(self.size.y)
    }

    /// Lets all lines of sight go through the same place in their pixels: so many pixels to the
    /// right of the middle, and below it. Without one, every sample has a place of its own,
    /// and the edges of things get smooth.
    ///
    /// For noise removers that join pictures which follow each other, and want to know where
    /// each of them has looked.
    pub fn set_place_in_pixel(&mut self, place: Option<Vec2>) {
        if place != self.place_in_pixel {
            self.place_in_pixel = place;
            self.start_over();
        }
    }

    pub fn place_in_pixel(&self) -> Option<Vec2> {
        self.place_in_pixel
    }

    /// Lets the camera look through these things, as if they were not there. Everybody else still
    /// sees them: they throw shadows, light others up, and show in mirrors and behind glass. That
    /// is only about this picture, others can leave out something else. It replaces what was left
    /// out before, and with an empty list the picture shows everything again. Names of things that
    /// are gone do no harm. While something is left out, drawing takes about an eighth longer.
    ///
    /// ```no_run
    /// # use n3_render::{ObjectId, Picture, Seen};
    /// # let (mut picture, front_wall): (Picture, ObjectId) = todo!();
    /// // Looks into a room from outside.
    /// picture.leave_out(&[Seen::Object(front_wall)]);
    /// ```
    pub fn leave_out(&mut self, things: &[Seen]) {
        self.set_left_out(LeftOut::these(things, false));
    }

    /// Like [`Self::leave_out`] for everything but these things, also for what comes into the
    /// scene later. In front of them is nothing, so their [masks](Self::read_mask) are their
    /// whole shapes. For that alone, zero [bounces](Self::set_bounces) are enough. The
    /// [backdrop](crate::Sky::backdrop) is not a thing, and stays.
    pub fn show_only(&mut self, things: &[Seen]) {
        self.set_left_out(LeftOut::these(things, true));
    }

    fn set_left_out(&mut self, left_out: LeftOut) {
        if left_out != self.left_out {
            self.left_out = left_out;
            self.start_over();
        }
    }

    pub(crate) fn leaves_something_out(&self) -> bool {
        self.left_out != LeftOut::default()
    }

    /// Goes before [`Self::buffers`]. Something has to be done only when the picture starts over.
    pub(crate) fn find_left_out(&mut self, scene: &Scene) -> Result<(), Error> {
        if self.draws(scene.version()) {
            return Ok(());
        }
        self.marks.find(&self.gpu, &self.left_out, scene)
    }

    /// A number that changes whenever the picture starts over, and when the card has given up
    /// some of its work. As long as it stays the same, the picture only gets better. No two
    /// pictures ever have the same one.
    pub fn edition(&self) -> u64 {
        self.edition
    }

    /// How many samples every pixel has, [so many](Self::MOST_SAMPLES) at most, as soon as the card
    /// is done with what it was given. Some pixels may already have more. However many there are, the picture is
    /// not finished while it [is provisional](Self::is_provisional).
    ///
    /// Now and then, after a change that makes the scene much heavier, this goes back a
    /// little: the card gives up work that takes too long, and gets it again in smaller parts.
    pub fn samples(&self) -> u32 {
        let again = self.again.iter().map(|part| part.sample);
        again.fold(self.handed_in, u32::min)
    }

    /// Whether something still looks simpler than it is: materials may be matte or without their
    /// holes, [roles](crate::Role) may not count yet, and what the picture
    /// [leaves out](Self::leave_out) may still be there. In the light of things that glow, there
    /// may also be more noise than necessary.
    ///
    /// The programs for them take about a second to make, and [`Renderer::advance`] does not
    /// wait for that. The picture starts over by itself when they are ready, but only if
    /// somebody still calls `advance`. [`Renderer::finish`] waits, so its pictures never are
    /// provisional.
    ///
    /// [`Renderer::advance`]: crate::Renderer::advance
    /// [`Renderer::finish`]: crate::Renderer::finish
    pub fn is_provisional(&self) -> bool {
        self.is_provisional
    }

    /// What was drawn before everything was there does not stay.
    pub(crate) fn set_provisional(&mut self, is_provisional: bool) {
        if self.is_provisional && !is_provisional {
            self.start_over();
        }
        self.is_provisional = is_provisional;
    }

    /// Samples that went wrong since the picture was made, so that their light is not a
    /// number. They are left out. Anything but zero is a mistake in the renderer, or comes
    /// from numbers in the scene that are too large to count with, or from [too many
    /// surfaces](crate::OpenPbr::geometry_opacity) in the same place.
    pub fn broken_samples(&self) -> u32 {
        self.receipts.broken_samples()
    }

    pub(crate) fn has_begun(&self) -> bool {
        self.scene.is_some()
    }

    /// The first sample has begun, and some pixels still wait for it.
    pub(crate) fn is_underway(&self) -> bool {
        self.has_begun() && self.samples() == 0
    }

    /// Whether the samples belong to this version of the scene.
    pub(crate) fn draws(&self, scene_version: u64) -> bool {
        self.scene == Some(scene_version)
    }

    /// Whether every pixel shows this state of the world.
    pub(crate) fn shows(&self, (camera, scene_version): (Camera, u64)) -> bool {
        self.samples() > 0 && self.camera == camera && self.scene == Some(scene_version)
    }

    /// How long the card needs for the first sample of every pixel after a change, as far
    /// as known.
    pub(crate) fn time_after_a_change(&self) -> Duration {
        self.pace.time_after_a_change(self.tiles.cells())
    }

    /// Useful when `other` shows the same.
    pub(crate) fn learn_pace_from(&mut self, other: &Self) {
        self.pace = other.pace;
    }

    /// See [`Renderer::expose`](crate::Renderer::expose).
    pub(crate) fn go_on_with(&mut self, camera: Camera) {
        if self.is_provisional {
            self.start_over();
        }
        self.camera = camera;
        self.goes_on = self.has_begun();
        self.edition = new_edition();
    }

    /// From now on it starts over again after a change, also when it got no samples since
    /// [`Self::go_on_with`].
    pub(crate) fn has_gone_on(&mut self) {
        self.goes_on = false;
    }

    pub(crate) fn start_over(&mut self) {
        self.guides.start_over(self.samples());
        self.edition = new_edition();
        self.scene = None;
        self.goes_on = false;
        self.sorted.start_over();
        self.handed_in = 0;
        self.next_cell = 0;
        self.again.clear();
        self.receipts.outdate();
    }

    /// Starts over, whatever the card still does with it.
    pub(crate) fn forget(&mut self) {
        self.start_over();
        self.guides.forget();
        self.receipts.forget();
    }

    /// View, slice, film, first hits, receipt and what is left out.
    pub(crate) fn buffers(&self) -> [&wgpu::Buffer; 6] {
        [
            &self.view,
            &self.slice,
            &self.film,
            &self.first_hits,
            self.receipts.written(),
            self.marks.buffer(),
        ]
    }

    /// The largest slice this picture will ever ask for.
    pub(crate) fn most_paths(&self) -> u32 {
        self.tiles.cells().min(MOST_PATHS)
    }

    /// Hands out the next slice, until the card has work for `budget` or the picture has
    /// `samples`.
    pub(crate) fn next_slice(
        &mut self,
        scene_version: u64,
        budget: Duration,
        samples: u32,
    ) -> Option<Slice> {
        let starts_over = !self.goes_on && !self.draws(scene_version);
        if starts_over {
            self.start_over();
        }
        if self.samples() >= samples.min(Self::MOST_SAMPLES) {
            return None;
        }
        let load = self.receipts.load();
        let paths = if self.optical_guides && self.again.is_empty() {
            self.pace
                .preview_slice(load, budget, self.tiles.cells() - self.next_cell)?
        } else {
            self.pace.next_slice(load, budget)?
        };
        let part = self.next_part(paths);
        self.scene = Some(scene_version);
        self.goes_on = false;
        let most_work = self.pace.most_work(part.cells);
        Some(Slice {
            ticket: self.receipts.next_ticket(&self.gpu, part, most_work),
            starts_over,
            bounces: self.bounces,
            optical_guides: self.optical_guides,
            turns: self.turns.unwrap_or(self.bounces).min(MOST_TURNS),
        })
    }

    /// What is to be drawn next, with so many cells at most.
    fn next_part(&mut self, most: u32) -> Part {
        if let Some(again) = self.again.front_mut() {
            let part = Part {
                cells: again.cells.min(most),
                ..*again
            };
            again.first_cell += part.cells;
            again.cells -= part.cells;
            self.again.pop_front_if(|again| again.cells == 0);
            return part;
        }
        let part = Part {
            first_cell: self.next_cell,
            cells: most.min(self.tiles.cells() - self.next_cell),
            sample: self.handed_in,
        };
        self.next_cell += part.cells;
        if self.next_cell == self.tiles.cells() {
            self.next_cell = 0;
            self.handed_in += 1;
        }
        part
    }

    pub(crate) fn starts_in(&self, scene: &Bound) -> Starts {
        let starts = self.camera_for_rays().starts_of_sight();
        if !scene.insides.iter().any(|bounds| bounds.meets(&starts)) {
            Starts::InNothing
        } else if starts.low == starts.high {
            Starts::InTheSame
        } else {
            Starts::Apart
        }
    }

    // Keep the camera as asked for. Only the rays of this particular picture use a
    // pinhole. The same camera decides where they start and what might surround them.
    fn camera_for_rays(&self) -> Camera {
        let mut camera = self.camera;
        if self.optical_guides && camera.projection == Projection::Perspective {
            camera.lens = None;
        }
        camera
    }

    /// Prepares the buffers for a slice.
    pub(crate) fn begin(
        &mut self,
        slice: &Slice,
        scene: &Bound,
        encoder: &mut wgpu::CommandEncoder,
    ) -> Result<(), Error> {
        let mut to_world = self.camera.to_world;
        to_world.translation -= scene.origin;
        let place_in_pixel = self.place_in_pixel.unwrap_or_default();
        let lens = self.camera.lens;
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
            tile_step: self.tiles.step,
            place_in_pixel: place_in_pixel.into(),
            spread: f32::from(self.place_in_pixel.is_none()),
            lens_radius: lens.map_or(0.0, |lens| lens.radius),
            one_by_focus: lens.map_or(0.0, |lens| 1.0 / lens.focus),
            first_light_left_out: self.marks.first_light,
            has_insides: (!scene.insides.is_empty()).into(),
            is_in_something: (self.starts_in(scene) != Starts::InNothing).into(),
            // With a short preview budget, give scattered light a chance to
            // leave its enclosure. After these turns the existing approximation
            // keeps absorption but no longer scatters or traps it.
            max_turns: if slice.optical_guides {
                slice.turns_in(scene).min(4)
            } else {
                slice.turns_in(scene)
            },
            max_turns_below: slice.turns_below(),
            has_starts: scene.touch.into(),
            optical_guides: u32::from(self.optical_guides),
        };
        let part = slice.ticket.part;
        let row = SliceRow {
            first_cell: part.first_cell,
            count: part.cells,
            sample: part.sample,
            serial: slice.ticket.serial,
            most_work: slice.ticket.most_work,
            given_up: slice.ticket.given_up,
            patience: PATIENCE,
            few: if self.ends_early { FEW } else { u32::MAX },
        };
        let gpu = &self.gpu;
        gpu.write_within(encoder, &self.view, bytemuck::bytes_of(&view));
        gpu.write_within(encoder, &self.slice, bytemuck::bytes_of(&row));
        if slice.starts_over {
            encoder.clear_buffer(&self.film, 0, None);
            self.sorted.clear(encoder);
            self.receipts.start_over(encoder);
            let view = (&self.camera, self.size);
            self.guides.begin(gpu, view, scene, encoder)?;
        }
        self.guides.write_settings(gpu, &self.sorted, encoder);
        Ok(())
    }

    /// Whether there is anything to do for `sort.wgsl`.
    pub(crate) fn sorts(&self) -> bool {
        self.sorted.sorts()
    }

    /// How many rows the paths need for `notes.wgsl`.
    pub(crate) fn rows_of_notes(&self) -> u32 {
        self.guides().rows() + u32::from(self.sorts())
    }

    /// See [`Kept::buffers`].
    pub(crate) fn guide_buffers(&self) -> [&wgpu::Buffer; 4] {
        self.guides.buffers()
    }

    pub(crate) fn film(&self) -> &wgpu::Buffer {
        &self.film
    }

    /// What is missing in [`Self::film`] because the picture keeps layers. One empty pixel if it
    /// does not.
    pub(crate) fn artwork(&self) -> &wgpu::Buffer {
        &self.sorted.artwork
    }

    /// How much of each pixel the things cover that it remembers. One empty pixel if the picture
    /// does not keep masks.
    pub(crate) fn shares(&self) -> &wgpu::Buffer {
        &self.sorted.shares
    }

    pub(crate) fn first_hits(&self) -> &wgpu::Buffer {
        &self.first_hits
    }

    /// The picture's width and height in a uniform buffer.
    pub(crate) fn size_on_card(&self) -> &wgpu::Buffer {
        &self.size_on_card
    }

    /// What the card has written down about the slices, for whoever paints the picture.
    pub(crate) fn receipt(&self) -> &wgpu::Buffer {
        self.receipts.written()
    }

    /// Hands the slice to the card. `passes` is how many programs it starts.
    pub(crate) fn submit(
        &mut self,
        slice: Slice,
        encoder: wgpu::CommandEncoder,
        passes: u32,
    ) -> Result<(), Error> {
        self.receipts
            .submit(&self.gpu, encoder, slice.ticket, passes)
    }

    pub(crate) fn eye(&self) -> DVec3 {
        self.camera.to_world.translation
    }

    /// Takes in what the card has finished, and learns from it how much the next slices may
    /// be.
    pub(crate) fn collect(&mut self) -> Result<(), Error> {
        for done in self.receipts.collect(&self.gpu)? {
            self.pace.learn(&done);
            if done.outcome != Outcome::Drawn && !done.is_outdated {
                self.edition = new_edition();
                self.again.push_back(done.part);
            }
        }
        for timed in self.receipts.times(&self.gpu) {
            self.pace.took(timed.toll.all(), timed.took);
        }
        Ok(())
    }

    /// The oldest slice the card still works on.
    pub(crate) fn oldest_slice(&self) -> Option<wgpu::SubmissionIndex> {
        self.receipts.oldest()
    }

    /// The picture so far, as linear light. Rows start at the top. Waits for the card.
    pub fn read_color(&self) -> Result<Vec<Vec3>, Error> {
        let color = |pixel: &Exposed| pixel.mean().xyz();
        let mut colors: Vec<Vec3> = self.read_film(&self.film)?.iter().map(color).collect();
        if self.keeps_layers() {
            for (color, artwork) in colors.iter_mut().zip(self.read_film(self.artwork())?) {
                *color += artwork.mean().xyz();
            }
        }
        Ok(colors)
    }

    /// Light and alpha of one layer, like [`Self::read_color`] and [`Self::read_alpha`]. What
    /// both layers have, added up, is the whole picture. Waits for the card.
    ///
    /// # Panics
    ///
    /// If the picture does not [keep layers](Self::keep_layers).
    pub fn read_layer(&self, layer: Layer) -> Result<Vec<Vec4>, Error> {
        self.expect_layers();
        let artwork = self.read_film(self.artwork())?;
        Ok(match layer {
            Layer::Artwork => artwork.iter().map(Exposed::mean).collect(),
            Layer::Scene => (self.read_film(&self.film)?.iter().zip(&artwork))
                .map(|(all, artwork)| {
                    // The film has counted the samples of both.
                    let solid = all.solid - artwork.solid;
                    Exposed { solid, ..*all }.mean()
                })
                .collect(),
        })
    }

    /// How much of every pixel is covered: one where the camera sees objects, lights or a
    /// backdrop, and zero where there is [no backdrop](crate::Sky::backdrop) either. Edges, and
    /// what is only partly there, are in between. Waits for the card.
    ///
    /// The colors are those of what is there, times how much of it is there. So this lays the
    /// picture over something else: `color + (1.0 - alpha) * what_is_behind`.
    pub fn read_alpha(&self) -> Result<Vec<f32>, Error> {
        let alpha = |pixel: &Exposed| pixel.mean().w;
        Ok(self.read_film(&self.film)?.iter().map(alpha).collect())
    }

    /// How much of every pixel `things` cover, from zero to one, as far as the camera sees them.
    /// It sees through what is only partly there, but glass covers what is behind it. Waits for
    /// the card.
    ///
    /// If the picture has no [smooth masks](Self::has_smooth_masks), that is one where the middle
    /// of a pixel shows one of them, and zero everywhere else.
    pub fn read_mask(&self, things: &[Seen]) -> Result<Vec<f32>, Error> {
        let wanted = serials_of(things);
        let is_wanted = |seen: Seen| wanted.binary_search(&seen.name().serial).is_ok();
        let hits = self.read_first_hits()?.into_iter();
        let mut mask: Vec<f32> = hits
            .map(|hit| f32::from(hit.seen.is_some_and(is_wanted)))
            .collect();
        if self.has_smooth_masks() {
            let shares: Vec<Share> = self.read(self.shares(), 0..self.shares().size())?;
            for (covered, shares) in mask.iter_mut().zip(shares.chunks(SHARES)) {
                *covered = covered_by(&wanted, shares).unwrap_or(*covered);
            }
        }
        Ok(mask)
    }

    fn read_film(&self, film: &wgpu::Buffer) -> Result<Vec<Exposed>, Error> {
        self.read(film, 0..film.size())
    }

    /// One of the guides, for every pixel. Where that is a single number, x, y and z have it.
    /// Waits for the card.
    ///
    /// # Panics
    ///
    /// If the picture does not [keep](Self::set_guides) this one.
    pub fn read_guide(&self, guide: Guide) -> Result<Vec<Vec3>, Error> {
        let place = self.place_of(guide);
        let film = self.read_film(&self.film)?;
        let [_, sums, ..] = self.guide_buffers();
        let rows: Vec<Vec4> = self.read(sums, 0..sums.size())?;
        let rows = rows.chunks(place.rows as usize).zip(&film);
        Ok(rows
            .map(|(rows, pixel)| {
                let row = rows[place.row as usize] / pixel.divisor();
                if place.is_last {
                    Vec3::splat(row.w)
                } else if guide == Guide::Motion {
                    Vec3::new(row.x, row.y, 0.0)
                } else {
                    row.xyz()
                }
            })
            .collect())
    }

    /// Where a guide is.
    ///
    /// # Panics
    ///
    /// If the picture does not keep this one.
    pub(crate) fn place_of(&self, guide: Guide) -> Place {
        let place = self.guides().place_of(guide);
        place.expect("the picture does not keep this guide")
    }

    /// What each pixel shows. Waits for the card.
    pub fn read_first_hits(&self) -> Result<Vec<FirstHit>, Error> {
        let rows: Vec<_> = self.read(&self.first_hits, 0..self.first_hits.size())?;
        Ok(rows.into_iter().map(FirstHit::new).collect())
    }

    /// What can be picked in a rectangle, once per visible object or light. The
    /// corners are in pixels from the upper left. The far corner is excluded.
    /// Reads the affected rows in one trip, only when the host asks for a selection.
    pub fn read_visible(&self, low: UVec2, high: UVec2) -> Result<HashSet<Seen>, Error> {
        let high = high.min(self.size);
        let mut visible = HashSet::new();
        if !low.cmplt(high).all() {
            return Ok(visible);
        }
        let width = self.size.x as usize;
        let stride = FirstHit::BYTES * width as u64;
        let rows = self.read(
            &self.first_hits,
            u64::from(low.y) * stride..u64::from(high.y) * stride,
        )?;
        for row in rows.chunks_exact(width) {
            for &pixel in &row[low.x as usize..high.x as usize] {
                visible.extend(FirstHit::new(pixel).seen);
            }
        }
        Ok(visible)
    }

    /// What one pixel shows, for example the one somebody clicked on. Waits for the card.
    ///
    /// # Panics
    ///
    /// If the pixel is outside of the picture.
    pub fn read_first_hit(&self, pixel: UVec2) -> Result<FirstHit, Error> {
        assert!(pixel.cmplt(self.size).all(), "the picture has no {pixel}");
        let index = u64::from(pixel.y) * u64::from(self.size.x) + u64::from(pixel.x);
        let first = FirstHit::BYTES * index;
        let part = first..first + FirstHit::BYTES;
        let row = self.read(&self.first_hits, part)?;
        Ok(FirstHit::new(row[0]))
    }

    /// Copies back what the slices have written, as soon as every pixel has a sample.
    fn read<T: AnyBitPattern>(
        &self,
        buffer: &wgpu::Buffer,
        part: Range<u64>,
    ) -> Result<Vec<T>, Error> {
        let values = self.gpu.read_part(buffer, part)?;
        // By now, the card has either finished all slices or lost some.
        self.receipts.check(&self.gpu)?;
        let is_whole = self.receipts.missing().all(|part| part.sample > 0);
        if self.samples() == 0 || !is_whole {
            return Err(Error::NotDrawnYet);
        }
        Ok(values)
    }

    /// See [`Receipts::counted`].
    #[cfg(test)]
    pub(crate) fn counted(&self) -> Vec<[u32; 3]> {
        self.receipts.counted()
    }

    /// As if the card was restarted while it worked on a slice.
    #[cfg(test)]
    pub(crate) fn lose_a_slice(&mut self) {
        let part = self.next_part(1);
        let ticket = self.receipts.next_ticket(&self.gpu, part, u32::MAX);
        let nothing = self.gpu.device.create_command_encoder(&Default::default());
        let submitted = self.receipts.submit(&self.gpu, nothing, ticket, 0);
        submitted.expect("the device is still there");
    }
}
