//! What a picture knows about its pixels besides their light.

use glam::{DVec3, DVec4, UVec2, dvec4};

use super::sorted::Sorted;
use crate::gpu::Gpu;
use crate::scene::{Bound, Moment};
use crate::{Camera, Error, Projection};

/// Which guides a picture keeps.
///
/// Guides are pictures of colors, normals and the like: of what is there, without its light.
/// They have hardly any noise, so they tell a noise remover which edges and patterns are real.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum Guides {
    /// None at all. That saves memory and a little time.
    #[default]
    None,
    /// For a picture that stands still: [`Guide::SurfaceColor`] and [`Guide::Normal`] of what its pixels
    /// show in the end. Mirrors and windows hand on to what is seen in them.
    Still,
    /// For pictures that follow each other: every [`Guide`], about the first surface that a
    /// pixel shows. [Optical guides](crate::LivePicture::use_optical_guides) let the two
    /// colors follow a reflection or refraction.
    Moving,
}

/// One guide of a picture. Each pixel has the mean of its samples.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Guide {
    /// The color of what sends light on evenly or nearly so, from zero to one. What shines
    /// itself, like lamps and the sky, has the color of its light, but nothing above one.
    /// With optical guides the painted alpha also tells a filter which samples
    /// can guide it. It is negative where the path chose a reflection although
    /// refraction was possible. Its magnitude is one plus the strongest channel
    /// of direct reflection known without sampling, in picture units.
    SurfaceColor,
    /// The color of what sends light on like a mirror or a window, from zero to one.
    /// When painted, alpha is one at the front surface. With optical guides it falls
    /// with distance behind that surface, to zero at the sky. It is the depth of the
    /// front divided by that depth plus the length of the ray beyond it.
    MirrorColor,
    /// Normals in the world. They are shorter than one where a pixel shows different ones, and
    /// zero for lamps and the sky.
    Normal,
    /// From zero, for a mirror, to one.
    Roughness,
    /// Meters straight ahead of the camera. The sky counts as 1e33 meters away.
    Depth,
    /// How many pixels to the right and down the same place was in the picture before. Where it
    /// was behind the camera, that is far outside of the picture.
    Motion,
}

/// The rows that each pixel has in `guides.wgsl`, and where a guide is in them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Place {
    pub rows: u32,
    pub row: u32,
    /// Only the fourth number of the row, and not the three before it.
    pub is_last: bool,
}

/// Four numbers.
pub(crate) const ROW_BYTES: u64 = 16;

impl Guides {
    pub(crate) fn rows(self) -> u32 {
        match self {
            Self::None => 0,
            Self::Still => 2,
            Self::Moving => 4,
        }
    }

    /// `None` when there is no such guide.
    pub(crate) fn place_of(self, guide: Guide) -> Option<Place> {
        let (row, is_last) = match guide {
            Guide::SurfaceColor => (0, false),
            Guide::Depth => (0, true),
            Guide::Normal => (1, false),
            Guide::Roughness => (1, true),
            Guide::MirrorColor => (2, false),
            Guide::Motion => (3, false),
        };
        let is_kept = match self {
            Self::None => false,
            Self::Still => matches!(guide, Guide::SurfaceColor | Guide::Normal),
            Self::Moving => true,
        };
        let rows = self.rows();
        is_kept.then_some(Place { rows, row, is_last })
    }
}

/// The guides of a picture on the card.
#[derive(Debug)]
pub(super) struct Kept {
    pub guides: Guides,
    settings: wgpu::Buffer,
    /// The sums of all samples.
    pub sums: wgpu::Buffer,
    /// What the picture shows, and the last whole one before it.
    now: Option<Shown>,
    before: Option<Shown>,
    /// The picture that shows `now` has come to its first whole sample.
    is_whole: bool,
    /// In the place of `before` when there is none.
    nothing: wgpu::Buffer,
}

/// What a picture shows, as far as the next one asks for it.
#[derive(Debug)]
struct Shown {
    to_picture: [DVec4; 3],
    origin: DVec3,
    /// The scene's objects and shapes at that time.
    objects: wgpu::Buffer,
    shapes: wgpu::Buffer,
    /// Keeps the points of these shapes where they were.
    _moment: Moment,
}

/// Matches `GuideSettings` in `notes.wgsl`.
#[derive(Debug, Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
#[repr(C)]
struct SettingsRow {
    rows: u32,
    has_layers: u32,
    has_masks: u32,
    padding: u32,
    to_picture: [[f32; 4]; 3],
    to_picture_before: [[f32; 4]; 3],
    zero_before: [f32; 3],
    more_padding: u32,
}

impl Kept {
    pub fn new(gpu: &Gpu, guides: Guides, pixels: u64) -> Result<Self, Error> {
        let what = "the picture's guides";
        let bytes = u64::from(guides.rows()) * ROW_BYTES * pixels;
        if bytes > gpu.largest_buffer() {
            return Err(Error::OutOfMemory { what });
        }
        gpu.checked(what, || {
            let buffer = |label, size, usage| {
                gpu.device.create_buffer(&wgpu::BufferDescriptor {
                    label: Some(label),
                    size,
                    usage: usage | wgpu::BufferUsages::COPY_DST,
                    mapped_at_creation: false,
                })
            };
            let settings = size_of::<SettingsRow>() as u64;
            let readable = wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC;
            Self {
                guides,
                settings: buffer("guide settings", settings, wgpu::BufferUsages::UNIFORM),
                sums: buffer("guides", bytes.max(ROW_BYTES), readable),
                now: None,
                before: None,
                is_whole: false,
                nothing: buffer("nothing before", 64, wgpu::BufferUsages::STORAGE),
            }
        })
    }

    /// The picture is about to start over. `samples` is how many it had.
    pub fn start_over(&mut self, samples: u32) {
        // It may start over again before anything new was drawn.
        self.is_whole |= samples > 0;
    }

    /// Nobody knows what is in the picture.
    pub fn forget(&mut self) {
        self.now = None;
        self.before = None;
        self.is_whole = false;
    }

    /// Starts a picture. What it has shown so far becomes the picture before, if that was whole.
    pub fn begin(
        &mut self,
        gpu: &Gpu,
        (camera, size): (&Camera, UVec2),
        scene: &Bound,
        encoder: &mut wgpu::CommandEncoder,
    ) -> Result<(), Error> {
        encoder.clear_buffer(&self.sums, 0, None);
        if self.guides != Guides::Moving {
            return Ok(());
        }
        if std::mem::take(&mut self.is_whole) {
            std::mem::swap(&mut self.now, &mut self.before);
        }
        let old = self.now.take().map(|shown| (shown.objects, shown.shapes));
        let (objects, shapes) = old.unzip();
        self.now = Some(Shown {
            to_picture: to_picture(camera, size, scene.origin),
            origin: scene.origin,
            objects: copy(gpu, &scene.objects, objects, encoder)?,
            shapes: copy(gpu, &scene.shapes, shapes, encoder)?,
            _moment: scene.moment.clone(),
        });
        Ok(())
    }

    /// Tells the shaders about it, and about what else the picture keeps.
    pub fn write_settings(&self, gpu: &Gpu, sorted: &Sorted, encoder: &mut wgpu::CommandEncoder) {
        let mut row = SettingsRow {
            rows: self.guides.rows(),
            has_layers: sorted.keeps_layers.into(),
            has_masks: sorted.keeps_masks.into(),
            ..bytemuck::Zeroable::zeroed()
        };
        let numbers = |rows: [DVec4; 3]| rows.map(|row| row.as_vec4().to_array());
        if let (Some(now), Some(before)) = (&self.now, &self.before) {
            row.to_picture = numbers(now.to_picture);
            row.to_picture_before = numbers(before.to_picture);
            row.zero_before = (now.origin - before.origin).as_vec3().into();
        }
        gpu.write_within(encoder, &self.settings, bytemuck::bytes_of(&row));
    }

    /// Settings, sums, and the objects and shapes of the picture before.
    pub fn buffers(&self) -> [&wgpu::Buffer; 4] {
        let before = self.before.as_ref();
        let [objects, shapes] = before.map_or([&self.nothing; 2], |before| {
            [&before.objects, &before.shapes]
        });
        [&self.settings, &self.sums, objects, shapes]
    }
}

/// Copies a table, into the buffer of an older copy if it is large enough.
fn copy(
    gpu: &Gpu,
    table: &wgpu::Buffer,
    old: Option<wgpu::Buffer>,
    encoder: &mut wgpu::CommandEncoder,
) -> Result<wgpu::Buffer, Error> {
    let bytes = table.size();
    let copy = match old {
        Some(old) if old.size() >= bytes => old,
        _ => gpu.checked("the picture before", || {
            gpu.device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("table before"),
                size: bytes,
                usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            })
        })?,
    };
    encoder.copy_buffer_to_buffer(table, 0, &copy, 0, bytes);
    Ok(copy)
}

/// Takes a place in the world, seen from `origin`, to its place in the picture: x and y in
/// pixels from the upper left corner, both still to be divided by z. Three rows.
fn to_picture(camera: &Camera, size: UVec2, origin: DVec3) -> [DVec4; 3] {
    let mut to_world = camera.to_world;
    to_world.translation -= origin;
    let to_camera = glam::DMat4::from(to_world.inverse()).transpose();
    let (x, y) = (to_camera.x_axis, to_camera.y_axis);
    // The camera looks along its own −Z.
    let ahead = match camera.projection {
        Projection::Perspective => -to_camera.z_axis,
        Projection::Parallel => dvec4(0.0, 0.0, 0.0, 1.0),
    };
    let low = camera.window_low.as_dvec2();
    let window = camera.window_high.as_dvec2() - low;
    let size = size.as_dvec2();
    [
        size.x / window.x * (x - low.x * ahead),
        size.y * (ahead - (y - low.y * ahead) / window.y),
        ahead,
    ]
}
