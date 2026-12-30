//! A window that only exists in memory.

use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock};

use egui::epaint::ClippedShape;
use egui::{Event, Key, Modifiers, PointerButton, Pos2, RawInput, Rect, Shape, Vec2, pos2, vec2};
use glam::{UVec2, dvec2, uvec2};
use n3_render::{Needs, RaySearch};

use crate::app::{App, Frame};
use crate::canvas::Canvas;

pub const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Bgra8Unorm;

/// One real device, shared by all tests so they do not each open their own.
pub fn gpu() -> &'static (wgpu::Device, wgpu::Queue) {
    static GPU: OnceLock<(wgpu::Device, wgpu::Queue)> = OnceLock::new();
    GPU.get_or_init(|| {
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
        let adapter = pollster::block_on(instance.request_adapter(&Default::default()));
        let adapter = adapter.expect("these tests need a graphics card");
        let needs = Needs::of(&adapter, RaySearch::Software);
        let device = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
            label: Some("viewer tests"),
            required_features: needs.features,
            required_limits: needs.limits,
            ..Default::default()
        }));
        device.expect("the graphics card refused what the renderer needs")
    })
}

/// A texture to paint on, which can be looked at afterwards.
pub struct Target {
    texture: wgpu::Texture,
    pub view: wgpu::TextureView,
    size: UVec2,
}

impl Target {
    pub fn new(size: UVec2) -> Self {
        let texture = gpu().0.create_texture(&wgpu::TextureDescriptor {
            label: Some("window"),
            size: wgpu::Extent3d {
                width: size.x,
                height: size.y,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: FORMAT,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
            texture_binding_view_dimension: None,
        });
        let view = texture.create_view(&Default::default());
        Self {
            texture,
            view,
            size,
        }
    }

    /// Red, green and blue of every pixel, row by row.
    pub fn read(&self) -> Vec<[u8; 3]> {
        let (device, queue) = gpu();
        let row = (4 * self.size.x).next_multiple_of(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT);
        let copy = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("copy to read"),
            size: u64::from(row * self.size.y),
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let mut encoder = device.create_command_encoder(&Default::default());
        encoder.copy_texture_to_buffer(
            self.texture.as_image_copy(),
            wgpu::TexelCopyBufferInfo {
                buffer: &copy,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(row),
                    rows_per_image: None,
                },
            },
            self.texture.size(),
        );
        encoder.map_buffer_on_submit(&copy, wgpu::MapMode::Read, .., |_| {});
        queue.submit([encoder.finish()]);
        wait();
        let bytes = copy.get_mapped_range(..).unwrap();
        bytes
            .chunks_exact(row as usize)
            .flat_map(|row| row[..4 * self.size.x as usize].as_chunks::<4>().0)
            .map(|&[blue, green, red, _]| [red, green, blue])
            .collect()
    }
}

/// Waits until the card has done everything.
pub fn wait() {
    let everything = wgpu::PollType::wait_indefinitely();
    gpu().0.poll(everything).unwrap();
}

/// A wall that is black at first, and hair that only comes with the light.
pub const DAWN: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/src/testing/dawn.usda");

pub fn fixture(name: &str) -> PathBuf {
    PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../../fixtures/usd/")).join(name)
}

/// Every text and where it is.
pub fn texts(shapes: &[ClippedShape]) -> Vec<(String, Rect)> {
    fn collect(shape: &Shape, texts: &mut Vec<(String, Rect)>) {
        match shape {
            Shape::Vec(shapes) => shapes.iter().for_each(|shape| collect(shape, texts)),
            Shape::Text(text) => texts.push((
                text.galley.text().to_owned(),
                text.galley.rect.translate(text.pos.to_vec2()),
            )),
            _ => {}
        }
    }
    let mut texts = Vec::new();
    for clipped in shapes {
        collect(&clipped.shape, &mut texts);
    }
    texts
}

/// The app in a window of 800 by 400 points, which are pixels here.
pub struct TestWindow {
    pub app: App,
    /// The window has its size.
    pub target: Target,
    pub pixels_per_point: f32,
    /// Optional recording of the actual render target for guide review.
    pub recording: Option<std::fs::File>,
    /// Keys that somebody holds down.
    pub held: Modifiers,
    /// A file that falls into the window before the next frame.
    pub dropped: Option<PathBuf>,
    /// In seconds.
    pub time: f64,
}

#[derive(Debug)]
struct Dropped(PathBuf);

impl egui::DroppedFile for Dropped {
    fn path(&self) -> &Path {
        &self.0
    }

    fn bytes(&self) -> Result<Vec<u8>, String> {
        Err("only its path counts".to_owned())
    }
}

pub const SIZE: UVec2 = uvec2(800, 400);
/// The part of it that shows the picture, unless there is something to play below it.
pub const PICTURE: UVec2 = uvec2(520, 400);

impl TestWindow {
    pub fn open(scene: &str) -> Self {
        let (device, queue) = gpu();
        let mut app = App::new(device, queue, FORMAT).unwrap();
        app.open(&fixture(scene));
        app.read();
        Self {
            app,
            target: Target::new(SIZE),
            pixels_per_point: 1.0,
            recording: None,
            held: Modifiers::NONE,
            dropped: None,
            time: 0.0,
        }
    }

    /// One frame, sixty of which make a second.
    pub fn frame(&mut self, events: impl Into<Vec<Event>>) -> Frame {
        self.time += 1.0 / 60.0;
        let size = self.target.size;
        let points = vec2(size.x as f32, size.y as f32) / self.pixels_per_point;
        let dropped = self.dropped.take().map(|path| Arc::new(Dropped(path)) as _);
        let mut events = events.into();
        // A synthetic change on every empty frame would itself request a
        // repaint, hiding whether a finished window really goes idle.
        if !events.is_empty() || self.app.context().input(|i| i.modifiers) != self.held {
            events.insert(0, Event::ModifiersChanged(self.held));
        }
        let mut input = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, points)),
            time: Some(self.time),
            focused: true,
            events,
            dropped_files: dropped.into_iter().collect(),
            ..Default::default()
        };
        input
            .viewports
            .get_mut(&egui::ViewportId::ROOT)
            .unwrap()
            .native_pixels_per_point = Some(self.pixels_per_point);
        let frame = self.app.update(input, size);
        self.app.paint(&self.target.view);
        wait();
        assert_eq!(self.app.problem, None);
        if let Some(output) = &mut self.recording {
            use std::io::Write;
            output
                .write_all(bytemuck::cast_slice(&self.target.read()))
                .unwrap();
        }
        frame
    }

    pub fn frames(&mut self, count: usize) {
        for _ in 0..count {
            self.frame([]);
        }
    }

    /// Frames until the picture shows how everything is now, with this many samples for each
    /// pixel. How many it takes depends on how busy other programs keep the card.
    pub fn settle(&mut self, samples: u32) {
        let is_there = |canvas: &Canvas| canvas.shows_samples(samples);
        for _ in 0..10_000 {
            self.frame([]);
            if self.app.canvas.as_ref().is_some_and(is_there) {
                return;
            }
        }
        panic!("the picture never gets there");
    }

    /// Presses the left button, moves with it and lets go.
    pub fn drag(&mut self, from: Pos2, by: Vec2) {
        self.press(from);
        for step in 1..=4 {
            self.frame([Event::PointerMoved(from + by * (step as f32 / 4.0))]);
        }
        self.release(from + by);
    }

    /// A busy renderer may receive all of these events together.
    pub fn quick_drag(&mut self, from: Pos2, to: Pos2) {
        self.frame([
            Event::PointerMoved(from),
            self.button(from, true),
            Event::PointerMoved(to),
            self.button(to, false),
        ]);
    }

    pub fn press(&mut self, at: Pos2) {
        self.frame([Event::PointerMoved(at)]);
        self.frame([self.button(at, true)]);
    }

    pub fn release(&mut self, at: Pos2) {
        self.frame([self.button(at, false)]);
    }

    fn button(&self, pos: Pos2, pressed: bool) -> Event {
        Event::PointerButton {
            pos,
            button: PointerButton::Primary,
            pressed,
            modifiers: self.held,
        }
    }

    pub fn click(&mut self, at: Pos2) {
        self.drag(at, Vec2::ZERO);
    }

    /// Presses a key together with some that are held down.
    pub fn key(&mut self, held: Modifiers, key: Key) {
        self.keys(held, key, 1);
    }

    /// The same several times before the next frame comes.
    pub fn keys(&mut self, held: Modifiers, key: Key, times: usize) {
        let before = std::mem::replace(&mut self.held, held);
        let press = [true, false].map(|pressed| Event::Key {
            key,
            physical_key: None,
            pressed,
            repeat: false,
            modifiers: held,
        });
        self.frame(vec![press; times].concat());
        self.held = before;
    }

    /// The middle of the first text that begins like this.
    pub fn text(&self, start: &str) -> Pos2 {
        let texts = &self.app.texts;
        let place = self.find_text(start);
        place.unwrap_or_else(|| panic!("{start} is not among {texts:?}"))
    }

    pub fn has_text(&self, start: &str) -> bool {
        self.find_text(start).is_some()
    }

    fn find_text(&self, start: &str) -> Option<Pos2> {
        let mut texts = self.app.texts.iter();
        let (_, place) = texts.find(|(text, _)| text.starts_with(start))?;
        Some(place.center())
    }

    fn picture(&self) -> UVec2 {
        let [_, _, width, height] = self.app.area;
        uvec2(width, height)
    }

    /// What the picture shows at a place of the window, by its name in the file.
    pub fn thing_at(&mut self, at: Pos2) -> Option<String> {
        let [x, y, ..] = self.app.area;
        let at = at * self.pixels_per_point - vec2(x as f32, y as f32);
        let place = dvec2(at.x.into(), at.y.into()) / self.picture().as_dvec2();
        let canvas = self.app.canvas.as_ref().unwrap();
        let seen = canvas.first_hit(place).unwrap()?.seen?;
        self.app.world.as_mut().unwrap().thing(seen)
    }

    /// The middle of what the picture shows of something.
    pub fn middle_of(&mut self, path: &str) -> Pos2 {
        self.middle_where(|other| other == path)
    }

    /// The middle of all places that show something with such a path.
    pub fn middle_where(&mut self, is_wanted: impl Fn(&str) -> bool) -> Pos2 {
        let mut on_it = self.places_of(is_wanted);
        assert!(!on_it.is_empty(), "it is not in the picture");
        on_it.swap_remove(on_it.len() / 2)
    }

    /// Whether something with such a path is in the picture.
    pub fn shows(&mut self, is_wanted: impl Fn(&str) -> bool) -> bool {
        !self.places_of(is_wanted).is_empty()
    }

    fn places_of(&mut self, is_wanted: impl Fn(&str) -> bool) -> Vec<Pos2> {
        let picture = self.picture();
        let places = (5..picture.y).step_by(10);
        let places = places.flat_map(|y| (5..picture.x).step_by(10).map(move |x| (x, y)));
        let [left, top, ..] = self.app.area;
        let scale = self.pixels_per_point;
        let places = places.map(|(x, y)| pos2((left + x) as f32 / scale, (top + y) as f32 / scale));
        places
            .filter(|&at| self.thing_at(at).is_some_and(|path| is_wanted(&path)))
            .collect()
    }
}
