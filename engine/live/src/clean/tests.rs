use std::sync::OnceLock;
use std::thread;

use glam::{DAffine3, DVec3, UVec2, Vec3, dvec3, uvec2, vec3};
use n3_render::{
    Binary, Camera, Light, LightForm, Material, Needs, Network, Object, ObjectId, Projection,
    RaySearch, Setting, Shape, ShapeId, Sky, Space, Step,
};

use super::*;
use crate::Cleaner;

const SIZE: UVec2 = uvec2(256, 192);
const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba32Float;

/// One real device, shared by all tests.
fn gpu() -> &'static (wgpu::Device, wgpu::Queue) {
    static GPU: OnceLock<(wgpu::Device, wgpu::Queue)> = OnceLock::new();
    GPU.get_or_init(|| {
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
        let adapter = pollster::block_on(instance.request_adapter(&Default::default()));
        let adapter = adapter.expect("these tests need a graphics card");
        let needs = Needs::of(&adapter, RaySearch::Software);
        let device = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
            label: Some("tests"),
            required_features: needs.features,
            required_limits: needs.limits,
            ..Default::default()
        }));
        device.expect("the graphics card refused what the renderer needs")
    })
}

/// A window that nobody sees.
struct Window {
    renderer: Renderer,
    scene: Scene,
    /// Two meters wide and deep, lying on the ground.
    sheet: ShapeId,
    clean: CleanPicture,
    screen: wgpu::Texture,
}

fn camera() -> Camera {
    camera_at(0.0)
}

/// So many meters to the right.
fn camera_at(x: f64) -> Camera {
    let to_world = DAffine3::from_translation(dvec3(x, 1.0, 3.0)) * DAffine3::from_rotation_x(-0.2);
    let proportion = SIZE.x as f32 / SIZE.y as f32;
    Camera::centered(to_world, Projection::Perspective, 0.6, proportion)
}

/// An empty scene, and the shape for everything that will be in it.
fn new_scene(renderer: &Renderer) -> (Scene, ShapeId) {
    let mut scene = renderer.new_scene().unwrap();
    let points = [
        vec3(-1.0, 0.0, -1.0),
        vec3(-1.0, 0.0, 1.0),
        vec3(1.0, 0.0, 1.0),
        vec3(1.0, 0.0, -1.0),
    ];
    let sheet = Shape {
        points: &points,
        triangles: &[[0, 1, 2], [0, 2, 3]],
        normals: None,
        named: &[],
    };
    let sheet = scene.add_shape(&sheet).unwrap();
    (scene, sheet)
}

impl Window {
    /// Nothing is in it yet.
    fn open(intel: &Path) -> Self {
        Self::of_size(SIZE, intel)
    }

    fn of_size(size: UVec2, intel: &Path) -> Self {
        let (device, queue) = gpu();
        let renderer = Renderer::new(device, queue, RaySearch::Software).unwrap();
        let (scene, sheet) = new_scene(&renderer);
        let live = renderer.new_live_picture(size, camera()).unwrap();
        let screen = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("screen"),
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
        Self {
            clean: CleanPicture::new(device, queue, live, intel).unwrap(),
            renderer,
            scene,
            sheet,
            screen,
        }
    }

    fn add(&mut self, material: Material, to_world: DAffine3) -> ObjectId {
        let object = Object {
            shape: self.sheet,
            material: self.scene.add_material(material).unwrap(),
            to_world,
        };
        self.scene.add_object(object).unwrap()
    }

    /// A room whose lamp only lights the ceiling. That is hard to draw, so there is a lot of
    /// noise. Returns a red sheet that floats in the middle of it.
    fn add_room(&mut self) -> ObjectId {
        let large = DAffine3::from_scale(dvec3(4.0, 1.0, 4.0));
        self.add(Material::matte(Vec3::splat(0.7)), large);
        let above = DAffine3::from_translation(3.0 * DVec3::Y);
        self.add(Material::matte(Vec3::splat(0.8)), above * large);
        let lamp = LightForm::Rectangle {
            center: dvec3(0.0, 2.5, 0.0),
            right: 0.7 * Vec3::X,
            // It shines up.
            up: 0.7 * Vec3::Z,
        };
        let light = Light {
            form: lamp,
            radiance: Vec3::splat(80.0),
            beam: None,
            seen_by_camera: true,
        };
        self.scene.add_light(light).unwrap();
        let above = DAffine3::from_translation(0.7 * DVec3::Y);
        let small = DAffine3::from_scale(dvec3(0.5, 1.0, 0.5));
        self.add(Material::matte(vec3(0.8, 0.2, 0.1)), above * small)
    }

    /// A wall like a washboard. It is white all over, so only its light and its directions tell
    /// the folds apart.
    fn add_folds(&mut self) {
        for i in 0..24 {
            let lean = if i % 2 == 0 { 0.7 } else { -0.7 };
            let place = DAffine3::from_translation(dvec3(0.0, 0.1 + 0.08 * f64::from(i), 0.0));
            let upright = DAffine3::from_rotation_x(std::f64::consts::FRAC_PI_2 + lean);
            let strip = DAffine3::from_scale(dvec3(1.2, 1.0, 0.05));
            self.add(Material::matte(Vec3::splat(0.8)), place * upright * strip);
        }
    }

    /// Many small tiles that glow in all directions and in all colors. They have no noise.
    fn add_tiles(&mut self) {
        for i in 0..70 {
            let mut glow = Material::matte(Vec3::ZERO);
            glow.settings.emission_luminance = 1.0;
            let color = (vec3(0.618, 0.755, 0.570) * i as f32).fract();
            glow.settings.emission_color = 0.1 + 0.7 * color;
            let place = dvec3(
                0.3 * (f64::from(i % 10) - 4.5),
                0.3 * f64::from(i / 10),
                -0.2 * f64::from(i % 3),
            );
            let turn = DAffine3::from_rotation_z(2.4 * f64::from(i));
            let upright = DAffine3::from_rotation_x(std::f64::consts::FRAC_PI_2);
            let to_world = DAffine3::from_translation(place) * turn * upright;
            self.add(glow, to_world * DAffine3::from_scale(DVec3::splat(0.09)));
        }
    }

    /// One frame. Returns whether something was painted.
    fn frame(&mut self, budget: Duration) -> bool {
        let Self {
            renderer,
            scene,
            clean,
            ..
        } = self;
        clean.advance(renderer, scene, budget).unwrap();
        let mut encoder = gpu().0.create_command_encoder(&Default::default());
        let screen = self.screen.create_view(&Default::default());
        let painted = clean.paint(renderer, &mut encoder, &screen, FORMAT);
        gpu().1.submit([encoder.finish()]);
        gpu().0.poll(wgpu::PollType::wait_indefinitely()).unwrap();
        painted
    }

    /// Looks through another camera and waits until the picture shows that.
    fn look_through(&mut self, camera: Camera) {
        self.clean.live_mut().set_camera(camera);
        self.frames_until(|clean| {
            let best = clean.live().best();
            best.is_some_and(|best| *best.camera() == camera)
        });
    }

    /// Walks to the right, and looks at each step. Returns where it has come to.
    fn walk(&mut self) -> Camera {
        for step in 1..=40 {
            self.look_through(camera_at(0.007 * f64::from(step)));
            // Each small picture is clean before anybody sees it.
            assert!(matches!(self.clean.shown, Shown::Moving(_)), "{step}");
        }
        *self.clean.live().best().unwrap().camera()
    }

    /// Lets Apple's noise remover prepare, which takes a few pictures' time. Says whether there
    /// is one, because older Macs have none. Then there is not much to test.
    fn has_apple(&mut self) -> bool {
        self.frames_until(|clean| clean.quick.is_some());
        let moving = self.clean.moving.tool.as_mut();
        moving.is_ok_and(|moving| moving.wait().is_ok())
    }

    fn frames_until(&mut self, mut is_there: impl FnMut(&CleanPicture) -> bool) {
        for _ in 0..3_000 {
            self.frame(Duration::from_millis(5));
            if is_there(&self.clean) {
                return;
            }
        }
        panic!("that takes too long");
    }

    /// What is on the screen.
    fn colors(&self) -> Vec<Vec3> {
        read(&self.screen)
    }

    /// The scene as it is now, through this camera, without any noise to speak of.
    fn right(&mut self, camera: Camera) -> Vec<Vec3> {
        self.noisy(camera, 1024)
    }

    /// The same with only so many samples.
    fn noisy(&mut self, camera: Camera, samples: u32) -> Vec<Vec3> {
        let mut picture = self.renderer.new_picture(SIZE, camera).unwrap();
        picture.set_seed(samples);
        self.renderer
            .finish(&mut self.scene, &mut picture, samples)
            .unwrap();
        picture.read_color().unwrap()
    }
}

/// The colors of a texture with four times 32 bits.
fn read(texture: &wgpu::Texture) -> Vec<Vec3> {
    let (width, height) = (texture.width(), texture.height());
    let row = (16 * width).next_multiple_of(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT);
    let copy = gpu().0.create_buffer(&wgpu::BufferDescriptor {
        label: Some("copy to read"),
        size: u64::from(row * height),
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    let mut encoder = gpu().0.create_command_encoder(&Default::default());
    encoder.copy_texture_to_buffer(
        texture.as_image_copy(),
        wgpu::TexelCopyBufferInfo {
            buffer: &copy,
            layout: wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(row),
                rows_per_image: None,
            },
        },
        texture.size(),
    );
    encoder.map_buffer_on_submit(&copy, wgpu::MapMode::Read, .., |_| {});
    gpu().1.submit([encoder.finish()]);
    gpu().0.poll(wgpu::PollType::wait_indefinitely()).unwrap();
    let bytes = copy.get_mapped_range(..).unwrap();
    bytes
        .chunks_exact(row as usize)
        .flat_map(|row| bytemuck::cast_slice::<u8, [f32; 4]>(&row[..16 * width as usize]))
        .map(|&[red, green, blue, _]| vec3(red, green, blue))
        .collect()
}

/// How far apart two pictures are in the middle of all pixels.
fn difference(one: &[Vec3], other: &[Vec3]) -> f32 {
    assert_eq!(one.len(), other.len());
    // Lamps are too bright to say anything about noise.
    let squares = one
        .iter()
        .zip(other)
        .map(|(one, other)| one.min(Vec3::ONE).distance_squared(other.min(Vec3::ONE)));
    (squares.sum::<f32>() / one.len() as f32).sqrt()
}

/// The numbers that a screen gets for these colors.
fn on_a_screen(colors: &[Vec3]) -> Vec<Vec3> {
    let curve = |part: f32| {
        if part <= 0.003_130_8 {
            12.92 * part
        } else {
            1.055 * part.powf(1.0 / 2.4) - 0.055
        }
    };
    let color = |color: &Vec3| color.clamp(Vec3::ZERO, Vec3::ONE).map(curve);
    colors.iter().map(color).collect()
}

/// The means of blocks of eight by eight pixels, which have much less noise.
fn blurred(colors: &[Vec3]) -> Vec<Vec3> {
    const BLOCK: u32 = 8;
    let blocks = SIZE / BLOCK;
    let mut means = vec![Vec3::ZERO; blocks.element_product() as usize];
    for (i, color) in (0..).zip(colors) {
        let block = uvec2(i % SIZE.x, i / SIZE.x) / BLOCK;
        means[(block.y * blocks.x + block.x) as usize] +=
            color.min(Vec3::ONE) / (BLOCK * BLOCK) as f32;
    }
    means
}

fn samples_of(clean: &CleanPicture) -> u32 {
    match &clean.shown {
        Shown::Still(_, state) => state.samples,
        Shown::Noisy { .. } | Shown::Moving(_) => 0,
    }
}

#[test]
fn pictures_at_rest_get_clean() {
    let mut window = Window::open(&CleanPicture::intel());
    window.add_room();
    window.frames_until(|clean| samples_of(clean) >= FIRST);
    let shown = window.colors();
    let samples = samples_of(&window.clean);
    // Clean pictures get better than what is enough for the other tests.
    let right = window.noisy(camera(), 4096);
    let noise = difference(&window.noisy(camera(), samples), &right);
    let left = difference(&shown, &right);
    assert!(left < noise / 3.0, "{left} of {noise} at {samples} samples");

    // It goes on until it is good enough, but it only starts again when that is worth it.
    let mut last = samples;
    while !window.clean.is_finished(128) {
        window.frames_until(|clean| samples_of(clean) != last);
        let next = samples_of(&window.clean);
        assert!(next >= (last + 1).next_power_of_two(), "{last} {next}");
        last = next;
    }
    assert!(last >= 128);
    let left_at_the_end = difference(&window.colors(), &right);
    assert!(left_at_the_end < 0.55 * left, "{left_at_the_end} of {left}");
}

#[test]
fn finished_pictures_get_clean_one_after_the_other() {
    let intel = CleanPicture::intel();
    let mut window = Window::open(&intel);
    let red = window.add_room();
    let mut cleaner = Cleaner::new(&gpu().0, &gpu().1, &intel).unwrap();
    for step in 0..2 {
        // Nothing of the first picture may stay in the second.
        let object = *window.scene.object(red).unwrap();
        let to_world = DAffine3::from_translation(DVec3::X * f64::from(step)) * object.to_world;
        let moved = Object { to_world, ..object };
        window.scene.set_object(red, moved).unwrap();
        let right = window.noisy(camera(), 4096);
        let mut picture = window.renderer.new_picture(SIZE, camera()).unwrap();
        picture.set_guides(Guides::Still).unwrap();
        let Window {
            renderer, scene, ..
        } = &mut window;
        renderer.finish(scene, &mut picture, 16).unwrap();
        let clean = cleaner.clean(renderer, &picture).unwrap();
        let noise = difference(&picture.read_color().unwrap(), &right);
        let left = difference(&read(&clean), &right);
        assert!(left < noise / 3.0, "{left} of {noise}");
    }
}

#[test]
fn the_noise_can_be_seen() {
    let mut window = Window::open(&CleanPicture::intel());
    window.add_room();
    window.frames_until(|clean| samples_of(clean) >= FIRST);
    let clean = window.colors();
    window.clean.show_noise(true);
    window.frame(Duration::from_millis(5));
    let noisy = window.colors();
    // The card divides a little differently than the processor.
    let full = window.clean.live().full().unwrap().read_color().unwrap();
    assert!(difference(&noisy, &full) < 1e-5);
    window.clean.show_noise(false);
    window.frame(Duration::from_millis(5));
    let shown = [clean, noisy, window.colors()];
    let right = window.right(camera());
    let [before, noise, after] = shown.map(|colors| difference(&colors, &right));
    // While the clean picture was made, the other one has got more samples.
    assert!(before < 0.6 * noise, "{before} {noise}");
    assert!(after < 0.6 * noise, "{after} {noise}");
}

/// Only the small picture handed to the moving filter is a pinhole view.
/// The same camera has to trace the real aperture at rest or without that filter.
#[test]
fn the_lens_follows_the_picture_that_was_drawn() {
    let mut window = Window::open(&CleanPicture::intel());
    window.add_room();
    if !window.has_apple() {
        return;
    }
    let mut first = camera_at(0.1);
    first.lens = Some(n3_render::Lens {
        radius: 0.025,
        focus: 3.0,
    });
    window.look_through(first);
    let quick = window.clean.live().quick().unwrap();
    assert_eq!(quick.camera(), &first);
    let window_size = (first.window_high - first.window_low).abs();
    let scale = (SIZE / 2).as_vec2() / window_size * 0.025;
    assert_eq!(
        optics_of(quick),
        Optics::Lens {
            scale: scale.to_array(),
            focus: 3.0
        }
    );

    window.frames_until(|clean| clean.live().full().is_some());
    let full = window.clean.live().full().unwrap();
    assert_eq!(full.camera(), &first);
    assert_eq!(optics_of(full), Optics::Surface);

    window.clean.moving.tool = Err(n3_denoise::Error::Unsupported("test".into()));
    window.clean.keep_guides().unwrap();
    let mut next = camera_at(0.2);
    next.lens = first.lens;
    window.look_through(next);
    let quick = window.clean.live().quick().unwrap();
    assert_eq!(quick.camera(), &next);
    assert_eq!(optics_of(quick), Optics::Surface);
    assert_eq!(quick.guides(), Guides::None);
}

/// Somebody walks along the room.
#[test]
fn pictures_in_motion_get_clean() {
    let mut window = Window::open(&CleanPicture::intel());
    window.add_room();
    if !window.has_apple() {
        return;
    }
    let camera = window.walk();
    let shown = window.colors();
    let right = window.right(camera);
    let noise = difference(&window.noisy(camera, 1), &right);
    let left = difference(&shown, &right);
    assert!(left < 0.4 * noise, "{left} of {noise}");
}

/// What is wrong with the tiles is not noise. They are at the wrong place then, or not sharp.
#[test]
fn edges_stay_sharp_in_motion() {
    let mut window = Window::open(&CleanPicture::intel());
    window.add_tiles();
    if !window.has_apple() {
        return;
    }
    let camera = window.walk();
    let shown = window.colors();
    let right = window.right(camera);
    // Apple's noise remover mixes colors as a screen shows them. In light, bright tiles on black
    // get a little smaller.
    let left = difference(&on_a_screen(&shown), &on_a_screen(&right));
    // It is 0.11 when nobody says where in their pixels the samples are, and 0.17 when nobody
    // says how the tiles move.
    assert!(left < 0.095, "{left}");
}

/// Folds of one color look like a flat wall to a noise remover that does not know their directions.
#[test]
fn folds_stay_sharp_in_motion() {
    let mut window = Window::open(&CleanPicture::intel());
    window.add_room();
    window.add_folds();
    if !window.has_apple() {
        return;
    }
    let camera = window.walk();
    let right = window.right(camera);
    let left = difference(&window.colors(), &right);
    assert!(left < 0.19, "{left}");
}

/// Noise removal takes a while, and somebody may turn the camera meanwhile.
#[test]
fn nobody_sees_what_was_there_before() {
    let mut window = Window::open(&CleanPicture::intel());
    window.add_room();
    window.has_apple();
    turn_away(&mut window);
    // Older Macs only have Intel's.
    window.clean.moving = Remover::new(Err(n3_denoise::Error::Unsupported("Too old".into())));
    window.clean.keep_guides().unwrap();
    turn_away(&mut window);
}

fn turn_away(window: &mut Window) {
    // There is nothing at all.
    let mut away = camera();
    away.to_world *= DAffine3::from_rotation_y(std::f64::consts::PI);
    for step in 0..6 {
        window.clean.live_mut().set_camera(camera());
        // A clean picture of the room is on its way.
        window.frames_until(|clean| clean.given.is_some_and(|given| given.samples >= 4 << step));
        window.look_through(away);
        // From now on it never comes back.
        for _ in 0..8 {
            let brightest = window.colors().into_iter().fold(Vec3::ZERO, Vec3::max);
            assert!(brightest.max_element() < 1e-3, "{brightest}");
            window.frame(Duration::from_millis(1));
        }
    }
}

/// Somebody opens another file in the same window.
#[test]
fn another_scene_begins_afresh() {
    let mut window = Window::open(&CleanPicture::intel());
    window.add_tiles();
    if !window.has_apple() {
        return;
    }
    let camera = window.walk();
    // This one is empty.
    (window.scene, window.sheet) = new_scene(&window.renderer);
    let live = window.renderer.new_live_picture(SIZE, camera).unwrap();
    window.clean.go_on_with(live).unwrap();
    window.look_through(camera);
    assert!(matches!(window.clean.shown, Shown::Moving(_)));
    let brightest = window.colors().into_iter().fold(Vec3::ZERO, Vec3::max);
    assert!(brightest.max_element() < 1e-3, "{brightest}");
}

#[test]
fn a_change_shows_as_soon_as_there_is_a_picture_of_it() {
    let mut window = Window::open(&CleanPicture::intel());
    let sheet = window.add_room();
    window.has_apple();
    let object = *window.scene.object(sheet).unwrap();
    for (place, is_next_on_its_way) in [(1.2, false), (0.0, true)] {
        window.frames_until(|clean| match clean.shown {
            Shown::Still(_, state) => (clean.given != Some(state)) == is_next_on_its_way,
            _ => false,
        });
        let (samples, before) = (samples_of(&window.clean), window.colors());
        let old = blurred(&window.right(camera()));
        let beside = DAffine3::from_translation(dvec3(place, 0.0, 0.0));
        let moved = Object {
            to_world: beside * object.to_world,
            ..object
        };
        window.scene.set_object(sheet, moved).unwrap();
        let new = blurred(&window.right(camera()));
        assert!(difference(&old, &new) > 0.1, "{}", difference(&old, &new));
        while window.clean.still.tool.as_mut().unwrap().is_busy() {
            thread::sleep(Duration::from_millis(1));
        }
        // Until then the old one stays, or a clearer one of the same takes its place.
        window.frame(Duration::ZERO);
        let shown = window.colors();
        if is_next_on_its_way {
            assert!(samples_of(&window.clean) > samples);
            let off = difference(&blurred(&shown), &old);
            assert!(off < 0.05, "{off}");
        } else {
            assert!(difference(&before, &shown) < 1e-6);
        }
        window.frames_until(|clean| !matches!(clean.shown, Shown::Still(..)));
        window.frames_until(|clean| samples_of(clean) >= FIRST);
        let off = difference(&blurred(&window.colors()), &new);
        assert!(off < 0.05, "{off}");
    }
}

/// When the card gives up a part of the large picture, that is another one from then on. The clean
/// picture that was on its way takes the memory of the one that is shown, and gives it back to be
/// painted.
#[test]
fn what_is_shown_is_never_painted_over() {
    let mut window = Window::open(&CleanPicture::intel());
    window.add_room();
    window.has_apple();
    window.frames_until(|clean| samples_of(clean) >= FIRST);
    let mut before = (samples_of(&window.clean), window.colors());
    let mut others = 0;
    for _ in 0..200 {
        window.frame(Duration::from_millis(5));
        let now = (samples_of(&window.clean), window.colors());
        assert!(now.0 != before.0 || now.1 == before.1);
        before = now;
        if let Some(given) = &mut window.clean.given
            && given.edition != 0
        {
            others += 1;
            // No two of them say the same.
            *given = State {
                edition: 0,
                samples: 1_000_000 + others,
            };
        }
    }
    assert!(others > 3, "{others}");
}

/// To find out how gray this is takes almost as long as a material may take.
fn laborious_gray() -> Material {
    let mut network = Network::default();
    let place = network.add(Step::Position(Space::Shape));
    let lacunarity = network.add(Step::value(2.0));
    let diminish = network.add(Step::value(0.5));
    let gray = network.add(Step::value(0.5));
    let mut darkest = gray;
    for _ in 0..250 {
        let noise = network.add(Step::Noise {
            place,
            octaves: 16,
            lacunarity,
            diminish,
        });
        darkest = network.add(Step::Binary(Binary::Minimum, darkest, noise));
    }
    let color = network.add(Step::Binary(Binary::Maximum, darkest, gray));
    network.set(Setting::BaseColor, color);
    Material {
        network,
        ..Material::matte(Vec3::ONE)
    }
}

/// Somebody looks at the sky, and then at something that is so much work that the card gives it up
/// at first. The noise remover had already got that picture, and there was nothing to see in it.
#[test]
fn a_surprise_in_motion_shows_no_noise() {
    let mut window = Window::of_size(uvec2(1024, 768), &CleanPicture::intel());
    window.scene.set_sky(Sky::even(Vec3::ONE)).unwrap();
    let large = DAffine3::from_scale(dvec3(90.0, 1.0, 90.0));
    window.add(laborious_gray(), large);
    if !window.has_apple() {
        return;
    }
    let turned = |step: u32, turn: f64| Camera {
        to_world: DAffine3::from_translation(dvec3(0.001 * f64::from(step), 1.0, 0.0))
            * DAffine3::from_rotation_x(turn),
        ..camera()
    };
    let down = -std::f64::consts::FRAC_PI_2;
    window.look_through(turned(0, down));
    window.frames_until(|clean| clean.is_finished(FIRST));
    let mut surprises = 0;
    for step in 1..40 {
        let turn = if step / 4 % 2 == 0 { 1.0 } else { down };
        let camera = turned(step, turn);
        window.clean.live_mut().set_camera(camera);
        let mut editions = Vec::new();
        window.frames_until(|clean| {
            let quick = clean.live().quick();
            let Some(quick) = quick.filter(|quick| *quick.camera() == camera) else {
                return false;
            };
            assert!(!matches!(clean.shown, Shown::Noisy { .. }), "{step}");
            editions.push(quick.edition());
            // The card has finished it by the next frame.
            editions.len() > 2 && editions[editions.len() - 2] == quick.edition()
        });
        surprises += editions.windows(2).filter(|two| two[0] != two[1]).count();
    }
    assert!(surprises > 0, "the card did everything at once");
    assert_eq!(window.clean.problems().next(), None);
    assert_eq!(window.clean.moving.trouble, 0);
}

/// Losses are forgotten after a while, or four of them in a whole day would be too many.
#[test]
fn what_goes_well_makes_up_for_losses() {
    let mut window = Window::open(&CleanPicture::intel());
    window.add_room();
    let has_apple = window.has_apple();
    window.clean.moving.trouble = MOST_TROUBLE;
    window.clean.still.trouble = MOST_TROUBLE;
    for step in 1..5 {
        window.look_through(camera_at(0.01 * f64::from(step)));
    }
    window.frames_until(|clean| clean.is_finished(64));
    if has_apple {
        assert!(window.clean.moving.trouble < MOST_TROUBLE - 1);
    }
    assert!(window.clean.still.trouble < MOST_TROUBLE - 1);
}

/// Nobody waits until there are twice as many samples.
#[test]
fn a_picture_that_was_lost_is_made_again_at_once() {
    let mut window = Window::open(&CleanPicture::intel());
    window.add_room();
    window.has_apple();
    window.frames_until(|clean| samples_of(clean) >= 32);
    let samples = window.clean.given.unwrap().samples;
    window.clean.still.tool.as_mut().unwrap().wait().unwrap();
    window
        .clean
        .still_failed(n3_denoise::Error::LostWork)
        .unwrap();
    window.frame(Duration::ZERO);
    let given = window.clean.given.unwrap();
    assert!((samples..2 * samples).contains(&given.samples), "{given:?}");
}

#[test]
fn pictures_with_many_samples_are_worth_more_care() {
    assert_eq!(quality_for(FIRST), Quality::Fast);
    assert_eq!(quality_for(1024), Quality::High);
}

/// What had no room at the old size may have some now.
#[test]
fn another_size_is_another_chance() {
    let mut window = Window::open(&CleanPicture::intel());
    window.add_room();
    let has_apple = window.has_apple();
    let no_room = || n3_denoise::Error::OutOfMemory { what: "a picture" };
    window.clean.moving.failed(no_room()).unwrap();
    window.clean.still.failed(no_room()).unwrap();
    assert_eq!(window.clean.problems().count(), 2);
    let smaller = window.renderer.new_live_picture(SIZE / 2, camera());
    window.clean.go_on_with(smaller.unwrap()).unwrap();
    let still_wrong = window.clean.problems().count();
    assert_eq!(still_wrong, if has_apple { 0 } else { 1 });
}

/// The noise removers get what they ask for, each in its own layer.
#[test]
fn layers_show_what_they_are_called() {
    let mut window = Window::open(&CleanPicture::intel());
    window.scene.set_sky(Sky::even(Vec3::splat(0.5))).unwrap();
    let mut metal = Material::matte(vec3(0.9, 0.4, 0.2));
    metal.settings.base_metalness = 1.0;
    metal.settings.specular_weight = 1.0;
    // Not rough enough to pass for something matte.
    metal.settings.specular_roughness = 0.1;
    window.add(metal, DAffine3::from_scale(dvec3(9.0, 1.0, 9.0)));
    // Three meters above the floor.
    let to_world = DAffine3::from_translation(3.0 * DVec3::Y)
        * DAffine3::from_rotation_x(-std::f64::consts::FRAC_PI_2);
    let camera = Camera {
        to_world,
        ..camera()
    };
    let mut picture = window.renderer.new_picture(SIZE, camera).unwrap();
    picture.set_guides(Guides::Moving).unwrap();
    window
        .renderer
        .finish(&mut window.scene, &mut picture, 4)
        .unwrap();
    let mut middle = |layer| {
        let mut encoder = gpu().0.create_command_encoder(&Default::default());
        let screen = window.screen.create_view(&Default::default());
        paint(
            &mut window.renderer,
            &picture,
            layer,
            &mut encoder,
            &screen,
            FORMAT,
        );
        gpu().1.submit([encoder.finish()]);
        let colors = window.colors();
        colors[colors.len() / 2 + SIZE.x as usize / 2]
    };
    let near = |shown: Vec3, right: Vec3, layer| {
        assert!(
            shown.distance(right) < 0.02,
            "{layer:?}: {shown} instead of {right}"
        );
    };
    near(
        middle(Layer::Color),
        0.5 * vec3(0.9, 0.4, 0.2),
        Layer::Color,
    );
    near(middle(Layer::SurfaceColor), Vec3::ZERO, Layer::SurfaceColor);
    near(
        middle(Layer::MirrorColor),
        vec3(0.9, 0.4, 0.2),
        Layer::MirrorColor,
    );
    near(middle(Layer::Normal), Vec3::Y, Layer::Normal);
    let first = |shown: Vec3| Vec3::splat(shown.x);
    near(
        first(middle(Layer::Roughness)),
        Vec3::splat(0.1),
        Layer::Roughness,
    );
    near(first(middle(Layer::Depth)), Vec3::splat(3.0), Layer::Depth);
    near(middle(Layer::Motion), Vec3::ZERO, Layer::Motion);
}

/// The first sum of two such lights is no number any more.
#[test]
fn light_that_is_missing_is_told() {
    let mut window = Window::open(&CleanPicture::intel());
    let bright = Vec3::splat(3e38);
    window.scene.set_sky(Sky::even(bright)).unwrap();
    let all_around = LightForm::Sun {
        direction: Vec3::X,
        angle: std::f32::consts::TAU,
    };
    let light = Light {
        form: all_around,
        radiance: bright,
        beam: None,
        seen_by_camera: false,
    };
    window.scene.add_light(light).unwrap();
    window.add(
        Material::matte(Vec3::ONE),
        DAffine3::from_scale(dvec3(9.0, 1.0, 9.0)),
    );
    window.frames_until(|clean| clean.live().full().is_some_and(|full| full.samples() > 1));
    window.frame(Duration::ZERO);
    let problems: Vec<String> = window.clean.problems().collect();
    let last = problems.last().unwrap();
    assert!(last.starts_with("Some light is missing: "), "{problems:?}");
    let live = window.clean.live();
    let broken = [live.quick(), live.full()].map(|it| it.unwrap().broken_samples());
    assert!(broken.iter().all(|broken| *broken > 0), "{broken:?}");
    assert_eq!(live.broken_samples(), broken[0] + broken[1]);
}

/// Pictures keep their noise then, and somebody hears why.
#[test]
fn without_noise_removers_there_are_pictures_too() {
    let mut window = Window::open(Path::new("/nowhere"));
    window.add_room();
    if window.has_apple() {
        // The one from when things moved stays until the noise is lower without it.
        window.look_through(camera_at(0.1));
        loop {
            window.frame(Duration::from_millis(1));
            let samples = window.clean.live().full().map_or(0, Picture::samples);
            let is_clean = matches!(window.clean.shown, Shown::Moving(_));
            assert_eq!(is_clean, samples < ALONE, "{samples}");
            if samples >= ALONE {
                break;
            }
        }
    }
    window.clean.moving = Remover::new(Err(n3_denoise::Error::Unsupported("Too old".into())));
    window.clean.keep_guides().unwrap();
    let problems: Vec<String> = window.clean.problems().collect();
    let [moving, still] = &problems[..] else {
        panic!("{problems:?}");
    };
    assert_eq!(
        moving,
        "Pictures in motion keep their noise: this computer cannot do it: Too old."
    );
    assert!(still.starts_with("Pictures that stand still keep their noise: "));
    assert!(still.contains("get_intel.py"), "{still}");

    window.frames_until(|clean| clean.is_finished(64));
    // Nobody pays for guides that nobody needs.
    let live = window.clean.live();
    let (quick, full) = (live.quick().unwrap(), live.full().unwrap());
    assert_eq!([quick, full].map(Picture::guides), [Guides::None; 2]);
    let camera = *full.camera();
    let right = blurred(&window.right(camera));
    let off = difference(&blurred(&window.colors()), &right);
    assert!(off < 0.05, "{off}");
}

/// Other programs can make the card lose work, but nobody waits forever for one that always
/// fails.
#[test]
fn a_noise_remover_may_fail_now_and_then() {
    use n3_denoise::Error::{DeviceLost, LostWork, NotPainted, OutOfMemory};
    let mut remover = Remover::new(Ok(()));
    for _ in 0..10 {
        for _ in 0..3 {
            remover.failed(LostWork).unwrap();
        }
        assert!(remover.tool.is_ok());
        for _ in 0..6 {
            remover.went_well();
        }
    }
    // It was not its fault.
    for _ in 0..100 {
        remover.failed(NotPainted).unwrap();
    }
    assert!(remover.tool.is_ok());
    for _ in 0..4 {
        remover.failed(LostWork).unwrap();
    }
    assert!(matches!(remover.tool, Err(LostWork)));

    let mut remover = Remover::new(Ok(()));
    let everything_is_gone = remover.failed(DeviceLost);
    assert!(matches!(everything_is_gone, Err(Error::DeviceLost)));
    remover.failed(OutOfMemory { what: "a picture" }).unwrap();
    assert!(remover.tool.is_err());
}

/// A window that somebody makes larger shows what it has until there is more.
#[test]
fn another_size_does_not_make_the_window_black() {
    let mut window = Window::open(&CleanPicture::intel());
    window.add_room();
    window.frames_until(|clean| clean.is_finished(64));
    let before = window.colors();
    let larger = window
        .renderer
        .new_live_picture(SIZE + 32, camera())
        .unwrap();
    window.clean.go_on_with(larger).unwrap();
    // It has no time at all to draw.
    assert!(window.frame(Duration::ZERO));
    assert!(difference(&before, &window.colors()) < 1e-6);
    // Then everything begins anew, though both pictures have been through the same.
    window.frames_until(|clean| clean.live().quick().is_some());
    assert_eq!(samples_of(&window.clean), 0);
    window.frames_until(|clean| samples_of(clean) >= FIRST);
    assert!(samples_of(&window.clean) < 64);
    assert_eq!(window.clean.live().size(), SIZE + 32);
}

/// It takes a moment until the programs for metal are ready. Until then it looks matte.
#[test]
fn a_picture_is_finished_when_metal_looks_like_metal() {
    let mut window = Window::open(&CleanPicture::intel());
    window.add_room();
    let mut metal = Material::matte(Vec3::splat(0.9));
    metal.settings.base_metalness = 1.0;
    metal.settings.specular_weight = 1.0;
    metal.settings.specular_roughness = 0.1;
    let upright = DAffine3::from_rotation_x(std::f64::consts::FRAC_PI_2);
    let above = DAffine3::from_translation(dvec3(0.0, 1.0, -0.8));
    window.add(metal, above * upright);
    window.frames_until(|clean| {
        // This Mac may still know the programs from the last time. Then it never is.
        if clean.live().full().is_some_and(Picture::is_provisional) {
            assert!(!clean.is_finished(1));
        }
        clean.is_finished(16)
    });
    let right = blurred(&window.right(camera()));
    let off = difference(&blurred(&window.colors()), &right);
    assert!(off < 0.05, "{off}");
}
