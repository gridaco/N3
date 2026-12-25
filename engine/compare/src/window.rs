//! A window that nobody sees. It works like the viewer's, at the same pace.

use std::sync::atomic::{AtomicU32, Ordering};
use std::thread;
use std::time::{Duration, Instant};

use glam::UVec2;
use n3_live::CleanPicture;
use n3_render::{Camera, Scene};
use wgpu::util::DeviceExt;

use crate::{OurError, Ours, Picture};

/// Most screens show sixty pictures a second.
const FRAME: Duration = Duration::from_nanos(1_000_000_000 / 60);

/// Four numbers of four bytes, so nothing is rounded.
const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba32Float;
const PIXEL: u32 = 16;

/// A card that is restarted drops copies, and wgpu on Metal does not say so (gfx-rs/wgpu#9545).
/// So the card writes a number behind each photo that no other one has.
const SEAL: u32 = 4;

pub struct Window {
    clean: CleanPicture,
    screen: wgpu::Texture,
    /// When the screen shows the next picture.
    next: Instant,
    /// See [`Self::pictures`], and the edition of the last one.
    pictures: u32,
    edition: Option<u64>,
}

/// What was on the screen at one moment, still on the card.
pub struct Photo {
    device: wgpu::Device,
    size: UVec2,
    buffer: wgpu::Buffer,
    bytes_per_row: u32,
    /// See [`SEAL`].
    seal: u32,
    /// For each pixel. None when it shows what was there before the last change.
    pub samples: u32,
    /// The size it was drawn at. While things move, that is smaller than the window.
    pub drawn: UVec2,
}

impl Window {
    pub fn open(ours: &Ours, size: UVec2, camera: Camera, bounces: u32) -> Result<Self, OurError> {
        let screen = ours.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("screen"),
            size: extent(size),
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: FORMAT,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
            texture_binding_view_dimension: None,
        });
        let mut live = ours.renderer.new_live_picture(size, camera)?;
        live.set_bounces(bounces);
        Ok(Self {
            clean: CleanPicture::new(&ours.device, &ours.queue, live, &CleanPicture::intel())?,
            screen,
            next: Instant::now(),
            pictures: 0,
            edition: None,
        })
    }

    /// How many pictures it has shown so far. When one only gets better, that does not count,
    /// and neither does a change that nobody has seen yet.
    pub fn pictures(&self) -> u32 {
        self.pictures
    }

    /// See [`n3_render::LivePicture::is_ready_for_changes`].
    pub fn is_ready_for_changes(&self) -> bool {
        self.clean.live().is_ready_for_changes()
    }

    /// See [`CleanPicture::show_noise`].
    pub fn show_noise(&mut self, yes: bool) {
        self.clean.show_noise(yes);
    }

    /// See [`CleanPicture::problems`].
    pub fn problems(&self) -> Vec<String> {
        self.clean.problems().collect()
    }

    /// Whether the last frame showed what it was asked for, and not what was there before.
    /// Waits until the card has painted it.
    pub fn is_up_to_date(&self) -> Result<bool, OurError> {
        let Some(best) = self.clean.live().best() else {
            return Ok(false);
        };
        match best.read_first_hit(UVec2::ZERO) {
            Ok(_) => Ok(true),
            Err(n3_render::Error::NotDrawnYet) => Ok(false),
            Err(error) => Err(error.into()),
        }
    }

    /// Does what the viewer does for each picture of the screen: the renderer goes on for
    /// the time it usually gets, and the best picture so far is painted. Then waits for the
    /// screen to be ready for the next one.
    pub fn frame(
        &mut self,
        ours: &mut Ours,
        scene: &mut Scene,
        camera: Camera,
    ) -> Result<(), OurError> {
        self.clean.live_mut().set_camera(camera);
        let budget = self.clean.live().usual_budget(scene);
        self.clean.advance(&mut ours.renderer, scene, budget)?;
        let mut encoder = ours.device.create_command_encoder(&Default::default());
        let screen = self.screen.create_view(&Default::default());
        self.clean
            .paint(&mut ours.renderer, &mut encoder, &screen, FORMAT);
        ours.queue.submit([encoder.finish()]);
        let edition = self.clean.live().quick().map(n3_render::Picture::edition);
        if edition.is_some() && edition != self.edition {
            self.edition = edition;
            self.pictures += 1;
        }
        // Who comes late for one picture of the screen has to wait for the one after it.
        let now = Instant::now();
        while self.next <= now {
            self.next += FRAME;
        }
        thread::sleep(self.next - now);
        Ok(())
    }

    /// Keeps what the window shows. The card copies it and nobody waits for that, so the
    /// window goes on as if nothing had happened.
    pub fn photo(&mut self, ours: &mut Ours) -> Photo {
        static LAST: AtomicU32 = AtomicU32::new(0);
        let size = self.clean.live().size();
        let bytes_per_row = (size.x * PIXEL).next_multiple_of(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT);
        let end = u64::from(bytes_per_row) * u64::from(size.y);
        let buffer = ours.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("photo"),
            size: end + u64::from(SEAL),
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let seal = LAST.fetch_add(1, Ordering::Relaxed);
        let sealed = ours
            .device
            .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("seal"),
                contents: &seal.to_le_bytes(),
                // The processor writes such memory itself, so that cannot get lost.
                usage: wgpu::BufferUsages::MAP_WRITE | wgpu::BufferUsages::COPY_SRC,
            });
        let mut encoder = ours.device.create_command_encoder(&Default::default());
        // The last frame did the same, but the card may have lost that one alone.
        let screen = self.screen.create_view(&Default::default());
        self.clean
            .paint(&mut ours.renderer, &mut encoder, &screen, FORMAT);
        encoder.copy_texture_to_buffer(
            self.screen.as_image_copy(),
            wgpu::TexelCopyBufferInfo {
                buffer: &buffer,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(bytes_per_row),
                    rows_per_image: None,
                },
            },
            extent(size),
        );
        encoder.copy_buffer_to_buffer(&sealed, 0, &buffer, end, u64::from(SEAL));
        ours.queue.submit([encoder.finish()]);
        let best = self.clean.live().best();
        Photo {
            device: ours.device.clone(),
            size,
            buffer,
            bytes_per_row,
            seal,
            samples: best.map_or(0, |best| best.samples()),
            drawn: best.map_or(size, |best| best.size()),
        }
    }
}

fn extent(size: UVec2) -> wgpu::Extent3d {
    wgpu::Extent3d {
        width: size.x,
        height: size.y,
        depth_or_array_layers: 1,
    }
}

impl Photo {
    /// Waits for the card and multiplies the light with the camera's exposure.
    pub fn develop(self, exposure: f32) -> Result<Picture, OurError> {
        self.buffer.map_async(wgpu::MapMode::Read, .., |_| {});
        self.device.poll(wgpu::PollType::wait_indefinitely())?;
        self.read(exposure)
    }

    /// Passes the photo on as soon as the card has taken it. Nobody waits for that, but the window
    /// has to go on, or the card is not asked.
    pub fn when_taken(self, then: impl FnOnce(Self) + Send + 'static) {
        let buffer = self.buffer.clone();
        buffer.map_async(wgpu::MapMode::Read, .., |_| then(self));
    }

    /// What it shows, multiplied with the camera's exposure. The card must have taken it.
    pub fn read(&self, exposure: f32) -> Result<Picture, OurError> {
        let bytes = self.buffer.get_mapped_range(..)?;
        let (bytes, seal) = bytes.split_at(bytes.len() - SEAL as usize);
        if seal != self.seal.to_le_bytes() {
            return Err(n3_render::Error::LostWork.into());
        }
        let rows = bytes.chunks_exact(self.bytes_per_row as usize);
        let values: Vec<f32> = rows
            .flat_map(|row| row[..(self.size.x * PIXEL) as usize].as_chunks().0)
            .map(|value| exposure * f32::from_le_bytes(*value))
            .collect();
        let (pixels, _) = values.as_chunks();
        let colors = pixels
            .iter()
            .map(|&[red, green, blue, _]| [red, green, blue]);
        Ok(Picture::new(self.size.into(), colors.collect())?)
    }
}
