//! Everything the window shows and does. It only gets input and a texture to paint on, so
//! tests can use it without a window.

use std::path::{Path, PathBuf};
use std::time::Duration;

use egui::epaint::{ImageDelta, TextureAtlas};
use egui::{
    CentralPanel, Key, Modifiers, PlatformOutput, PointerButton, Popup, Pos2, RawInput, Rect,
    Sense, TextureId, TexturesDelta, Ui, ViewportId,
};
use glam::{DAffine3, DVec2, UVec2, Vec3, dvec2, uvec2};
use n3_render::{Camera, FirstHit, RaySearch, Renderer, Seen};

use crate::Error;
use crate::canvas::{Canvas, Look, Screen};
use crate::grab::Grab;
use crate::hands::{Hands, Motion};
use crate::interface::{Painted, Painter, pixels};
use crate::moves::Moves;
use crate::theme;
use crate::view::View;
use crate::world::{World, name_of};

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

    pub(crate) world: Option<World>,
    pub(crate) canvas: Option<Canvas>,
    /// Where the picture is in the window, in pixels: left, top, width and height.
    area: [u32; 4],
    /// What the last frame asked for.
    asked: Option<(Camera, u64)>,

    view: View,
    /// The camera of the file that the view still shows.
    pub(crate) camera: Option<usize>,
    /// The next picture that shows this view will tell how far away its middle is.
    needs_distance: bool,
    /// In stops, chosen in the window.
    pub(crate) exposure: f32,
    /// The exposure of the file's camera, also in stops. It stays when somebody looks
    /// elsewhere, or the first touch would change how bright everything is.
    camera_exposure: f32,
    /// The one of the camera that the view has just gone to. It counts from the next picture
    /// that shows this view, or the one before would flash.
    next_exposure: Option<f32>,
    /// Whether the noise stays in the picture, to see what is taken out.
    pub(crate) shows_noise: bool,
    pub(crate) selected: Option<Selected>,
    hands: Hands,
    /// What is selected, while a hand has it.
    grab: Option<Grab>,
    pub(crate) moves: Moves,

    opening: Option<Opening>,
    pub(crate) problem: Option<Problem>,
    /// When the graphics card was restarted lately, in the seconds that egui counts.
    restarts: Vec<f64>,
    /// The card may have lost the letters of the interface.
    needs_letters: bool,
    pub(crate) wants_file: bool,
    /// Somebody types into a field, so the next keys belong to the text.
    is_typing: bool,
    /// What the last update prepared to be painted.
    interface: Option<Interface>,
    /// Every text in the window and where it is.
    #[cfg(test)]
    pub(crate) texts: Vec<(String, Rect)>,
}

#[derive(Debug)]
struct Interface {
    painted: Painted,
    images: TexturesDelta,
    pixels_per_point: f32,
}

/// Something in the scene that was clicked.
#[derive(Debug, Clone, PartialEq)]
pub struct Selected {
    pub path: String,
    /// Everything that can be seen of it.
    pub parts: Vec<Seen>,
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
        let nowhere = Camera::centered(
            glam::DAffine3::IDENTITY,
            n3_render::Projection::Perspective,
            0.36,
            1.5,
        );
        Ok(Self {
            device: device.clone(),
            queue: queue.clone(),
            context,
            painter: Painter::new(device, queue, format),
            screen: Screen::new(device, format),
            renderer: Renderer::new(device, queue, RaySearch::Software)?,
            world: None,
            canvas: None,
            area: [0; 4],
            asked: None,
            view: View::new(nowhere, 1.0),
            camera: None,
            needs_distance: false,
            exposure: 0.0,
            camera_exposure: 0.0,
            next_exposure: None,
            shows_noise: false,
            selected: None,
            hands: Hands::default(),
            grab: None,
            moves: Moves::default(),
            opening: None,
            problem: None,
            restarts: Vec::new(),
            needs_letters: false,
            wants_file: false,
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
        match World::open(&path, &self.renderer) {
            Ok(world) => {
                self.problem = None;
                self.selected = None;
                self.grab = None;
                self.moves = Moves::default();
                self.canvas = None;
                self.camera = None;
                let camera = world.first_camera();
                self.world = Some(world);
                if let Some(camera) = camera {
                    self.look_through(camera);
                } else {
                    self.show_everything();
                    self.next_exposure = Some(0.0);
                }
            }
            Err(error) => self.problem = Some(Problem::Opening(error.to_string())),
        }
    }

    /// Shows what a camera of the file sees.
    pub(crate) fn look_through(&mut self, index: usize) {
        let Some(world) = &self.world else { return };
        let camera = &world.cameras()[index];
        self.next_exposure = Some(camera.exposure.max(0.0).log2());
        let camera = camera.for_renderer();
        let to_world = camera.to_world;
        // Until somebody looks at something, the middle of the scene has to do.
        let ahead = world.scene.bounds().map_or(1.0, |bounds| {
            let there = bounds.center() - to_world.translation;
            there
                .dot(-to_world.matrix3.z_axis)
                .max(bounds.radius() / 100.0)
        });
        self.view = View::new(camera, ahead);
        self.camera = Some(index);
        self.needs_distance = true;
    }

    /// Steps back until everything is in the picture.
    pub(crate) fn show_everything(&mut self) {
        let Some(bounds) = self.world.as_ref().and_then(|world| world.scene.bounds()) else {
            return;
        };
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
    pub fn update(&mut self, input: RawInput, size: UVec2) -> Frame {
        if self.opening.as_ref().is_some_and(|opening| opening.is_told) {
            self.read();
        }
        if let Some(dropped) = input.dropped_files.first() {
            self.open(dropped.path());
        }
        let context = self.context.clone();
        let mut output = context.run_ui(input, |ui| self.interface(ui, size));
        if let Some(opening) = &mut self.opening {
            opening.is_told = true;
        }
        if !matches!(self.problem, Some(Problem::Drawing(_)))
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
            again: if self.is_drawing() || self.opening.is_some() {
                Duration::ZERO
            } else {
                shown.repaint_delay
            },
            wants_file: std::mem::take(&mut self.wants_file),
        }
    }

    /// Paints what the last update prepared over the whole window.
    pub fn paint(&mut self, target: &wgpu::TextureView) {
        let mut encoder = self.device.create_command_encoder(&Default::default());
        if let Some(canvas) = &mut self.canvas {
            let parts = self.selected.as_ref().map(|selected| &selected.parts[..]);
            canvas.show_noise(self.shows_noise);
            canvas.copy(&mut self.renderer, parts.unwrap_or_default(), &mut encoder);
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
            if let Some(canvas) = &self.canvas {
                let look = self.look(interface.pixels_per_point);
                self.screen.show(canvas, &look, self.area, &mut pass);
            }
            self.painter.paint(&interface.painted, &mut pass);
        }
        drop(pass);
        self.queue.submit([encoder.finish()]);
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
            for (path, place) in self.moves.take() {
                if let Err(error) = world.place(&path, place) {
                    self.grab = None;
                    self.moves.refuse(&path, why_not(error));
                }
            }
            world.follow()?;
            // A hand only changes places. What it may bring into the picture, or out of it,
            // counts when it lets go.
            if !self.moves.is_moving()
                && world.look_again()
                && let Some(selected) = &mut self.selected
            {
                selected.parts = world.parts(&selected.path);
            }
        }
        let selected = self.selected.as_ref();
        canvas.outline(selected.is_some_and(|selected| !selected.parts.is_empty()))?;
        let asked = (self.view.camera(canvas.size()), world.scene.version());
        let moves = self.asked != Some(asked);
        self.asked = Some(asked);
        if moves || !canvas.can_rest() {
            canvas.draw(&mut self.renderer, &mut world.scene, asked.0)?;
        }
        let has_questions = self.next_exposure.is_some() || self.needs_distance;
        if !has_questions || !canvas.shows(&asked.0) || !canvas.is_drawn()? {
            return Ok(());
        }
        if let Some(exposure) = self.next_exposure {
            // Who sets the exposure of a camera knows how bright the picture should be.
            let is_set = exposure != 0.0;
            let fitting = if is_set {
                None
            } else {
                canvas.fitting_exposure()?
            };
            self.camera_exposure = exposure;
            self.exposure = fitting.unwrap_or(0.0);
            self.next_exposure = None;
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
        self.follow_keys(ui);
        self.panel(ui);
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
            let picture = ui.allocate_rect(rect, Sense::click_and_drag());
            if let Err(error) = self.follow_hands(&picture) {
                self.drawing_failed(&error);
            }
        });
        self.is_typing = ui.ctx().text_edit_focused();
    }

    fn follow_keys(&mut self, ui: &Ui) {
        // At Escape the text has already lost the keys when this one comes here. So what
        // counts is who had them at the end of the last frame.
        if self.is_typing || Popup::is_any_open(ui.ctx()) {
            return;
        }
        // In a heavy scene one frame takes so long that a key can be pressed more than once.
        let presses =
            |modifiers, key| ui.input_mut(|input| input.count_and_consume_key(modifiers, key));
        // The longer one first, because the shorter one is a part of it.
        for _ in 0..presses(Modifiers::COMMAND | Modifiers::SHIFT, Key::Z) {
            self.moves.redo();
        }
        for _ in 0..presses(Modifiers::COMMAND, Key::Z) {
            self.moves.undo();
        }
        for _ in 0..presses(Modifiers::NONE, Key::Escape) {
            self.grab = None;
            if !self.moves.cancel() {
                self.selected = None;
            }
        }
    }

    fn follow_hands(&mut self, picture: &egui::Response) -> Result<(), Error> {
        let rect = picture.rect;
        if picture.clicked()
            && let Some(at) = picture.interact_pointer_pos()
        {
            self.select(place_in(rect, at))?;
        }
        let is_taken = self.drag_selected(picture)?;
        let moved = self.hands.moved(picture, is_taken);
        if moved.motions.is_empty() {
            return Ok(());
        }
        if let Some(at) = moved.begins_at
            && let Some(canvas) = &self.canvas
            && let Some(depth) = canvas.depth_at(place_in(rect, at))?
        {
            // What was under the pointer when it began follows it, near or far.
            self.view.aim_at(depth);
        }
        let size = self.size();
        for motion in moved.motions {
            match motion {
                Motion::Turn(by) => {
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
        self.view.see_everything();
        self.camera = None;
        self.needs_distance = false;
        Ok(())
    }

    /// Selects what is at a place of the picture, or nothing.
    fn select(&mut self, place: DVec2) -> Result<(), Error> {
        let (Some(canvas), Some(world)) = (&self.canvas, &mut self.world) else {
            return Ok(());
        };
        let seen = canvas.first_hit(place)?.and_then(|hit| hit.seen);
        let path = seen.and_then(|seen| world.thing(seen));
        self.selected = path.map(|path| Selected {
            parts: world.parts(&path),
            path,
        });
        Ok(())
    }

    /// Moves what is selected when a hand drags it. With Option or Space the drag is for
    /// the view, as it is everywhere else. Says whose it is.
    fn drag_selected(&mut self, picture: &egui::Response) -> Result<bool, Error> {
        let (is_for_view, pressed_at) = picture.ctx.input(|input| {
            let is_for_view = input.modifiers.alt || input.key_down(Key::Space);
            (is_for_view, input.pointer.press_origin())
        });
        if picture.drag_started_by(PointerButton::Primary)
            && !is_for_view
            && let Some(at) = pressed_at
        {
            self.grab(place_in(picture.rect, at))?;
        }
        let Some(grab) = &self.grab else {
            return Ok(false);
        };
        if let Some(at) = picture.interact_pointer_pos() {
            let sight = self.view.sight(place_in(picture.rect, at), self.size());
            if let Some(to) = grab.follow(sight) {
                self.moves.put(to);
            }
        }
        if picture.drag_stopped() {
            self.moves.finish();
            self.grab = None;
        }
        Ok(true)
    }

    /// Takes hold of what is selected, if that is what a place of the picture shows. What
    /// cannot go anywhere stays, and the panel says why.
    fn grab(&mut self, place: DVec2) -> Result<(), Error> {
        let (Some(canvas), Some(selected)) = (&self.canvas, &self.selected) else {
            return Ok(());
        };
        let hit = canvas.first_hit(place)?;
        if let Some(FirstHit { depth, seen }) = hit
            && seen.is_some_and(|seen| selected.parts.contains(&seen))
            && let path = selected.path.clone()
            && let Ok(start) = self.place_of(&path)
        {
            let sight = self.view.sight(place, self.size());
            self.grab = Some(Grab::new(start, sight, depth.into()));
            self.moves.begin(&path, start);
        }
        Ok(())
    }

    /// Where something is, or where it goes as soon as the picture allows it. The error
    /// says why it cannot go anywhere.
    pub(crate) fn place_of(&mut self, path: &str) -> Result<DAffine3, String> {
        if let Some(place) = self.moves.awaited(path) {
            return Ok(place);
        }
        let world = self.world.as_mut().ok_or("nothing is open")?;
        world.place_of(path).map_err(why_not)
    }

    /// How many meters something moves for each point that a hand moves on its numbers.
    /// This is a round number, and about as many as the picture shows there.
    pub(crate) fn step(&self) -> f64 {
        let pixel = self.view.pixel(self.size().max(UVec2::ONE));
        let point = pixel * f64::from(self.context.pixels_per_point());
        10f64.powi(point.log10().round() as i32)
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
    }

    /// After something went wrong.
    pub(crate) fn try_again(&mut self) {
        self.problem = None;
        self.restarts.clear();
        self.canvas = None;
    }
}

/// Why something cannot be moved, without its path, which is already on the screen.
fn why_not(error: Error) -> String {
    match error {
        Error::Read(n3_hydra::Error::Place { reason, .. }) => reason,
        error => error.to_string(),
    }
}

/// From (0, 0) in the upper left corner of the picture to (1, 1) in the lower right one.
fn place_in(picture: Rect, at: Pos2) -> DVec2 {
    let place = (at - picture.min) / picture.size();
    dvec2(place.x.into(), place.y.into())
}

#[cfg(test)]
mod tests;
