//! Pictures, and a card to try them on. For the tests, and for the example that measures.

use std::path::PathBuf;
use std::sync::OnceLock;

use wgpu::util::DeviceExt;

/// One pixel: red, green, blue, alpha.
pub(crate) type Pixel = [f32; 4];

/// Where the script puts Intel's library. Without it the tests fail and say what to run.
pub(crate) fn intel() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join(crate::Still::FOLDER)
}

/// One real device, shared by all tests so they do not each open their own.
pub(crate) fn test_gpu() -> &'static Gpu {
    static GPU: OnceLock<Gpu> = OnceLock::new();
    GPU.get_or_init(Gpu::open)
}

pub(crate) struct Gpu {
    pub device: wgpu::Device,
    pub queue: wgpu::Queue,
    shader: wgpu::ShaderModule,
}

impl Gpu {
    pub fn open() -> Self {
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
        let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::HighPerformance,
            ..Default::default()
        }))
        .expect("these tests need a graphics card");
        // Not more than every device has, except that large pictures have to fit.
        let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
            label: Some("noise removal tests"),
            required_limits: wgpu::Limits {
                max_buffer_size: adapter.limits().max_buffer_size,
                max_storage_buffer_binding_size: adapter.limits().max_storage_buffer_binding_size,
                max_texture_dimension_2d: adapter.limits().max_texture_dimension_2d,
                ..Default::default()
            },
            ..Default::default()
        }))
        .expect("the graphics card refused a plain device");
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("paint pixels"),
            source: wgpu::ShaderSource::Wgsl(
                "
                @group(0) @binding(0) var<storage, read> pixels: array<vec4f>;
                @group(0) @binding(1) var<uniform> width: u32;

                @vertex
                fn corner(@builtin(vertex_index) index: u32) -> @builtin(position) vec4f {
                    return vec4f(f32(index & 1) * 4 - 1, f32(index >> 1) * 4 - 1, 0, 1);
                }

                @fragment
                fn pixel(@builtin(position) at: vec4f) -> @location(0) vec4f {
                    return pixels[u32(at.y) * width + u32(at.x)];
                }
                "
                .into(),
            ),
        });
        Self {
            device,
            queue,
            shader,
        }
    }

    /// Paints `picture` over all of `view`, the way a caller does it.
    pub fn paint(
        &self,
        picture: &Picture,
        encoder: &mut wgpu::CommandEncoder,
        view: &wgpu::TextureView,
        format: wgpu::TextureFormat,
    ) {
        self.load(picture, format).paint(encoder, view);
    }

    /// Everything that takes its time before `picture` can be painted.
    pub fn load(&self, picture: &Picture, format: wgpu::TextureFormat) -> Loaded {
        let device = &self.device;
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("paint pixels"),
            layout: None,
            vertex: wgpu::VertexState {
                module: &self.shader,
                entry_point: None,
                compilation_options: Default::default(),
                buffers: &[],
            },
            primitive: Default::default(),
            depth_stencil: None,
            multisample: Default::default(),
            fragment: Some(wgpu::FragmentState {
                module: &self.shader,
                entry_point: None,
                compilation_options: Default::default(),
                targets: &[Some(format.into())],
            }),
            multiview_mask: None,
            cache: None,
        });
        let buffer = |contents, usage| {
            device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("pixels"),
                contents,
                usage,
            })
        };
        let pixels = buffer(
            bytemuck::cast_slice(&picture.pixels),
            wgpu::BufferUsages::STORAGE,
        );
        let width = [picture.size[0], 0, 0, 0];
        let width = buffer(bytemuck::bytes_of(&width), wgpu::BufferUsages::UNIFORM);
        let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("pixels"),
            layout: &pipeline.get_bind_group_layout(0),
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: pixels.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: width.as_entire_binding(),
                },
            ],
        });
        Loaded { pipeline, group }
    }

    /// The pixels of a texture with four times 32 bits.
    pub fn read(&self, texture: &wgpu::Texture) -> Picture {
        assert_eq!(texture.format(), wgpu::TextureFormat::Rgba32Float);
        let size = [texture.width(), texture.height()];
        let packed = size_of::<Pixel>() * size[0] as usize;
        let row = packed.next_multiple_of(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT as usize);
        let buffer = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("read pixels"),
            size: row as u64 * u64::from(size[1]),
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let mut encoder = self.device.create_command_encoder(&Default::default());
        encoder.copy_texture_to_buffer(
            texture.as_image_copy(),
            wgpu::TexelCopyBufferInfo {
                buffer: &buffer,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(row as u32),
                    rows_per_image: None,
                },
            },
            texture.size(),
        );
        self.queue.submit([encoder.finish()]).unwrap();
        buffer.map_async(wgpu::MapMode::Read, .., |mapped| mapped.unwrap());
        self.device
            .poll(wgpu::PollType::wait_indefinitely())
            .unwrap();
        let bytes = buffer.get_mapped_range(..).unwrap();
        let rows = bytes.chunks_exact(row);
        let pixels = rows.flat_map(|row| bytemuck::pod_collect_to_vec::<_, Pixel>(&row[..packed]));
        Picture {
            size,
            pixels: pixels.collect(),
        }
    }
}

/// A picture that is ready to be painted.
pub(crate) struct Loaded {
    pipeline: wgpu::RenderPipeline,
    group: wgpu::BindGroup,
}

impl Loaded {
    pub fn paint(&self, encoder: &mut wgpu::CommandEncoder, view: &wgpu::TextureView) {
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("paint pixels"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                    store: wgpu::StoreOp::Store,
                },
            })],
            ..Default::default()
        });
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(0, &self.group, &[]);
        pass.draw(0..3, 0..1);
    }
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Picture {
    pub size: [u32; 2],
    /// Row by row from the top.
    pub pixels: Vec<Pixel>,
}

impl Picture {
    /// Asks `color` for each pixel, by its place from the left and from the top.
    pub fn new(size: [u32; 2], mut color: impl FnMut(u32, u32) -> Pixel) -> Self {
        let places = (0..size[1]).flat_map(|y| (0..size[0]).map(move |x| (x, y)));
        Self {
            size,
            pixels: places.map(|(x, y)| color(x, y)).collect(),
        }
    }

    pub fn flat(size: [u32; 2], color: Pixel) -> Self {
        Self::new(size, |_, _| color)
    }

    pub fn at(&self, x: u32, y: u32) -> Pixel {
        self.pixels[(y * self.size[0] + x) as usize]
    }

    /// The colors without alpha.
    pub fn light(&self) -> impl Iterator<Item = f32> {
        self.pixels.iter().flat_map(|&[r, g, b, _]| [r, g, b])
    }

    /// The mean of all colors.
    pub fn mean(&self) -> f64 {
        let sum: f64 = self.light().map(f64::from).sum();
        sum / (3 * self.pixels.len()) as f64
    }

    /// How far the colors are from those of `right`, as the root of the mean square.
    pub fn distance(&self, right: &Self) -> f64 {
        assert_eq!(self.size, right.size);
        let squares = self.light().zip(right.light());
        let sum: f64 = squares.map(|(a, b)| f64::from(a - b).powi(2)).sum();
        (sum / (3 * self.pixels.len()) as f64).sqrt()
    }
}

/// Numbers from 0 to 1 that look random and are the same each time.
pub(crate) struct Dice(u32);

impl Dice {
    pub fn new(seed: u32) -> Self {
        Self(seed)
    }

    pub fn roll(&mut self) -> f32 {
        // PCG by O'Neill, in the form that Jarzynski and Olano recommend for the card.
        self.0 = self.0.wrapping_mul(747_796_405).wrapping_add(2_891_336_453);
        let word = ((self.0 >> ((self.0 >> 28) + 4)) ^ self.0).wrapping_mul(277_803_737);
        ((word >> 22) ^ word) as f32 / 2f32.powi(32)
    }
}
