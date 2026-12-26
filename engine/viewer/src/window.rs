//! The window: input from the system goes to the app, and its frames to the screen.

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Instant;

use egui::ViewportId;
use glam::{UVec2, uvec2};
use n3_render::{Needs, RaySearch};
use wgpu::CurrentSurfaceTexture;
use winit::application::ApplicationHandler;
use winit::dpi::{LogicalSize, PhysicalSize};
use winit::event::{StartCause, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::window::{Window, WindowId};

use crate::Error;
use crate::app::App;

/// What the app paints is ready for the screen, so the system must not convert it again.
const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Bgra8Unorm;

/// Opens the window and returns when somebody closes it.
pub fn run(scene: Option<PathBuf>) -> Result<(), Error> {
    let events = EventLoop::new().map_err(|error| Error::Window(error.to_string()))?;
    let mut shell = Shell {
        scene,
        open: None,
        failure: None,
    };
    let ended = events.run_app(&mut shell);
    if let Some(failure) = shell.failure {
        return Err(failure);
    }
    ended.map_err(|error| Error::Window(error.to_string()))
}

struct Shell {
    /// Shown as soon as the window is open.
    scene: Option<PathBuf>,
    open: Option<OpenWindow>,
    failure: Option<Error>,
}

struct OpenWindow {
    window: Arc<Window>,
    surface: wgpu::Surface<'static>,
    settings: wgpu::SurfaceConfiguration,
    device: wgpu::Device,
    queue: wgpu::Queue,
    input: egui_winit::State,
    app: App,
    is_hidden: bool,
}

impl ApplicationHandler for Shell {
    fn resumed(&mut self, events: &ActiveEventLoop) {
        if self.open.is_some() {
            return;
        }
        match OpenWindow::new(events) {
            Ok(mut open) => {
                if let Some(scene) = self.scene.take() {
                    open.show(&scene);
                }
                self.open = Some(open);
            }
            Err(error) => {
                self.failure = Some(error);
                events.exit();
            }
        }
    }

    fn new_events(&mut self, _: &ActiveEventLoop, cause: StartCause) {
        if let (StartCause::ResumeTimeReached { .. }, Some(open)) = (cause, &self.open) {
            open.window.request_redraw();
        }
    }

    fn window_event(&mut self, events: &ActiveEventLoop, _: WindowId, event: WindowEvent) {
        let Some(open) = &mut self.open else { return };
        match event {
            WindowEvent::CloseRequested => events.exit(),
            WindowEvent::RedrawRequested => match open.draw() {
                Ok(due) => {
                    events.set_control_flow(due.map_or(ControlFlow::Wait, ControlFlow::WaitUntil));
                }
                Err(error) => {
                    self.failure = Some(error);
                    events.exit();
                }
            },
            WindowEvent::Occluded(is_hidden) => {
                open.is_hidden = is_hidden;
                open.window.request_redraw();
            }
            event => {
                if let WindowEvent::Resized(size) = event {
                    open.resize(size);
                }
                if open.input.on_window_event(&open.window, &event).repaint {
                    open.window.request_redraw();
                }
            }
        }
    }
}

impl OpenWindow {
    fn new(events: &ActiveEventLoop) -> Result<Self, Error> {
        let looks = Window::default_attributes()
            .with_title("N3")
            .with_inner_size(LogicalSize::new(1280, 760))
            .with_min_inner_size(LogicalSize::new(560, 360));
        let window = events.create_window(looks);
        let window = Arc::new(window.map_err(|error| Error::Window(error.to_string()))?);

        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor {
            flags: Needs::flags(),
            ..wgpu::InstanceDescriptor::new_without_display_handle()
        });
        let surface = instance.create_surface(window.clone());
        let surface = surface.map_err(|error| Error::Window(error.to_string()))?;
        let (adapter, device, queue) = pollster::block_on(card(&instance, &surface))?;
        let size = window.inner_size();
        let settings = surface.get_default_config(&adapter, size.width.max(1), size.height.max(1));
        let mut settings =
            settings.ok_or_else(|| Error::Window("the card cannot draw into it".to_owned()))?;
        settings.format = FORMAT;
        // Otherwise a screen with stronger colors than sRGB would show all of them stronger.
        settings.color_space = wgpu::SurfaceColorSpace::Srgb;
        settings.present_mode = wgpu::PresentMode::AutoVsync;
        // The picture that is shown should follow the hand, not be two behind it.
        settings.desired_maximum_frame_latency = 1;
        surface.configure(&device, &settings);

        let app = App::new(&device, &queue, FORMAT)?;
        let input = egui_winit::State::new(
            app.context().clone(),
            ViewportId::ROOT,
            &window,
            Some(window.scale_factor() as f32),
            None,
            Some(device.limits().max_texture_dimension_2d as usize),
        );
        window.request_redraw();
        Ok(Self {
            window,
            surface,
            settings,
            device,
            queue,
            input,
            app,
            is_hidden: false,
        })
    }

    fn show(&mut self, scene: &std::path::Path) {
        self.app.open(scene);
        self.window.request_redraw();
    }

    fn resize(&mut self, size: PhysicalSize<u32>) {
        if size.width > 0 && size.height > 0 {
            self.settings.width = size.width;
            self.settings.height = size.height;
            self.surface.configure(&self.device, &self.settings);
        }
    }

    fn size(&self) -> UVec2 {
        uvec2(self.settings.width, self.settings.height)
    }

    /// Draws a frame. Returns when the next one is due, if there is one.
    fn draw(&mut self) -> Result<Option<Instant>, Error> {
        if self.is_hidden {
            // Nobody could see that it is being read.
            self.app.read();
            return Ok(None);
        }
        let input = self.input.take_egui_input(&self.window);
        let frame = self.app.update(input, self.size());
        self.input
            .handle_platform_output(&self.window, frame.platform);
        // The card has its work already, so it is not idle while this waits for the screen.
        match self.surface.get_current_texture() {
            CurrentSurfaceTexture::Success(texture)
            | CurrentSurfaceTexture::Suboptimal(texture) => {
                self.app
                    .paint(&texture.texture.create_view(&Default::default()));
                self.window.pre_present_notify();
                self.queue.present(texture);
            }
            CurrentSurfaceTexture::Outdated => {
                self.surface.configure(&self.device, &self.settings);
            }
            CurrentSurfaceTexture::Timeout | CurrentSurfaceTexture::Occluded => {}
            lost @ (CurrentSurfaceTexture::Lost | CurrentSurfaceTexture::Validation) => {
                return Err(Error::Window(format!("its surface is gone ({lost:?})")));
            }
        }
        if frame.wants_file {
            self.choose_file();
        }
        if frame.again.is_zero() {
            self.window.request_redraw();
            return Ok(None);
        }
        Ok(Instant::now().checked_add(frame.again))
    }

    fn choose_file(&mut self) {
        let dialog = rfd::FileDialog::new()
            .set_title("Open a USD scene")
            .add_filter("USD", &["usd", "usda", "usdc", "usdz"])
            .set_parent(&self.window);
        if let Some(scene) = dialog.pick_file() {
            self.show(&scene);
        }
    }
}

/// The graphics card that can draw into the window.
async fn card(
    instance: &wgpu::Instance,
    surface: &wgpu::Surface<'_>,
) -> Result<(wgpu::Adapter, wgpu::Device, wgpu::Queue), Error> {
    let options = wgpu::RequestAdapterOptions {
        power_preference: wgpu::PowerPreference::HighPerformance,
        compatible_surface: Some(surface),
        ..Default::default()
    };
    let adapter = instance.request_adapter(&options).await;
    let adapter = adapter.map_err(|error| Error::NoCard(error.to_string()))?;
    let needs = Needs::of(&adapter, RaySearch::Software);
    let device = adapter
        .request_device(&wgpu::DeviceDescriptor {
            label: Some("viewer"),
            required_features: needs.features,
            required_limits: needs.limits,
            ..Default::default()
        })
        .await;
    let (device, queue) = device.map_err(|error| Error::NoCard(error.to_string()))?;
    Ok((adapter, device, queue))
}
