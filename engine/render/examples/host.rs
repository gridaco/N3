//! A tiny host, the way a 2D program would be one. It draws a poster on the graphics card, puts it
//! into a small 3D scene without copying it, and lays the picture over a background of its own.
//!
//! `cargo run -p n3-render --example host -- WINDOW.png [DEPTH.png]` writes down what its window
//! would show, and how far away everything is.

use std::error::Error;
use std::f32::consts::{PI, TAU};

use n3_render::glam::dcamera::rh::view::look_at_affine3;
use n3_render::glam::{DAffine3, DVec3, UVec2, Vec2, Vec3, dvec3, uvec2, vec2, vec3};
use n3_render::{
    Camera, Encoding, FirstHit, Layer, Light, LightForm, Material, NamedValues, Needs, Object,
    OpenPbr, Projection, RaySearch, Rays, Renderer, Role, Scene, Shape, ShapeId, Sky, Values, wgpu,
};
use wgpu::{TextureFormat, TextureUsages};

type Failure = Box<dyn Error>;

/// The rows that the card copies have to be a multiple of 64 pixels long.
const WINDOW: UVec2 = uvec2(1280, 832);
const POSTER: UVec2 = uvec2(768, 1024);

fn main() -> Result<(), Failure> {
    let mut files = std::env::args_os().skip(1);
    let file = files.next().ok_or("host WINDOW.png [DEPTH.png]")?;
    let (window, seen) = Host::open()?.show(WINDOW, 512)?;
    let UVec2 { x, y } = WINDOW;
    image::save_buffer(file, &window, x, y, image::ExtendedColorType::Rgba8)?;
    if let Some(file) = files.next() {
        // White is two meters away, and black is five meters away or nothing at all.
        let gray = |hit: &FirstHit| (255.0 * (5.0 - hit.depth) / 3.0) as u8;
        let depth: Vec<u8> = seen.iter().map(gray).collect();
        image::save_buffer(file, &depth, x, y, image::ExtendedColorType::L8)?;
    }
    Ok(())
}

struct Host {
    device: wgpu::Device,
    queue: wgpu::Queue,
}

impl Host {
    /// The device is the host's own. It only has to offer what the renderer needs as well.
    fn open() -> Result<Self, Failure> {
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor {
            flags: Needs::flags(),
            ..wgpu::InstanceDescriptor::new_without_display_handle()
        });
        let adapter = pollster::block_on(instance.request_adapter(&Default::default()))?;
        let needs = Needs::of(&adapter, RaySearch::Software);
        let device = adapter.request_device(&wgpu::DeviceDescriptor {
            required_features: needs.features,
            required_limits: needs.limits,
            ..Default::default()
        });
        let (device, queue) = pollster::block_on(device)?;
        Ok(Self { device, queue })
    }

    /// What the window shows, and what is where in it.
    fn show(&self, size: UVec2, samples: u32) -> Result<(Vec<u8>, Vec<FirstHit>), Failure> {
        // The poster is not an sRGB texture, because its colors were premultiplied as they are.
        let poster = self.draw("poster", POSTER, TextureFormat::Rgba8Unorm, &[]);
        let mut renderer = Renderer::new(&self.device, &self.queue, RaySearch::Software)?;
        let mut scene = build(&renderer, &poster)?;
        let mut picture = renderer.new_picture(size, camera(size))?;
        // So the poster stays out of what the window does to the light of the scene.
        picture.keep_layers(true)?;
        renderer.finish(&mut scene, &mut picture, samples)?;

        let format = TextureFormat::Rgba16Float;
        let mut encoder = self.device.create_command_encoder(&Default::default());
        let layers = [Layer::Scene, Layer::Artwork].map(|layer| {
            let view = self.texture(size, format).create_view(&Default::default());
            renderer.paint_layer(&picture, layer, &mut encoder, &view, format);
            view
        });
        self.queue.submit([encoder.finish()]);
        let window = self.draw("window", size, TextureFormat::Rgba8Unorm, &layers);
        Ok((self.read(&window)?, picture.read_first_hits()?))
    }

    fn texture(&self, size: UVec2, format: TextureFormat) -> wgpu::Texture {
        self.device.create_texture(&wgpu::TextureDescriptor {
            label: None,
            size: wgpu::Extent3d {
                width: size.x,
                height: size.y,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            // The renderer needs the second one.
            usage: TextureUsages::RENDER_ATTACHMENT
                | TextureUsages::TEXTURE_BINDING
                | TextureUsages::COPY_SRC,
            view_formats: &[],
            texture_binding_view_dimension: None,
        })
    }

    /// Fills a new texture with one of the programs in `host.wgsl`, which may look at others.
    fn draw(
        &self,
        program: &str,
        size: UVec2,
        format: TextureFormat,
        others: &[wgpu::TextureView],
    ) -> wgpu::Texture {
        let device = &self.device;
        let shader = device.create_shader_module(wgpu::include_wgsl!("host.wgsl"));
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some(program),
            layout: None,
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("cover"),
                compilation_options: Default::default(),
                buffers: &[],
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some(program),
                compilation_options: Default::default(),
                targets: &[Some(format.into())],
            }),
            primitive: Default::default(),
            depth_stencil: None,
            multisample: Default::default(),
            multiview_mask: None,
            cache: None,
        });
        let texture = self.texture(size, format);
        let mut encoder = device.create_command_encoder(&Default::default());
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: &texture.create_view(&Default::default()),
                depth_slice: None,
                resolve_target: None,
                ops: Default::default(),
            })],
            ..Default::default()
        });
        pass.set_pipeline(&pipeline);
        if !others.is_empty() {
            let entry = |(binding, view)| wgpu::BindGroupEntry {
                binding,
                resource: wgpu::BindingResource::TextureView(view),
            };
            let entries: Vec<_> = (0..).zip(others).map(entry).collect();
            let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some(program),
                layout: &pipeline.get_bind_group_layout(0),
                entries: &entries,
            });
            pass.set_bind_group(0, &group, &[]);
        }
        pass.draw(0..3, 0..1);
        drop(pass);
        self.queue.submit([encoder.finish()]);
        texture
    }

    /// The bytes of a texture with four for each pixel.
    fn read(&self, texture: &wgpu::Texture) -> Result<Vec<u8>, Failure> {
        let size = texture.size();
        let row = 4 * size.width;
        let buffer = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: None,
            size: u64::from(row) * u64::from(size.height),
            usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let layout = wgpu::TexelCopyBufferLayout {
            offset: 0,
            bytes_per_row: Some(row),
            rows_per_image: None,
        };
        let to = wgpu::TexelCopyBufferInfo {
            buffer: &buffer,
            layout,
        };
        let mut encoder = self.device.create_command_encoder(&Default::default());
        encoder.copy_texture_to_buffer(texture.as_image_copy(), to, size);
        self.queue.submit([encoder.finish()]);
        // Should this fail, there is nothing to look at below.
        buffer.map_async(wgpu::MapMode::Read, .., |_| {});
        self.device.poll(wgpu::PollType::wait_indefinitely())?;
        Ok(buffer.get_mapped_range(..)?.to_vec())
    }
}

/// A poster on a white slab, a ball in front of it and another one behind it. Lengths are meters,
/// and Y is up.
fn build(renderer: &Renderer, poster: &wgpu::Texture) -> Result<Scene, Failure> {
    let mut scene = renderer.new_scene()?;
    // There is light from everywhere, but nothing to see behind the things.
    scene.set_sky(Sky {
        light: vec3(0.32, 0.36, 0.44),
        backdrop: None,
    })?;
    scene.add_light(Light {
        form: LightForm::Ball {
            center: dvec3(-2.0, 3.0, 2.5),
            radius: 0.4,
        },
        radiance: 110.0 * vec3(1.0, 0.9, 0.78),
        beam: None,
        seen_by_camera: false,
    })?;

    let slab = scene.add_shape(&Shape {
        points: &CORNERS,
        triangles: &SIDES,
        normals: None,
        named: &[],
    })?;
    let ball = add_ball(&mut scene)?;
    let polished = |color, metalness, roughness| Material {
        settings: OpenPbr {
            base_color: color,
            base_metalness: metalness,
            specular_roughness: roughness,
            ..Default::default()
        },
        ..Default::default()
    };
    // Other things do not see the mirror, only its shadow. So it throws no bright spots on them,
    // which would take many more samples.
    let mirror = Role {
        seen_by: Rays::CAMERA | Rays::SHADOW,
        ..Default::default()
    };
    for (shape, material, size, place, role) in [
        (
            slab,
            Material::matte(Vec3::splat(0.8)),
            dvec3(1.05, 0.04, 0.7),
            dvec3(0.0, -0.04, 0.0),
            Role::default(),
        ),
        (
            ball,
            polished(Vec3::splat(0.9), 1.0, 0.05),
            DVec3::splat(0.2),
            dvec3(0.42, 0.2, 0.36),
            mirror,
        ),
        (
            ball,
            polished(vec3(0.75, 0.1, 0.05), 0.0, 0.2),
            DVec3::splat(0.25),
            dvec3(-0.16, 0.25, -0.35),
            Role::default(),
        ),
    ] {
        let material = scene.add_material(material)?;
        let to_world = DAffine3::from_translation(place) * DAffine3::from_scale(size);
        let object = scene.add_object(Object {
            shape,
            material,
            to_world,
        })?;
        scene.set_role(object, role)?;
    }

    // The poster is on the same device, so the scene can use it where it is.
    let texture = scene.add_texture_of(poster)?;
    let material = scene.add_material(Material::artwork(texture, "st", Encoding::Srgb))?;
    let shape = add_sheet(&mut scene)?;
    let standing = DAffine3::from_translation(dvec3(-0.1, 0.0, 0.0));
    // A small copy lies on the slab. There is no gap between them.
    let lying = DAffine3::from_translation(dvec3(-0.72, 0.0, 0.58))
        * DAffine3::from_rotation_y(0.3)
        * DAffine3::from_rotation_x(-PI as f64 / 2.0)
        * DAffine3::from_scale(DVec3::splat(0.3));
    for to_world in [standing, lying] {
        let object = scene.add_object(Object {
            shape,
            material,
            to_world,
        })?;
        // It throws a shadow and shows in mirrors, but its colors do not light the slab.
        let role = Role {
            seen_by: Rays::all() - Rays::MATTE,
            order: 1,
            layer: Layer::Artwork,
        };
        scene.set_role(object, role)?;
    }
    Ok(scene)
}

fn camera(size: UVec2) -> Camera {
    let (eye, target) = (dvec3(1.1, 1.1, 3.4), dvec3(0.0, 0.4, 0.0));
    let to_world = look_at_affine3(eye, target, DVec3::Y).inverse();
    let aspect = size.x as f32 / size.y as f32;
    Camera::centered(to_world, Projection::Perspective, 0.42, aspect)
}

/// A box from -1 to 1 along each axis.
const CORNERS: [Vec3; 8] = [
    vec3(-1.0, -1.0, 1.0),
    vec3(1.0, -1.0, 1.0),
    vec3(1.0, 1.0, 1.0),
    vec3(-1.0, 1.0, 1.0),
    vec3(-1.0, -1.0, -1.0),
    vec3(1.0, -1.0, -1.0),
    vec3(1.0, 1.0, -1.0),
    vec3(-1.0, 1.0, -1.0),
];
const SIDES: [[u32; 3]; 12] = [
    [0, 1, 2],
    [0, 2, 3],
    [1, 5, 6],
    [1, 6, 2],
    [5, 4, 7],
    [5, 7, 6],
    [4, 0, 3],
    [4, 3, 7],
    [3, 2, 6],
    [3, 6, 7],
    [4, 5, 1],
    [4, 1, 0],
];

/// With a radius of one meter.
fn add_ball(scene: &mut Scene) -> Result<ShapeId, Failure> {
    const AROUND: u32 = 128;
    const DOWN: u32 = 64;
    let at = |i: u32| {
        let (around, down) = (i % (AROUND + 1), i / (AROUND + 1));
        let turn = Vec2::from_angle(TAU * around as f32 / AROUND as f32);
        let (away, height) = (PI * down as f32 / DOWN as f32).sin_cos();
        vec3(away * turn.x, height, -away * turn.y)
    };
    let points: Vec<Vec3> = (0..(AROUND + 1) * (DOWN + 1)).map(at).collect();
    let two = |i: u32| {
        let first = i / AROUND * (AROUND + 1) + i % AROUND;
        let below = first + AROUND + 1;
        [[first, below, below + 1], [first, below + 1, first + 1]]
    };
    let triangles: Vec<_> = (0..AROUND * DOWN).flat_map(two).collect();
    // Those at the poles would have no area.
    let has_area = |[a, b, c]: &[u32; 3]| {
        let [a, b, c] = [a, b, c].map(|i| points[*i as usize]);
        a.distance(b).min(b.distance(c)).min(c.distance(a)) > 1e-4
    };
    let triangles: Vec<_> = triangles.into_iter().filter(has_area).collect();
    Ok(scene.add_shape(&Shape {
        points: &points,
        triangles: &triangles,
        normals: Some(Values::Points(&points)),
        named: &[],
    })?)
}

/// As large as the poster, one meter high, with zero in the middle of its lower edge.
fn add_sheet(scene: &mut Scene) -> Result<ShapeId, Failure> {
    let places = [Vec2::ZERO, Vec2::X, Vec2::ONE, Vec2::Y];
    let width = POSTER.x as f32 / POSTER.y as f32;
    let points = places.map(|place| (vec2(width, 1.0) * (place - vec2(0.5, 0.0))).extend(0.0));
    Ok(scene.add_shape(&Shape {
        points: &points,
        triangles: &[[0, 1, 2], [0, 2, 3]],
        normals: None,
        named: &[("st", NamedValues::Two(Values::Points(&places)))],
    })?)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The window shows its own background where nothing is, and the poster as it was drawn.
    #[test]
    fn the_poster_keeps_its_colors() {
        let size = WINDOW / 2;
        let (window, seen) = Host::open().unwrap().show(size, 16).unwrap();
        let (window, _) = window.as_chunks::<4>();
        // Below on the left, away from the dots, there is nothing.
        let (nothing, first) = (window[window.len() - size.x as usize + 8], window[8]);
        assert_eq!((nothing, seen[8].seen), (first, None));
        let is = |color: [u8; 3]| {
            move |pixel: &&[u8; 4]| (0..3).all(|i| pixel[i].abs_diff(color[i]) <= 1)
        };
        for (color, least) in [
            ([245, 235, 214], 10_000),
            ([255, 92, 51], 800),
            ([26, 31, 56], 500),
        ] {
            let count = window.iter().filter(is(color)).count();
            assert!(count > least, "{color:?}: {count}");
        }
    }
}
