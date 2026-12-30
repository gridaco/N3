//! The picture in the window, from the renderer to the screen.

use std::sync::Arc;

use glam::{DAffine3, DVec2, UVec2, Vec3, uvec2};
use n3_live::CleanPicture;
use n3_render::{Camera, Error, FirstHit, Picture, Projection, Renderer, Scene, Seen};
use wgpu::util::DeviceExt;

/// With this many samples a picture is finished, and the card can rest.
pub const ENOUGH: u32 = 1024;

/// A live picture without noise, and a copy of the last whole one it had.
#[derive(Debug)]
pub struct Canvas {
    device: wgpu::Device,
    clean: CleanPicture,
    shown: Option<Shown>,
    /// The size asked for the last time.
    wanted: UVec2,
    local: Option<Arc<[Seen]>>,
}

/// Outlines belong between the two layers. A selected edge must stay
/// orange even on the blue silhouette of its object.
pub enum Feedback {
    Backdrop(Backdrop),
    Vertices,
}

/// The geometry and grid do not change when another light sample arrives.
/// Cache their layer separately from hover, selection and point feedback.
#[derive(Debug, PartialEq)]
pub struct Backdrop {
    pub shading: n3_render::Shading,
    pub grid: Option<n3_render::Grid>,
    pub frame: Option<f64>,
    pub surfaces: usize,
    pub scale: f32,
    pub through: bool,
    pub active: Option<String>,
}

/// What a [`Screen`] can show.
#[derive(Debug)]
pub struct Shown {
    size: UVec2,
    /// Linear light.
    color: wgpu::TextureView,
    /// Where the selection is.
    selection: wgpu::TextureView,
    hover: Option<wgpu::TextureView>,
    hovering: bool,
    overlay: Option<wgpu::TextureView>,
    inspecting: bool,
    backdrop: Option<wgpu::TextureView>,
    changed_backdrop: bool,
    cached: Option<(u64, Backdrop)>,
}

/// Enough for lamps and for the smallest shades.
const COLOR: wgpu::TextureFormat = wgpu::TextureFormat::Rgba16Float;
const SELECTION: wgpu::TextureFormat = wgpu::TextureFormat::R8Unorm;

/// Until it is told what to look at.
fn no_camera() -> Camera {
    Camera::centered(DAffine3::IDENTITY, Projection::Perspective, 1.0, 1.0)
}

impl Shown {
    fn new(device: &wgpu::Device, size: UVec2) -> Self {
        Self {
            size,
            color: texture(device, size, "canvas", COLOR),
            selection: texture(device, size, "selection", SELECTION),
            hover: None,
            hovering: false,
            overlay: None,
            inspecting: false,
            backdrop: None,
            changed_backdrop: false,
            cached: None,
        }
    }

    /// A picture in linear light in which nothing is selected.
    pub fn without_selection(device: &wgpu::Device, picture: &wgpu::Texture) -> Self {
        let size = uvec2(picture.width(), picture.height());
        Self {
            size,
            color: picture.create_view(&Default::default()),
            selection: texture(device, size, "no selection", SELECTION),
            hover: None,
            hovering: false,
            overlay: None,
            inspecting: false,
            backdrop: None,
            changed_backdrop: false,
            cached: None,
        }
    }
}

/// An empty one to paint on.
fn texture(
    device: &wgpu::Device,
    size: UVec2,
    label: &str,
    format: wgpu::TextureFormat,
) -> wgpu::TextureView {
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some(label),
        size: wgpu::Extent3d {
            width: size.x,
            height: size.y,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
        view_formats: &[],
        texture_binding_view_dimension: None,
    });
    texture.create_view(&Default::default())
}

impl Canvas {
    pub fn new(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        renderer: &Renderer,
        size: UVec2,
    ) -> Result<Self, Error> {
        let live = renderer.new_live_picture(size, no_camera())?;
        Ok(Self {
            device: device.clone(),
            clean: CleanPicture::new(device, queue, live, &crate::bundle::intel())?,
            shown: None,
            wanted: size,
            local: None,
        })
    }

    /// The size of the pictures that are drawn now.
    pub fn size(&self) -> UVec2 {
        self.clean.live().size()
    }

    /// See [`CleanPicture::problems`].
    pub fn problems(&self) -> impl Iterator<Item = String> {
        self.clean.problems()
    }

    /// See [`CleanPicture::show_noise`].
    pub fn show_noise(&mut self, yes: bool) {
        self.clean.show_noise(yes);
    }

    /// Asks for another size, at every frame. While a window is dragged larger, that
    /// changes all the time. So new pictures begin when it was the same twice.
    pub fn fit(&mut self, renderer: &Renderer, size: UVec2) -> Result<(), Error> {
        if self.size() != size && self.wanted == size {
            let live = renderer.new_live_picture(size, no_camera())?;
            self.clean.go_on_with(live)?;
            self.local = None;
        }
        self.wanted = size;
        Ok(())
    }

    /// See [`n3_render::LivePicture::is_ready_for_changes`].
    pub fn is_ready_for_changes(&self) -> bool {
        self.clean.live().is_ready_for_changes()
    }

    /// How many samples each pixel has. Zero while nothing is shown yet.
    pub fn samples(&self) -> u32 {
        let best = self.clean.live().best();
        best.map_or(0, |picture| picture.samples())
    }

    pub fn is_finished(&self) -> bool {
        self.shows_samples(ENOUGH)
    }

    /// Whether there is nothing left to do: the picture is finished, and so is the line around what
    /// is selected.
    pub fn can_rest(&self) -> bool {
        let is_smooth = |full: &Picture| full.has_smooth_masks() || !full.keeps_masks();
        self.is_finished() && self.clean.live().full().is_some_and(is_smooth)
    }

    /// See [`CleanPicture::is_finished`].
    pub fn shows_samples(&self, count: u32) -> bool {
        self.clean.is_finished(count)
    }

    /// See [`Picture::edition`]. `None` while there is no picture.
    pub fn edition(&self) -> Option<u64> {
        self.clean.live().best().map(Picture::edition)
    }

    /// Whether the picture is one through this camera, not an earlier one.
    pub fn shows(&self, camera: &Camera) -> bool {
        let best = self.clean.live().best();
        best.is_some_and(|picture| picture.camera() == camera)
    }

    /// Whether the card has painted all of the picture. In a heavy scene it may have given up a
    /// part, which comes a little later then. Waits for the card.
    pub fn is_drawn(&self) -> Result<bool, Error> {
        Ok(self.first_hit(DVec2::ZERO)?.is_some())
    }

    /// Whether the picture has all its pixels. It gets them last, so it also shows the latest
    /// state of everything.
    #[cfg(test)]
    pub fn is_sharp(&self) -> bool {
        let best = self.clean.live().best();
        let size = self.size();
        best.is_some_and(|picture| picture.size() == size && !picture.is_provisional())
    }

    /// The full resolution picture before denoising, display exposure or outlines.
    #[cfg(test)]
    pub fn full(&self) -> Option<&Picture> {
        self.clean.live().full()
    }

    /// Whether there is anything selected. The line around that gets smooth a few samples later,
    /// also when the picture was finished before. It takes so much memory that there should not be
    /// any for a line that nobody sees.
    pub fn outline(&mut self, yes: bool) -> Result<(), Error> {
        self.clean.live_mut().keep_masks(yes)
    }

    /// Only the live picture has a scope. Hidden things still light the subject.
    pub fn isolate(&mut self, local: Option<&Arc<[Seen]>>) -> bool {
        match (self.local.as_ref(), local) {
            (None, None) => return false,
            (Some(old), Some(new)) if Arc::ptr_eq(old, new) => return false,
            (_, Some(parts)) => self.clean.live_mut().show_only(parts),
            (_, None) => self.clean.live_mut().leave_out(&[]),
        }
        self.local = local.cloned();
        true
    }

    pub fn best(&self) -> Option<&Picture> {
        self.clean.live().best()
    }

    /// See [`CleanPicture::advance`].
    pub fn draw(
        &mut self,
        renderer: &mut Renderer,
        scene: &mut Scene,
        camera: Camera,
    ) -> Result<(), Error> {
        self.clean.live_mut().set_camera(camera);
        let budget = self.clean.live().usual_budget(scene);
        self.clean.advance(renderer, scene, budget)
    }

    /// Copies the best picture there is. Without one, the last copy stays.
    pub fn copy(
        &mut self,
        renderer: &mut Renderer,
        selected: &[Seen],
        hover: &[Seen],
        encoder: &mut wgpu::CommandEncoder,
    ) {
        let Some(picture) = self.clean.live().best() else {
            return;
        };
        let size = self.clean.live().size();
        self.shown.take_if(|shown| shown.size != size);
        let device = &self.device;
        let shown = self.shown.get_or_insert_with(|| Shown::new(device, size));
        renderer.paint_mask(picture, selected, encoder, &shown.selection, SELECTION);
        shown.inspecting = false;
        shown.changed_backdrop = false;
        shown.hovering = !hover.is_empty();
        if shown.hovering {
            let mask = shown
                .hover
                .get_or_insert_with(|| texture(device, size, "hover", SELECTION));
            renderer.paint_mask(picture, hover, encoder, mask, SELECTION);
        }
        self.clean.paint(renderer, encoder, &shown.color, COLOR);
    }

    /// The renderer draws the control mesh in its own transparent layer.
    /// It never enters the denoiser, live sample history or the exported image.
    pub fn feedback(
        &mut self,
        layer: Feedback,
        encoder: &mut wgpu::CommandEncoder,
        paint: impl FnOnce(&Picture, &mut wgpu::RenderPass),
    ) {
        let (Some(shown), Some(picture)) = (&mut self.shown, self.clean.live().best()) else {
            return;
        };
        let (slot, used) = match layer {
            Feedback::Backdrop(key) => {
                let key = (picture.edition(), key);
                if shown.cached.as_ref() == Some(&key) {
                    shown.changed_backdrop = true;
                    return;
                }
                shown.cached = Some(key);
                (&mut shown.backdrop, &mut shown.changed_backdrop)
            }
            Feedback::Vertices => (&mut shown.overlay, &mut shown.inspecting),
        };
        let target = slot.get_or_insert_with(|| {
            texture(
                &self.device,
                shown.size,
                "inspection",
                wgpu::TextureFormat::Rgba8Unorm,
            )
        });
        *used = true;
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("inspection"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: target,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                    store: wgpu::StoreOp::Store,
                },
            })],
            ..Default::default()
        });
        paint(picture, &mut pass);
    }

    /// The last copy that was made.
    pub fn shown(&self) -> Option<&Shown> {
        self.shown.as_ref()
    }

    /// What is at a place that goes from (0, 0) in the upper left corner to (1, 1) in the
    /// lower right one. Waits for the card.
    pub fn first_hit(&self, place: DVec2) -> Result<Option<FirstHit>, Error> {
        let Some(picture) = self.clean.live().best() else {
            return Ok(None);
        };
        let size = picture.size();
        let pixel = (place * size.as_dvec2()).as_uvec2();
        once_drawn(picture.read_first_hit(pixel.min(size - UVec2::ONE)))
    }

    /// How many meters ahead of the camera the thing at a place is. Waits for the card.
    pub fn depth_at(&self, place: DVec2) -> Result<Option<f64>, Error> {
        let hit = self.first_hit(place)?;
        let hit = hit.filter(|hit| hit.seen.is_some());
        Ok(hit.map(|hit| hit.depth.into()))
    }

    /// The exposure, in stops, that makes most of what is lit neither dark nor blinding.
    /// Waits for the card. `None` while there is no picture, or a black one.
    pub fn fitting_exposure(&self) -> Result<Option<f32>, Error> {
        let Some(picture) = self.clean.live().best() else {
            return Ok(None);
        };
        let Some(colors) = once_drawn(picture.read_color())? else {
            return Ok(None);
        };
        let seen = picture.read_first_hits()?;
        Ok(fitting_exposure(&colors, &seen, picture.size()))
    }
}

/// `None` while some pixels still wait for their first sample.
fn once_drawn<T>(answer: Result<T, Error>) -> Result<Option<T>, Error> {
    match answer {
        Err(Error::NotDrawnYet) => Ok(None),
        answer => answer.map(Some),
    }
}

/// The brightest twentieth of all surfaces becomes almost white. Lamps and the sky do not
/// count unless there is nothing else, because they are meant to be brighter than the rest.
pub fn fitting_exposure(colors: &[Vec3], seen: &[FirstHit], size: UVec2) -> Option<f32> {
    // The first samples are noisy, and noise looks like brightness. So this looks at
    // blocks of eight by eight pixels.
    const BLOCK: usize = 8;
    let width = size.x as usize;
    let blocks = (size.y as usize).div_ceil(BLOCK) * width.div_ceil(BLOCK);
    // For surfaces and for all: the sum, and how many pixels there are.
    let mut sums = [
        vec![(Vec3::ZERO, 0u32); blocks],
        vec![(Vec3::ZERO, 0); blocks],
    ];
    let is_surface = |i: usize| matches!(seen[i].seen, Some(Seen::Object(_)));
    for (i, color) in colors.iter().enumerate() {
        let (x, y) = (i % width, i / width);
        let block = y / BLOCK * width.div_ceil(BLOCK) + x / BLOCK;
        // A pixel also shows a little of its neighbors, and next to a lamp that is a lot.
        let mut around = (y.saturating_sub(1)..=y + 1)
            .flat_map(|y| (x.saturating_sub(1)..=x + 1).map(move |x| (x, y)))
            .filter(|&(x, y)| x < width && y < size.y as usize);
        let is_only_surface = around.all(|(x, y)| is_surface(y * width + x));
        for (sums, counts) in sums.iter_mut().zip([is_only_surface, true]) {
            if counts {
                sums[block].0 += *color;
                sums[block].1 += 1;
            }
        }
    }
    sums.iter().find_map(|sums| {
        let means = sums.iter().filter(|(_, count)| *count > 0);
        let brightness = means.map(|(sum, count)| {
            let [red, green, blue] = (*sum / *count as f32).to_array();
            0.2126 * red + 0.7152 * green + 0.0722 * blue
        });
        let mut lit: Vec<f32> = brightness.filter(|&level| level > 0.0).collect();
        lit.sort_by(f32::total_cmp);
        let bright = lit.get(lit.len().saturating_sub(1) * 95 / 100)?;
        Some(((0.8 / bright).log2() * 10.0).round() / 10.0)
    })
}

/// How a canvas is shown.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Look {
    /// In stops: one more is twice as bright.
    pub exposure: f32,
    /// The line around the selection, in sRGB.
    pub line_color: Vec3,
    /// In pixels.
    pub line_width: f32,
}

impl Look {
    /// For a picture in which nothing is selected.
    pub fn plain(exposure: f32) -> Self {
        Self {
            exposure,
            line_color: Vec3::ZERO,
            line_width: 0.0,
        }
    }
}

/// Matches `Look` in the shader.
#[derive(Debug, Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
#[repr(C)]
struct LookRow {
    corner: [f32; 2],
    size: [f32; 2],
    line_color: [f32; 3],
    line_width: f32,
    exposure: f32,
    hovering: u32,
    inspecting: u32,
    changed_backdrop: u32,
}

/// Shows canvases on textures of one format.
#[derive(Debug)]
pub struct Screen {
    device: wgpu::Device,
    layout: wgpu::BindGroupLayout,
    pipeline: wgpu::RenderPipeline,
}

impl Screen {
    /// `format` holds colors as a screen takes them. It must not convert them itself.
    pub fn new(device: &wgpu::Device, format: wgpu::TextureFormat) -> Self {
        assert!(
            !format.has_srgb_suffix(),
            "the shader already makes them sRGB"
        );
        let shader = device.create_shader_module(wgpu::include_wgsl!("screen.wgsl"));
        let entry = |binding, ty| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::FRAGMENT,
            ty,
            count: None,
        };
        let texture = wgpu::BindingType::Texture {
            sample_type: wgpu::TextureSampleType::Float { filterable: false },
            view_dimension: wgpu::TextureViewDimension::D2,
            multisampled: false,
        };
        let uniform = wgpu::BindingType::Buffer {
            ty: wgpu::BufferBindingType::Uniform,
            has_dynamic_offset: false,
            min_binding_size: None,
        };
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("screen"),
            entries: &[
                entry(0, texture),
                entry(1, texture),
                entry(2, uniform),
                entry(3, texture),
                entry(4, texture),
                entry(5, texture),
            ],
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("screen"),
            bind_group_layouts: &[Some(&layout)],
            immediate_size: 0,
        });
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("screen"),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("cover"),
                compilation_options: Default::default(),
                buffers: &[],
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("show"),
                compilation_options: Default::default(),
                targets: &[Some(format.into())],
            }),
            primitive: Default::default(),
            depth_stencil: None,
            multisample: Default::default(),
            multiview_mask: None,
            cache: None,
        });
        Self {
            device: device.clone(),
            layout,
            pipeline,
        }
    }

    /// Shows a picture on a part of the target: left, top, width and height, in pixels.
    pub fn show(
        &self,
        shown: &Shown,
        look: &Look,
        [left, top, width, height]: [u32; 4],
        pass: &mut wgpu::RenderPass,
    ) {
        if width == 0 || height == 0 {
            return;
        }
        let row = LookRow {
            corner: [left as f32, top as f32],
            size: [width as f32, height as f32],
            line_color: look.line_color.into(),
            line_width: look.line_width,
            exposure: look.exposure.exp2(),
            hovering: shown.hovering.into(),
            inspecting: shown.inspecting.into(),
            changed_backdrop: shown.changed_backdrop.into(),
        };
        let content = wgpu::util::BufferInitDescriptor {
            label: Some("look"),
            contents: bytemuck::bytes_of(&row),
            usage: wgpu::BufferUsages::UNIFORM,
        };
        let row = self.device.create_buffer_init(&content);
        let entry = |binding, resource| wgpu::BindGroupEntry { binding, resource };
        let group = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("screen"),
            layout: &self.layout,
            entries: &[
                entry(0, wgpu::BindingResource::TextureView(&shown.color)),
                entry(1, wgpu::BindingResource::TextureView(&shown.selection)),
                entry(2, row.as_entire_binding()),
                entry(
                    3,
                    wgpu::BindingResource::TextureView(
                        shown.hover.as_ref().unwrap_or(&shown.selection),
                    ),
                ),
                entry(
                    4,
                    wgpu::BindingResource::TextureView(
                        shown.overlay.as_ref().unwrap_or(&shown.color),
                    ),
                ),
                entry(
                    5,
                    wgpu::BindingResource::TextureView(
                        shown.backdrop.as_ref().unwrap_or(&shown.color),
                    ),
                ),
            ],
        });
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(0, &group, &[]);
        pass.set_scissor_rect(left, top, width, height);
        pass.draw(0..3, 0..1);
    }
}

#[cfg(test)]
mod tests {
    use glam::{dvec2, vec3};
    use n3_render::{Material, Object, RaySearch, Shape, Sky};

    use super::*;
    use crate::testing::{FORMAT, Target, gpu, wait};

    const LINE: Vec3 = vec3(0.0, 1.0, 0.0);

    /// Shows a square in front of an evenly bright sky on the right side of a target of
    /// 90 by 40 pixels, where it takes 80 of them. Returns the canvas as well.
    fn shown(size: UVec2, exposure: f32, is_selected: bool) -> (Canvas, Vec<[u8; 3]>) {
        shown_from(0.0, 1, size, exposure, is_selected)
    }

    /// The same from so many meters farther to the right, with at least so many samples.
    fn shown_from(
        step: f64,
        samples: u32,
        size: UVec2,
        exposure: f32,
        is_selected: bool,
    ) -> (Canvas, Vec<[u8; 3]>) {
        let (device, queue) = gpu();
        let mut renderer = Renderer::new(device, queue, RaySearch::Software).unwrap();
        let mut scene = renderer.new_scene().unwrap();
        let sky = Sky {
            light: Vec3::ZERO,
            backdrop: Some(vec3(0.5, 0.2140, 4.0)),
        };
        scene.set_sky(sky).unwrap();
        let points = [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)];
        let square = scene.add_shape(&Shape {
            points: &points.map(|(x, y)| vec3(x, y, -2.0)),
            triangles: &[[0, 1, 2], [0, 2, 3]],
            normals: None,
            named: &[],
        });
        let material = scene
            .add_material(Material::matte(Vec3::splat(0.8)))
            .unwrap();
        let square = scene.add_object(Object {
            shape: square.unwrap(),
            material,
            to_world: DAffine3::IDENTITY,
        });
        let selected = if is_selected {
            vec![Seen::Object(square.unwrap())]
        } else {
            Vec::new()
        };

        let to_world = DAffine3::from_translation(step * glam::DVec3::X);
        let camera = Camera::centered(to_world, Projection::Perspective, 2.0, 2.0);
        let mut canvas = Canvas::new(device, queue, &renderer, size).unwrap();
        // The noise removers are not exact.
        canvas.show_noise(true);
        canvas.outline(is_selected).unwrap();
        while !canvas.is_sharp() || canvas.samples() < samples {
            canvas.draw(&mut renderer, &mut scene, camera).unwrap();
            wait();
        }
        let target = Target::new(uvec2(90, 40));
        let mut encoder = device.create_command_encoder(&Default::default());
        canvas.copy(&mut renderer, &selected, &[], &mut encoder);
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: &target.view,
                depth_slice: None,
                resolve_target: None,
                ops: Default::default(),
            })],
            ..Default::default()
        });
        let look = Look {
            exposure,
            line_color: LINE,
            line_width: 2.0,
        };
        let area = [10, 0, 80, 40];
        Screen::new(device, FORMAT).show(canvas.shown().unwrap(), &look, area, &mut pass);
        drop(pass);
        queue.submit([encoder.finish()]);
        (canvas, target.read())
    }

    /// The pixel of the canvas at a place, as it is on the target.
    fn at(pixels: &[[u8; 3]], x: usize, y: usize) -> [u8; 3] {
        pixels[y * 90 + 10 + x]
    }

    #[track_caller]
    fn assert_close(shown: [u8; 3], expected: [u8; 3]) {
        let close = (0..3).all(|i| shown[i].abs_diff(expected[i]) <= 1);
        assert!(close, "{shown:?} {expected:?}");
    }

    #[test]
    fn light_is_shown_like_on_the_comparison_sheets() {
        let (_, pixels) = shown(uvec2(80, 40), 0.0, false);
        // Half the light is 188 of 255 on a screen, and 0.2140 is the middle.
        assert_close(at(&pixels, 2, 2), [188, 127, 255]);
        assert_close(at(&pixels, 40, 20), [0; 3]);
        // Nothing is shown beside the canvas.
        assert_eq!(pixels[5 * 90 + 9], [0; 3]);

        let (_, darker) = shown(uvec2(80, 40), -1.0, false);
        assert_close(at(&darker, 2, 2), [137, 92, 255]);
    }

    #[test]
    fn a_line_surrounds_the_selection() {
        // The square covers the pixels from 30 to 50 and from 10 to 30.
        let (_, pixels) = shown(uvec2(80, 40), 0.0, true);
        for (x, y) in [(28, 20), (29, 20), (50, 20), (51, 20), (40, 9), (40, 31)] {
            assert_eq!(at(&pixels, x, y), [0, 255, 0], "{x} {y}");
        }
        for (x, y) in [(26, 20), (53, 20), (40, 6)] {
            assert_close(at(&pixels, x, y), [188, 127, 255]);
        }
        for (x, y) in [(31, 20), (40, 20), (48, 28)] {
            assert_close(at(&pixels, x, y), [0; 3]);
        }
    }

    /// The left edge of the square runs through the middle of a column of pixels, and half of the
    /// line is there.
    #[test]
    fn the_line_ends_where_the_selection_starts() {
        let half_a_pixel = -0.05;
        let (_, pixels) = shown_from(half_a_pixel, 16, uvec2(80, 40), 0.0, true);
        let here: Vec<[u8; 3]> = (12..28).map(|y| at(&pixels, 30, y)).collect();
        for (channel, line) in [0, 255, 0].into_iter().enumerate() {
            let sum: u32 = here.iter().map(|pixel| u32::from(pixel[channel])).sum();
            let mean = sum as f32 / here.len() as f32;
            // Without the line, half of the sky is there.
            let sky = [137.0, 92.0, 255.0][channel];
            let right = (sky + line as f32) / 2.0;
            assert!((mean - right).abs() < 12.0, "{mean}, not {right}: {here:?}");
        }
        assert_eq!(at(&pixels, 29, 20), [0, 255, 0]);
        assert_close(at(&pixels, 32, 20), [0; 3]);
    }

    #[test]
    fn a_picture_of_another_size_covers_the_window() {
        // Half as large, and with other proportions: it loses something on both sides.
        let (_, pixels) = shown(uvec2(60, 20), 0.0, true);
        assert_close(at(&pixels, 0, 0), [188, 127, 255]);
        assert_close(at(&pixels, 79, 39), [188, 127, 255]);
        assert_close(at(&pixels, 40, 20), [0; 3]);
    }

    #[test]
    fn it_knows_what_is_where() {
        let (canvas, _) = shown(uvec2(80, 40), 0.0, false);
        let depth = canvas.depth_at(dvec2(0.5, 0.5)).unwrap();
        assert_eq!(depth, Some(2.0));
        assert_eq!(canvas.depth_at(dvec2(0.05, 0.5)).unwrap(), None);
        assert_eq!(canvas.depth_at(dvec2(1.0, 1.0)).unwrap(), None);
        // The square is black, so the sky decides how bright everything is.
        let sky = 0.2126 * 0.5 + 0.7152 * 0.2140 + 0.0722 * 4.0;
        let exposure = canvas.fitting_exposure().unwrap().unwrap();
        assert!((exposure - f32::log2(0.8 / sky)).abs() < 0.06, "{exposure}");
    }

    #[test]
    fn surfaces_decide_the_exposure_and_the_sky_does_not() {
        let (canvas, _) = shown(uvec2(80, 40), 0.0, false);
        let hits = canvas.clean.live().best().unwrap();
        let hits = hits.read_first_hits().unwrap();
        let (surface, sky) = (hits[20 * 80 + 40], hits[0]);
        // Something very bright above, and a wall below.
        let size = uvec2(80, 80);
        let half = 80 * 40;
        let colors = [
            vec![Vec3::splat(5000.0); half],
            vec![Vec3::splat(0.1); half],
        ]
        .concat();
        let seen = [vec![sky; half], vec![surface; half]].concat();
        assert_eq!(fitting_exposure(&colors, &seen, size), Some(3.0));
        let darkness = vec![Vec3::ZERO; 2 * half];
        assert_eq!(fitting_exposure(&darkness, &seen, size), None);
    }
}
