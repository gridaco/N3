//! Everything the window shows and does. It only gets input and a texture to paint on, so
//! tests can use it without a window.

mod display;
mod navigation;
mod rulers;
mod selection;
mod vertices;
mod workspace;
pub(crate) use selection::Hover;
mod still;

use std::path::{Path, PathBuf};
use std::time::Duration;

use egui::epaint::{ImageDelta, TextureAtlas};
use egui::{
    CentralPanel, PlatformOutput, Pos2, RawInput, Rect, Sense, TextureId, TexturesDelta, Ui,
    ViewportId,
};
use glam::{DVec2, UVec2, Vec3, dvec2, uvec2};
use n3_render::{Camera, RaySearch, Renderer};

use crate::Error;
use crate::canvas::{Canvas, Look, Screen};
use crate::hands::{Hands, Motion};
use crate::inspector::{Selected, Tree};
use crate::interface::{Painted, Painter, pixels};
use crate::player::Player;
use crate::theme;
use crate::view::View;
use crate::world::{World, name_of, stops};

/// Radians for each point a hand moves.
const TURN: f64 = 0.007;

#[derive(Debug)]
pub struct App {
    device: wgpu::Device,
    queue: wgpu::Queue,
    context: egui::Context,
    painter: Painter,
    screen: Screen,
    renderer: Renderer,

    pub(crate) samples: Option<PathBuf>,
    pub(crate) world: Option<World>,
    pub(crate) canvas: Option<Canvas>,
    /// Where the picture is in the window, in pixels: left, top, width and height.
    pub(crate) area: [u32; 4],
    /// What the last frame asked for.
    asked: Option<(Camera, u64)>,

    view: View,
    nav: crate::view::Navigation,
    keys: navigation::Keys,
    /// The camera of the file that the view still shows, by its path.
    pub(crate) camera: Option<String>,
    /// The next picture that shows this view will tell how far away its middle is.
    needs_distance: bool,
    /// In stops, chosen in the window.
    pub(crate) exposure: f32,
    /// The exposure of the file's camera, also in stops. It stays when somebody looks
    /// elsewhere, or the first touch would change how bright everything is.
    camera_exposure: f32,
    /// It counts from the next picture that shows this view, or the one before would flash.
    next_exposure: Option<NextExposure>,
    /// Whether the noise stays in the picture, to see what is taken out.
    pub(crate) shows_noise: bool,
    pub(crate) selected: Option<Selected>,
    hands: Hands,
    local: Option<selection::Local>,
    vertices: Option<vertices::Vertices>,
    notice: Option<String>,
    xray: bool,
    display: display::Display,
    clean: bool,
    meter: Option<workspace::Meter>,
    pub(crate) hover: Hover,
    viewport_focus: bool,
    rulers: rulers::Rulers,
    pub(crate) tree: Tree,
    pub(crate) browsing: bool,
    /// Only for a file with an animation.
    pub(crate) player: Option<Player>,

    opening: Option<Opening>,
    pub(crate) problem: Option<Problem>,
    /// When the graphics card was restarted lately, in the seconds that egui counts.
    restarts: Vec<f64>,
    /// The card may have lost the letters of the interface.
    needs_letters: bool,
    pub(crate) wants_file: bool,
    pub(crate) wants_still: bool,
    still: Option<still::Still>,
    still_samples: u32,
    use_stage_size: bool,
    pub(crate) export: Option<Result<PathBuf, String>>,
    /// Somebody types into a field, so the next keys belong to the text.
    is_typing: bool,
    /// What the last update prepared to be painted.
    interface: Option<Interface>,
    /// Every text in the window and where it is.
    #[cfg(test)]
    pub(crate) texts: Vec<(String, Rect)>,
}

/// How bright the pictures of a camera are that the view has just gone to.
#[derive(Debug, Clone, Copy)]
struct NextExposure {
    /// What the file says about it, in stops. When that is nothing, the picture tells what fits.
    camera: f32,
    /// The last picture that could not tell, because everything in it was black.
    dark: Option<u64>,
}

#[derive(Debug)]
struct Interface {
    painted: Painted,
    images: TexturesDelta,
    pixels_per_point: f32,
}

/// A file that somebody wants to see.
#[derive(Debug)]
struct Opening {
    path: PathBuf,
    /// A frame has said that it is being read.
    is_told: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Problem {
    /// What was open before still is.
    Opening(String),
    /// No picture is drawn until somebody asks for it again.
    Drawing(String),
}

/// Any program can make the system restart the graphics card, and drawing goes on as if nothing
/// had happened. But when it is restarted more often than this within so many seconds, the
/// cause may be this window.
const MOST_RESTARTS: usize = 3;
const LATELY: f64 = 60.0;

/// What the window has to do besides painting.
pub struct Frame {
    pub platform: PlatformOutput,
    /// When the next frame is due, if nothing happens before.
    pub again: Duration,
    /// Let somebody choose a file, and [`App::open`] it.
    pub wants_file: bool,
    /// Choose a new PNG path for the current view.
    pub wants_still: bool,
}

impl App {
    /// `format` is the one of the textures to paint on.
    pub fn new(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        format: wgpu::TextureFormat,
    ) -> Result<Self, Error> {
        let context = egui::Context::default();
        theme::install(&context);
        Ok(Self {
            device: device.clone(),
            queue: queue.clone(),
            context,
            painter: Painter::new(device, queue, format),
            screen: Screen::new(device, format),
            renderer: Renderer::new(device, queue, RaySearch::Software)?,
            samples: crate::bundle::samples(),
            world: None,
            canvas: None,
            area: [0; 4],
            asked: None,
            view: View::default(),
            nav: Default::default(),
            keys: Default::default(),
            camera: None,
            needs_distance: false,
            exposure: 0.0,
            camera_exposure: 0.0,
            next_exposure: None,
            shows_noise: false,
            selected: None,
            hands: Hands::default(),
            local: None,
            vertices: None,
            notice: None,
            xray: false,
            display: Default::default(),
            clean: false,
            meter: None,
            hover: Default::default(),
            viewport_focus: true,
            rulers: Default::default(),
            tree: Tree::default(),
            browsing: false,
            player: None,
            opening: None,
            problem: None,
            restarts: Vec::new(),
            needs_letters: false,
            wants_file: false,
            wants_still: false,
            still: None,
            still_samples: crate::film::SAMPLES,
            use_stage_size: false,
            export: None,
            is_typing: false,
            interface: None,
            #[cfg(test)]
            texts: Vec::new(),
        })
    }

    pub fn context(&self) -> &egui::Context {
        &self.context
    }

    /// Shows another file, but not at once. A large one takes minutes, and nothing moves in the
    /// window meanwhile. So the next frame says what is being read, and the one after it does.
    pub fn open(&mut self, path: &Path) {
        self.clean = false;
        self.opening = Some(Opening {
            path: path.to_owned(),
            is_told: false,
        });
        // What was wrong with the last one is over.
        self.problem
            .take_if(|problem| matches!(problem, Problem::Opening(_)));
    }

    /// The name of the file that is being read.
    pub(crate) fn opening(&self) -> Option<String> {
        self.opening.as_ref().map(|opening| name_of(&opening.path))
    }

    /// Reads the file that somebody wants to see, if there is one. When that does not work, the
    /// window says why.
    pub fn read(&mut self) {
        let Some(Opening { path, .. }) = self.opening.take() else {
            return;
        };
        match World::open(&path, None, &self.renderer) {
            Ok(world) => {
                self.problem = None;
                self.selected = None;
                self.local = None;
                self.vertices = None;
                self.notice = None;
                self.xray = false;
                self.display = Default::default();
                self.hover = Default::default();
                self.viewport_focus = true;
                self.still = None;
                self.use_stage_size = false;
                self.export = None;
                self.tree = Tree::new(world.stage());
                self.browsing = false;
                self.hands.reset();
                self.keys.cancel();
                self.nav.interrupt();
                self.asked = None;
                self.needs_distance = false;
                self.canvas = None;
                self.camera = None;
                // A stage of only scopes and materials has no bounds to frame and
                // no camera of its own. Never show it through the previous file’s lens.
                self.view = View::default();
                self.camera_exposure = 0.0;
                self.exposure = 0.0;
                self.player = Player::new(world.time());
                let camera = world.first_camera().map(|camera| camera.path.clone());
                self.world = Some(world);
                if let Some(camera) = camera {
                    self.look_through(&camera);
                } else {
                    self.show_everything();
                    self.next_exposure = Some(NextExposure::new(0.0));
                }
            }
            Err(error) => self.problem = Some(Problem::Opening(error.to_string())),
        }
    }

    /// Shows what a camera of the file sees.
    pub(crate) fn look_through(&mut self, path: &str) {
        let Some(world) = &self.world else { return };
        let Some(camera) = world.camera(path) else {
            return;
        };
        self.next_exposure = Some(NextExposure::new(stops(camera)));
        let camera = camera.for_renderer();
        let to_world = camera.to_world;
        // Until somebody looks at something, the middle of the scene has to do.
        let ahead = world.scene.bounds().map_or(1.0, |bounds| {
            let there = bounds.center() - to_world.translation;
            there
                .dot(-to_world.matrix3.z_axis)
                .max(bounds.radius() / 100.0)
        });
        self.nav.interrupt();
        self.view = View::new(camera, ahead);
        self.camera = Some(path.to_owned());
        self.needs_distance = true;
    }

    /// Steps back until everything is in the picture.
    pub(crate) fn show_everything(&mut self) {
        let Some(bounds) = self.fitting_bounds() else {
            return;
        };
        self.nav.finish(&mut self.view);
        self.needs_distance = false;
        if self.canvas.is_none() {
            self.view = View::of_everything(bounds);
        } else {
            self.view.show(bounds, self.size());
        }
        self.camera = None;
    }

    fn look(&self, pixels_per_point: f32) -> Look {
        let [red, green, blue, _] = theme::SELECTED.to_normalized_gamma_f32();
        Look {
            exposure: self.camera_exposure + self.exposure,
            line_color: Vec3::new(red, green, blue),
            line_width: 1.5 * pixels_per_point,
        }
    }

    fn size(&self) -> UVec2 {
        uvec2(self.area[2], self.area[3])
    }

    /// Takes the input since the last frame, for a window of `size` pixels, and gives the
    /// card its work. Whatever has to wait for the screen comes after it.
    pub fn update(&mut self, mut input: RawInput, size: UVec2) -> Frame {
        // This frame still contains the progress dialog when its last sample finishes
        // or the user cancels. Schedule the frame that replaces it, even at rest.
        let rendering = self.is_rendering();
        if self.opening.as_ref().is_some_and(|opening| opening.is_told) {
            self.read();
        }
        if !rendering && let Some(dropped) = input.dropped_files.first() {
            self.open(dropped.path());
        }
        let lost_focus = !input.focused
            || input
                .events
                .iter()
                .any(|e| matches!(e, egui::Event::WindowFocused(false)));
        if lost_focus {
            self.hands.reset();
        }
        let context = self.context.clone();
        let mut pass = |input| {
            self.keys.begin(&input);
            context.run_ui(input, |ui| self.interface(ui, size))
        };
        // Process input in order, then draw just the final pose.
        let mut output = egui::FullOutput::default();
        if !lost_focus {
            while let Some(earlier) = crate::hands::before_button_change(&mut input) {
                output.append(pass(earlier));
            }
        }
        output.append(pass(input));
        if let Some(opening) = &mut self.opening {
            opening.is_told = true;
        }
        if self.is_rendering() {
            self.render_next();
        } else if !matches!(self.problem, Some(Problem::Drawing(_)))
            && let Err(error) = self.draw()
        {
            self.drawing_failed(&error);
        }

        // The last one may never have been painted, when the window was hidden.
        self.forget_interface();
        let pixels_per_point = output.pixels_per_point;
        let shapes = std::mem::take(&mut output.shapes);
        #[cfg(test)]
        {
            self.texts = crate::testing::texts(&shapes);
        }
        let primitives = context.tessellate(shapes, pixels_per_point);
        let mut images = std::mem::take(&mut output.textures_delta);
        if std::mem::take(&mut self.needs_letters) {
            let letters = context.fonts(|fonts| fonts.image());
            let letters = ImageDelta::full(letters, TextureAtlas::texture_options());
            images.push(TextureId::default(), letters);
        }
        self.interface = Some(Interface {
            painted: self
                .painter
                .prepare(&primitives, &images, size, pixels_per_point),
            images,
            pixels_per_point,
        });
        let shown = &output.viewport_output[&ViewportId::ROOT];
        Frame {
            platform: output.platform_output,
            again: if rendering
                || self.nav.moving()
                || self.display.pending() && self.problem.is_none()
                || self.is_drawing()
                || self.plays()
                || self.opening.is_some()
            {
                Duration::ZERO
            } else {
                shown.repaint_delay
            },
            wants_file: std::mem::take(&mut self.wants_file),
            wants_still: std::mem::take(&mut self.wants_still),
        }
    }

    /// Paints what the last update prepared over the whole window.
    pub fn paint(&mut self, target: &wgpu::TextureView) {
        let mut encoder = self.device.create_command_encoder(&Default::default());
        let pixels_per_point = self.context.pixels_per_point();
        if let Some(canvas) = &mut self.canvas {
            let parts = self.selected.as_ref().map(|selected| &selected.parts[..]);
            canvas.show_noise(self.shows_noise);
            canvas.copy(
                &mut self.renderer,
                if self.clean {
                    &[]
                } else {
                    parts.unwrap_or_default()
                },
                if self.clean { &[] } else { &self.hover.parts },
                &mut encoder,
            );
            if !self.clean && (self.vertices.is_some() || self.display.active()) {
                let style = self
                    .display
                    .style(canvas.size(), pixels_per_point, self.xray);
                let spacing = self
                    .rulers
                    .spacing(self.view.pixel(canvas.size()) * f64::from(pixels_per_point));
                let grid = self.display.grid(self.nav.plane, spacing);
                use crate::canvas::Feedback;
                if self.display.active() {
                    let key = crate::canvas::Backdrop {
                        frame: self.world.as_ref().and_then(World::frame),
                        shading: self.display.shading,
                        grid,
                        scale: pixels_per_point,
                        through: self.xray,
                        surfaces: self.display.wires.as_ref().map_or(0, |w| w.count()),
                        active: self.vertices.as_ref().map(|mesh| mesh.source.path.clone()),
                    };
                    canvas.feedback(Feedback::Backdrop(key), &mut encoder, |picture, pass| {
                        self.display
                            .paint(picture, style, grid, self.vertices.as_ref(), pass)
                    });
                }
                if let Some(mesh) = &self.vertices {
                    canvas.feedback(Feedback::Vertices, &mut encoder, |picture, pass| {
                        mesh.surface.paint(
                            picture,
                            n3_render::InspectionStyle {
                                markers: true,
                                edges: !self.display.hide_cage || style.rear_edges,
                                hover: mesh.hover,
                                ..style
                            },
                            pass,
                        );
                    });
                }
            }
        }
        let background = theme::BACKGROUND.to_normalized_gamma_f32().map(f64::from);
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("window"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: target,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color {
                        r: background[0],
                        g: background[1],
                        b: background[2],
                        a: background[3],
                    }),
                    store: wgpu::StoreOp::Store,
                },
            })],
            ..Default::default()
        });
        if let Some(interface) = &self.interface {
            if let Some(shown) = self.canvas.as_ref().and_then(Canvas::shown) {
                let look = self.look(interface.pixels_per_point);
                self.screen.show(shown, &look, self.area, &mut pass);
            }
            self.painter.paint(&interface.painted, &mut pass);
        }
        drop(pass);
        self.queue.submit([encoder.finish()]);
        if let Some(meter) = &mut self.meter {
            meter.submitted(std::time::Instant::now());
        }
        self.forget_interface();
    }

    fn forget_interface(&mut self) {
        if let Some(mut interface) = self.interface.take() {
            self.painter.forget(&interface.images);
            interface.images.clear();
        }
    }

    /// The picture still gets better, or the line around what is selected.
    fn is_drawing(&self) -> bool {
        let can_rest = self.canvas.as_ref().is_some_and(Canvas::can_rest);
        self.world.is_some() && !can_rest && !matches!(self.problem, Some(Problem::Drawing(_)))
    }

    fn plays(&self) -> bool {
        self.player.as_ref().is_some_and(Player::is_playing)
    }

    /// Lets the renderer go on with the picture.
    fn draw(&mut self) -> Result<(), Error> {
        let size = self.size();
        let Some(world) = &mut self.world else {
            return Ok(());
        };
        if size.min_element() == 0 {
            return Ok(());
        }
        let canvas = match &mut self.canvas {
            Some(canvas) => canvas,
            none => none.insert(Canvas::new(
                &self.device,
                &self.queue,
                &self.renderer,
                size,
            )?),
        };
        canvas.fit(&self.renderer, size)?;
        if canvas.is_ready_for_changes() {
            if let Some(player) = &self.player {
                world.show_frame(player.frame());
            }
            let changed = world.follow()?;
            let camera = self.camera.as_deref();
            if let Some(camera) = camera.and_then(|path| world.camera(path)) {
                self.view.look_through(camera.for_renderer());
                if self.next_exposure.is_none() {
                    self.camera_exposure = stops(camera);
                }
            }
            if let Some(selected) = &mut self.selected {
                selected.refresh(world, changed);
            }
            if changed {
                self.display.wires = None;
                if let Some(local) = &mut self.local {
                    local.follow(world);
                }
                self.hover = Default::default();
            }
            if let Some(mesh) = &mut self.vertices
                && let Err(why) = mesh.follow(world, &mut self.renderer, changed)
            {
                self.vertices = None;
                self.notice = Some(why);
                self.context.request_repaint();
            }
            // Rebuilding the full diagnostic list can take longer than one frame.
            if !self.player.as_ref().is_some_and(Player::is_moving) {
                world.look_again();
            }
        }
        let scope_changed = canvas.isolate(self.local.as_ref().map(|local| &local.parts));
        let moving = self.player.as_ref().is_some_and(Player::is_moving);
        if scope_changed
            || self
                .display
                .wires
                .as_ref()
                .is_some_and(|w| w.paused != moving || w.frame != world.frame())
        {
            self.display.wires = None;
        }
        let selected = self.selected.as_ref();
        canvas.outline(selected.is_some_and(|selected| !selected.parts.is_empty()))?;
        let asked = (self.view.camera(canvas.size()), world.scene.version());
        let moves = self.asked != Some(asked);
        self.asked = Some(asked);
        if moves || scope_changed || !canvas.can_rest() {
            canvas.draw(&mut self.renderer, &mut world.scene, asked.0)?;
        }
        if let Some(mesh) = &mut self.vertices
            && let Some(picture) = canvas.best()
        {
            mesh.surface.project(picture, mesh.to_world)?;
        }
        if let Some(picture) = canvas.best() {
            self.display
                .prepare(world, &mut self.renderer, picture, moving)?;
        }
        let edition = canvas.edition();
        let next_exposure = self.next_exposure.filter(|next| next.dark != edition);
        let has_questions = next_exposure.is_some() || self.needs_distance;
        if !has_questions || !canvas.shows(&asked.0) || !canvas.is_drawn()? {
            return Ok(());
        }
        if let Some(NextExposure { camera, dark }) = next_exposure {
            // Who sets the exposure of a camera knows how bright the picture should be.
            let is_set = camera != 0.0;
            let fitting = if is_set {
                Some(0.0)
            } else {
                canvas.fitting_exposure()?
            };
            if fitting.is_some() || dark.is_none() {
                self.camera_exposure = camera;
                self.exposure = fitting.unwrap_or(0.0);
            }
            self.next_exposure = fitting.is_none().then_some(NextExposure {
                camera,
                dark: edition,
            });
        }
        if self.needs_distance {
            if let Some(depth) = canvas.depth_at(dvec2(0.5, 0.5))? {
                self.view.aim_at(depth);
            }
            self.needs_distance = false;
        }
        Ok(())
    }

    fn interface(&mut self, ui: &mut Ui, size: UVec2) {
        if self.is_rendering() {
            self.keys.cancel();
            ui.disable();
        } else {
            self.nav
                .advance(&mut self.view, ui.input(|input| input.time));
            self.follow_keys(ui);
        }
        self.hover.row = None;
        if !self.clean {
            self.panel(ui);
            self.play_bar(ui);
        } else if let Some(player) = &mut self.player {
            player.go_on(ui.input(|i| i.time));
        }
        CentralPanel::no_frame().show(ui, |ui| {
            let rect = ui.max_rect();
            self.area = pixels(rect * ui.ctx().pixels_per_point(), size);
            if self.world.is_none() {
                let text = match self.opening() {
                    Some(name) => format!("Reading {name}…"),
                    None => "Drop a USD file here, or open one.".to_owned(),
                };
                ui.centered_and_justified(|ui| ui.weak(text));
                return;
            }
            // The later picture widget would otherwise win the shared
            // border over both panel resize handles. Keep the entire image
            // rectangle for camera math and reserve only the input strip.
            let previous = ui.clip_rect();
            if !self.clean {
                let grab = ui.style().interaction.resize_grab_radius_side;
                let mut hit = rect;
                if rect.left() > 0. {
                    hit.min.x += grab;
                }
                hit.max.x -= grab;
                ui.set_clip_rect(previous.intersect(hit));
            }
            let picture = ui.allocate_rect(rect, Sense::click_and_drag());
            ui.set_clip_rect(previous);
            if ui.input(|i| i.pointer.any_pressed()) {
                self.viewport_focus = picture.is_pointer_button_down_on();
            }
            if self.clean {
                picture.context_menu(|ui| self.clean_choice(ui));
            } else {
                self.navigation(ui, &picture);
            }
            if !self.is_rendering()
                && !self.keys.showing_pie()
                && let Err(error) = self.follow_hands(&picture)
            {
                self.drawing_failed(&error);
            }
            if !self.clean
                && let Err(error) = self.feedback(&picture)
            {
                self.drawing_failed(&error);
            }
        });
        self.is_typing = ui.ctx().text_edit_focused();
        self.render_progress(ui);
    }

    fn follow_hands(&mut self, picture: &egui::Response) -> Result<(), Error> {
        let rect = picture.rect;
        let box_tool = self.hands.box_tool;
        self.hands.box_tool &= !self.clean;
        let moved = self.hands.moved(picture, self.nav.plane.is_some());
        self.hands.box_tool = box_tool;
        if !self.clean
            && picture.clicked()
            && !moved.consumed
            && let Some(at) = picture.interact_pointer_pos()
        {
            self.select(place_in(rect, at), moved.add)?;
        }
        if let Some(area) = moved.selected {
            self.pick(selection::Pick::Box(area))?;
        }
        if moved.motions.is_empty() {
            return Ok(());
        }
        if matches!(
            moved.motions.first(),
            Some(Motion::Slide { .. } | Motion::Closer { .. })
        ) {
            self.nav.finish(&mut self.view);
        }
        if !self.view.parallel()
            && let Some(at) = moved.begins_at
            && let Some(canvas) = &self.canvas
            && let Some(depth) = canvas.depth_at(place_in(rect, at))?
        {
            // What was under the pointer when it began follows it, near or far.
            self.view.aim_at(depth);
        }
        let size = self.size();
        for motion in moved.motions {
            match motion {
                Motion::Roll(by) => {
                    self.nav.interrupt();
                    self.view.roll(by.into());
                }
                Motion::Turn(by) => {
                    self.nav.interrupt();
                    // The scene follows the hand, so the eye goes the other way.
                    let by = -TURN * dvec2(by.x.into(), by.y.into());
                    self.view.turn(by);
                }
                Motion::Slide { from, to } => {
                    let [from, to] = [from, to].map(|at| place_in(rect, at));
                    self.view.slide(from, to, size);
                }
                Motion::Closer { times, at } => {
                    self.view
                        .come_closer(times.into(), place_in(rect, at), size);
                }
            }
        }
        self.detach();
        Ok(())
    }

    /// Finds the exposure again.
    pub(crate) fn fit_exposure(&mut self) {
        let fitting = self.canvas.as_ref().map(Canvas::fitting_exposure);
        match fitting {
            Some(Ok(Some(exposure))) => self.exposure = exposure - self.camera_exposure,
            Some(Err(error)) => self.drawing_failed(&error.into()),
            Some(Ok(None)) | None => {}
        }
    }

    /// Stops drawing and says why, unless it is worth going on.
    fn drawing_failed(&mut self, error: &Error) {
        self.clean = false;
        if matches!(error, Error::Draw(n3_render::Error::LostWork)) {
            self.needs_letters = true;
            let now = self.context.input(|input| input.time);
            self.restarts.retain(|then| now - then < LATELY);
            self.restarts.push(now);
            if self.restarts.len() <= MOST_RESTARTS {
                return;
            }
        }
        self.problem = Some(Problem::Drawing(error.to_string()));
        if let Some(player) = &mut self.player {
            player.pause();
        }
    }

    /// After something went wrong.
    pub(crate) fn try_again(&mut self) {
        self.problem = None;
        self.restarts.clear();
        self.canvas = None;
    }
}

impl NextExposure {
    fn new(camera: f32) -> Self {
        Self { camera, dark: None }
    }
}

/// From (0, 0) in the upper left corner of the picture to (1, 1) in the lower right one.
fn place_in(picture: Rect, at: Pos2) -> DVec2 {
    let place = (at - picture.min) / picture.size();
    dvec2(place.x.into(), place.y.into())
}

#[cfg(test)]
use egui::{Key, Modifiers};
#[cfg(test)]
mod tests;
