use std::collections::HashMap;

use crate::gpu::{Gpu, shader_module, storage_entries, uniform_entry};
use crate::picture::{FILM_SHADER, FIRST_HIT_SHADER, Place, SHARES_SHADER, serials_of};
use crate::{Layer, Picture, Seen};

/// Paints what a picture shows over textures of the caller.
#[derive(Debug)]
pub(super) struct Painter {
    paint: Brush,
    mask: Brush,
    depth: Brush,
    guide: Brush,
}

impl Painter {
    pub fn new(gpu: &Gpu) -> Self {
        let cover = include_str!("../shaders/cover.wgsl");
        let paint = &[cover, FILM_SHADER, include_str!("../shaders/paint.wgsl")];
        let mask = &[
            cover,
            FILM_SHADER,
            FIRST_HIT_SHADER,
            SHARES_SHADER,
            include_str!("../shaders/mask.wgsl"),
        ];
        let depth = &[
            cover,
            FIRST_HIT_SHADER,
            include_str!("../shaders/depth.wgsl"),
        ];
        let guide = &[cover, FILM_SHADER, include_str!("../shaders/guide.wgsl")];
        Self {
            paint: Brush::new(gpu, "paint", paint, 2),
            mask: Brush::new(gpu, "mask", mask, 3),
            depth: Brush::new(gpu, "depth", depth, 1),
            guide: Brush::new(gpu, "guide", guide, 2),
        }
    }

    /// Without a `layer`, the whole picture.
    pub fn paint(&mut self, gpu: &Gpu, picture: &Picture, layer: Option<Layer>, target: Target) {
        let number = match layer {
            None => 0,
            Some(Layer::Scene) => 1,
            Some(Layer::Artwork) => 2,
        };
        let content = [picture.film(), picture.artwork()];
        self.paint
            .cover(gpu, picture, &content, vec![("LAYER", number)], target);
    }

    pub fn depth(&mut self, gpu: &Gpu, picture: &Picture, target: Target) {
        let content = [picture.first_hits()];
        self.depth.cover(gpu, picture, &content, vec![], target);
    }

    pub fn guide(&mut self, gpu: &Gpu, picture: &Picture, place: Place, target: Target) {
        let [_, sums, ..] = picture.guide_buffers();
        let content = [picture.film(), sums];
        let constants = vec![
            ("ROWS", place.rows),
            ("ROW", place.row),
            ("IS_LAST", place.is_last.into()),
        ];
        self.guide.cover(gpu, picture, &content, constants, target);
    }

    pub fn mask(&mut self, gpu: &Gpu, picture: &Picture, things: &[Seen], target: Target) {
        let serials = serials_of(things);
        let bytes: &[u8] = bytemuck::cast_slice(&serials);
        let wanted = gpu.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("what to mask"),
            size: bytes.len() as u64,
            usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        gpu.write_within(target.encoder, &wanted, bytes);
        let content = [picture.first_hits(), picture.shares(), &wanted];
        let constants = vec![("IS_SMOOTH", picture.has_smooth_masks().into())];
        self.mask.cover(gpu, picture, &content, constants, target);
    }
}

/// A texture of the caller, and the list of commands in which it is painted.
pub(super) struct Target<'a> {
    pub encoder: &'a mut wgpu::CommandEncoder,
    pub view: &'a wgpu::TextureView,
    pub format: wgpu::TextureFormat,
}

/// The numbers that a shader leaves open, with their names.
type Constants = Vec<(&'static str, u32)>;

/// One way to cover a texture.
#[derive(Debug)]
struct Brush {
    /// Also the name of the step in the shader.
    label: &'static str,
    shader: wgpu::ShaderModule,
    layout: wgpu::BindGroupLayout,
    /// One for each format, and for all constants that were asked for so far.
    pipelines: HashMap<(wgpu::TextureFormat, Constants), wgpu::RenderPipeline>,
}

impl Brush {
    /// The shader sees the picture's size and receipt, and then `contents` buffers of its own.
    fn new(gpu: &Gpu, label: &'static str, shader: &[&str], contents: u32) -> Self {
        let mut entries = vec![uniform_entry(0)];
        entries.extend(storage_entries(1..2 + contents, true));
        for entry in &mut entries {
            entry.visibility = wgpu::ShaderStages::VERTEX_FRAGMENT;
        }
        let layout = wgpu::BindGroupLayoutDescriptor {
            label: Some(label),
            entries: &entries,
        };
        Self {
            label,
            shader: shader_module(&gpu.device, label, shader),
            layout: gpu.device.create_bind_group_layout(&layout),
            pipelines: HashMap::new(),
        }
    }

    fn cover(
        &mut self,
        gpu: &Gpu,
        picture: &Picture,
        content: &[&wgpu::Buffer],
        constants: Constants,
        target: Target,
    ) {
        let Target {
            encoder,
            view,
            format,
        } = target;
        // The caller will submit `encoder`, without knowing what else has to be there. When the
        // device is gone, nothing is painted anyway.
        let _ = gpu.hand_in();
        let buffers = [&[picture.size_on_card(), picture.receipt()], content].concat();
        let group = gpu.bind_group(self.label, &self.layout, &buffers);
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some(self.label),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Load,
                    store: wgpu::StoreOp::Store,
                },
            })],
            ..Default::default()
        });
        pass.set_pipeline(self.pipeline(gpu, format, constants));
        pass.set_bind_group(0, &group, &[]);
        pass.draw(0..3, 0..1);
    }

    fn pipeline(
        &mut self,
        gpu: &Gpu,
        format: wgpu::TextureFormat,
        constants: Constants,
    ) -> &wgpu::RenderPipeline {
        let Self {
            label,
            shader,
            layout,
            pipelines,
        } = self;
        let numbers = constants
            .iter()
            .map(|&(name, number)| (name, number.into()));
        let numbers: Vec<_> = numbers.collect();
        pipelines.entry((format, constants)).or_insert_with(|| {
            let layout = gpu
                .device
                .create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                    label: Some(label),
                    bind_group_layouts: &[Some(layout)],
                    immediate_size: 0,
                });
            gpu.device
                .create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                    label: Some(label),
                    layout: Some(&layout),
                    vertex: wgpu::VertexState {
                        module: shader,
                        entry_point: Some("cover"),
                        compilation_options: Default::default(),
                        buffers: &[],
                    },
                    fragment: Some(wgpu::FragmentState {
                        module: shader,
                        entry_point: Some(label),
                        compilation_options: wgpu::PipelineCompilationOptions {
                            constants: &numbers,
                            ..Default::default()
                        },
                        targets: &[Some(format.into())],
                    }),
                    primitive: Default::default(),
                    depth_stencil: None,
                    multisample: Default::default(),
                    multiview_mask: None,
                    cache: None,
                })
        })
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use glam::{DAffine3, UVec2, Vec2, Vec3, Vec4, dvec3, uvec2, vec3};

    use super::super::{Camera, Renderer};
    use crate::gpu::testing::test_gpu;
    use crate::{
        Guide, Guides, Layer, Light, LightForm, Material, Object, Picture, Projection, RaySearch,
        Role, Scene, Seen, Shape, Sky,
    };

    const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba32Float;

    fn open() -> (Renderer, Scene) {
        let gpu = test_gpu();
        let renderer = Renderer::new(&gpu.device, &gpu.queue, RaySearch::Software).unwrap();
        let scene = renderer.new_scene().unwrap();
        (renderer, scene)
    }

    /// Eight by four pixels.
    fn picture(renderer: &mut Renderer, scene: &mut Scene, samples: u32) -> Picture {
        let camera = Camera::centered(DAffine3::IDENTITY, Projection::Perspective, 1.0, 2.0);
        let mut picture = renderer.new_picture(uvec2(8, 4), camera).unwrap();
        renderer.finish(scene, &mut picture, samples).unwrap();
        picture
    }

    /// What a texture of this size holds after `paint` went over it.
    fn covered(
        size: UVec2,
        paint: impl FnOnce(&mut wgpu::CommandEncoder, &wgpu::TextureView),
    ) -> Vec<[f32; 4]> {
        read_target(size, FORMAT, paint)
    }

    fn read_target<T: bytemuck::Pod>(
        size: UVec2,
        format: wgpu::TextureFormat,
        paint: impl FnOnce(&mut wgpu::CommandEncoder, &wgpu::TextureView),
    ) -> Vec<T> {
        let gpu = test_gpu();
        let extent = wgpu::Extent3d {
            width: size.x,
            height: size.y,
            depth_or_array_layers: 1,
        };
        let texture = gpu.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("target"),
            size: extent,
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
            texture_binding_view_dimension: None,
        });
        let row = (std::mem::size_of::<T>() as u32 * size.x)
            .next_multiple_of(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT);
        let copy = gpu.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("copy"),
            size: u64::from(row * size.y),
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::COPY_SRC,
            mapped_at_creation: false,
        });
        let mut encoder = gpu.device.create_command_encoder(&Default::default());
        paint(&mut encoder, &texture.create_view(&Default::default()));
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
            extent,
        );
        gpu.queue.submit([encoder.finish()]);
        let content: Vec<T> = gpu.read(&copy).unwrap();
        let rows = content.chunks_exact(row as usize / std::mem::size_of::<T>());
        rows.flat_map(|row| &row[..size.x as usize])
            .copied()
            .collect()
    }

    #[test]
    fn neutral_views_follow_depth_and_never_paint_a_grid_over_foreground() {
        use crate::{Grid, Shading};
        let (mut renderer, mut scene) = open();
        let points = [
            vec3(0., -1., 0.5),
            vec3(1., -1., 0.5),
            vec3(1., 1., 0.5),
            vec3(0., 1., 0.5),
        ];
        let plane = Shape {
            points: &points,
            triangles: &[[0, 1, 2], [0, 2, 3]],
            normals: None,
            named: &[],
        };
        let object = Object {
            shape: scene.add_shape(&plane).unwrap(),
            material: scene.add_material(Material::matte(Vec3::X)).unwrap(),
            to_world: DAffine3::IDENTITY,
        };
        scene.add_object(object).unwrap();
        let camera = Camera::centered(
            DAffine3::from_translation(2. * glam::DVec3::Z),
            Projection::Parallel,
            1.,
            1.,
        );
        let size = uvec2(64, 64);
        let mut picture = renderer.new_picture(size, camera).unwrap();
        renderer.finish(&mut scene, &mut picture, 1).unwrap();
        let edition = picture.edition();
        let view = renderer.inspection_view().unwrap();
        let read = |mode, grid| {
            read_target::<[u8; 4]>(size, wgpu::TextureFormat::Rgba8Unorm, |encoder, target| {
                let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                    color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                        view: target,
                        depth_slice: None,
                        resolve_target: None,
                        ops: wgpu::Operations::default(),
                    })],
                    ..Default::default()
                });
                view.paint(&picture, size, 1., mode, grid, &mut pass);
            })
        };
        let front = 32 * 64 + 48;
        let behind = 32 * 64 + 16;
        let solid = read(Shading::Solid, None);
        let [r, g, b, a] = solid[front];
        assert_eq!([r, g, b, a], [r, r, r, 255]);
        assert!(r > 135 && solid[behind][0] < 50);
        let wire = read(Shading::Wireframe, None);
        assert!(wire[front][0] < r && wire[front][0] > wire[behind][0]);
        let grid = Some(Grid {
            axes: [Vec3::X, Vec3::Y],
            spacing: 0.5,
        });
        let lines = read(Shading::Rendered, grid);
        assert_eq!(lines[front], [0; 4]);
        assert!(lines[behind][3] > 75);
        let both = read(Shading::Solid, grid);
        assert_eq!(both[front], solid[front]);
        assert_ne!(both[behind], solid[behind]);
        assert_eq!((picture.edition(), picture.samples()), (edition, 1));
    }

    const SKY: Vec3 = vec3(0.25, 0.5, 100.0);

    #[test]
    fn paint_covers_targets_of_every_size() {
        let (mut renderer, mut scene) = open();
        scene.set_sky(Sky::even(SKY)).unwrap();
        let picture = picture(&mut renderer, &mut scene, 3);
        for size in [uvec2(8, 4), uvec2(16, 8), uvec2(37, 5), uvec2(1, 1)] {
            let pixels = covered(size, |encoder, target| {
                renderer.paint(&picture, encoder, target, FORMAT)
            });
            assert_eq!(pixels.len(), size.element_product() as usize);
            for pixel in pixels {
                let off = Vec3::from_slice(&pixel) - SKY;
                assert!(
                    off.abs().max_element() < 1e-4 && pixel[3] == 1.0,
                    "{pixel:?}"
                );
            }
        }
    }

    /// Twice as large, each pixel is a mixture of the closest four: of their light, and of how
    /// much of them is covered.
    #[test]
    fn paint_is_see_through_where_nothing_is() {
        let (mut renderer, mut scene) = open();
        let sky = Sky {
            light: SKY,
            backdrop: None,
        };
        scene.set_sky(sky).unwrap();
        // Covers the right half of the picture, and more, because pixels also see a little of what
        // is around them.
        let points = [
            vec3(0.0, -2.0, -1.0),
            vec3(2.0, -2.0, -1.0),
            vec3(2.0, 2.0, -1.0),
            vec3(0.0, 2.0, -1.0),
        ];
        let shape = Shape {
            points: &points,
            triangles: &[[0, 1, 2], [0, 2, 3]],
            normals: None,
            named: &[],
        };
        let object = Object {
            shape: scene.add_shape(&shape).unwrap(),
            material: scene.add_material(Material::matte(Vec3::ONE)).unwrap(),
            to_world: DAffine3::IDENTITY,
        };
        scene.add_object(object).unwrap();
        let picture = picture(&mut renderer, &mut scene, 64);
        let colors = picture.read_color().unwrap();
        let alphas = picture.read_alpha().unwrap();
        let read: Vec<Vec4> = (colors.iter().zip(&alphas))
            .map(|(color, alpha)| color.extend(*alpha))
            .collect();
        assert_eq!((alphas[0], alphas[7]), (0.0, 1.0));
        let at = |x: f32, y: f32| {
            let column = |x: f32| x.clamp(0.0, 7.0) as usize;
            read[y.clamp(0.0, 3.0) as usize * 8 + column(x)]
        };
        for scale in [1, 2] {
            let size = scale * picture.size();
            let painted = covered(size, |encoder, target| {
                renderer.paint(&picture, encoder, target, FORMAT)
            });
            for (i, painted) in painted.into_iter().enumerate() {
                let pixel = uvec2(i as u32 % size.x, i as u32 / size.x).as_vec2() + 0.5;
                let place = pixel / scale as f32 - 0.5;
                let (first, part) = (place.floor(), place - place.floor());
                let row = |y: f32| at(first.x, y).lerp(at(first.x + 1.0, y), part.x);
                let right = row(first.y).lerp(row(first.y + 1.0), part.y);
                let off = (Vec4::from(painted) - right).abs().max_element();
                assert!(off < 1e-4, "{scale}, pixel {i}: {painted:?}, not {right}");
            }
        }
    }

    /// Larger targets show the same pixels.
    #[test]
    fn depths_can_be_painted() {
        let (mut renderer, mut scene) = open();
        // Leans back, and covers the right half of the picture.
        let points = [
            vec3(0.0, -9.0, -1.0),
            vec3(9.0, -9.0, -1.0),
            vec3(9.0, 9.0, -4.0),
            vec3(0.0, 9.0, -4.0),
        ];
        let shape = Shape {
            points: &points,
            triangles: &[[0, 1, 2], [0, 2, 3]],
            normals: None,
            named: &[],
        };
        let object = Object {
            shape: scene.add_shape(&shape).unwrap(),
            material: scene.add_material(Material::matte(Vec3::ONE)).unwrap(),
            to_world: DAffine3::IDENTITY,
        };
        scene.add_object(object).unwrap();
        let picture = picture(&mut renderer, &mut scene, 1);
        for scale in [1, 2] {
            let size = scale * picture.size();
            let painted = covered(size, |encoder, target| {
                renderer.paint_depth(&picture, encoder, target, FORMAT)
            });
            for (i, painted) in painted.into_iter().enumerate() {
                let pixel = uvec2(i as u32 % size.x, i as u32 / size.x) / scale;
                let up = 0.375 - 0.25 * pixel.y as f32;
                let right = match pixel.x {
                    ..4 => f32::MAX,
                    _ => 2.5 / (1.0 - up / 6.0),
                };
                let is_right = painted.map(|depth| (depth - right).abs() <= 1e-6 * right);
                assert_eq!(is_right, [true; 4], "{pixel}: {painted:?}, not {right}");
            }
        }
    }

    /// Each layer is what can be read back, and both together are the whole picture. Pictures
    /// that keep none are painted as ever.
    #[test]
    fn layers_can_be_painted() {
        let (mut renderer, mut scene) = open();
        // A drawing covers the right half of the picture, and half of what is there.
        let points = [
            vec3(0.0, -1.0, -1.0),
            vec3(1.0, -1.0, -1.0),
            vec3(1.0, 1.0, -1.0),
            vec3(0.0, 1.0, -1.0),
        ];
        let shape = Shape {
            points: &points,
            triangles: &[[0, 1, 2], [0, 2, 3]],
            normals: None,
            named: &[],
        };
        let mut material = Material::unlit(vec3(0.7, 0.1, 30.0));
        material.settings.geometry_opacity = 0.5;
        let object = Object {
            shape: scene.add_shape(&shape).unwrap(),
            material: scene.add_material(material).unwrap(),
            to_world: DAffine3::IDENTITY,
        };
        let drawing = scene.add_object(object).unwrap();
        let role = Role {
            layer: Layer::Artwork,
            ..Default::default()
        };
        scene.set_role(drawing, role).unwrap();
        scene.set_sky(Sky::even(SKY)).unwrap();
        let mut picture = picture(&mut renderer, &mut scene, 1);
        picture.keep_layers(true).unwrap();
        renderer.finish(&mut scene, &mut picture, 16).unwrap();
        let size = picture.size();
        let whole = covered(size, |encoder, target| {
            renderer.paint(&picture, encoder, target, FORMAT)
        });
        let [ours, drawn] = [Layer::Scene, Layer::Artwork].map(|layer| {
            let painted = covered(size, |encoder, target| {
                renderer.paint_layer(&picture, layer, encoder, target, FORMAT)
            });
            let painted: Vec<Vec4> = painted.into_iter().map(Vec4::from).collect();
            assert_eq!(painted, picture.read_layer(layer).unwrap());
            painted
        });
        assert!(drawn[7].w > 0.0 && ours[7].w > 0.0 && drawn[0] == Vec4::ZERO);
        for ((whole, ours), drawn) in whole.into_iter().zip(ours).zip(drawn) {
            assert_eq!(Vec4::from(whole), ours + drawn);
        }
    }

    #[test]
    #[should_panic(expected = "does not keep layers")]
    fn a_picture_without_layers_has_none_to_paint() {
        let (mut renderer, mut scene) = open();
        let picture = picture(&mut renderer, &mut scene, 1);
        covered(picture.size(), |encoder, target| {
            renderer.paint_layer(&picture, Layer::Scene, encoder, target, FORMAT)
        });
    }

    /// The picture is cut into two slices, and the first one is not enough.
    #[test]
    fn nothing_is_painted_before_all_is_drawn() {
        let (mut renderer, mut scene) = open();
        scene.set_sky(Sky::even(SKY)).unwrap();
        let before = picture(&mut renderer, &mut scene, 1);
        scene.set_sky(Sky::even(Vec3::ONE)).unwrap();
        let mut picture = renderer
            .new_picture(uvec2(64, 32), *before.camera())
            .unwrap();
        for right in [SKY, SKY, Vec3::ONE] {
            let pixels = covered(uvec2(16, 8), |encoder, target| {
                renderer.paint(&before, encoder, target, FORMAT);
                renderer.paint(&picture, encoder, target, FORMAT);
            });
            for pixel in pixels {
                let off = Vec3::from_slice(&pixel) - right;
                assert!(off.abs().max_element() < 1e-4, "{pixel:?}");
            }
            renderer
                .advance(&mut scene, &mut picture, Duration::ZERO)
                .unwrap();
            let everything = wgpu::PollType::wait_indefinitely();
            renderer.gpu.device.poll(everything).unwrap();
        }
    }

    /// A texture gets the same numbers that can be read back.
    #[test]
    fn every_guide_can_be_painted() {
        let (mut renderer, mut scene) = open();
        scene.set_sky(Sky::even(SKY)).unwrap();
        // It covers the right half of the picture, and reflects a part of the light.
        let points = [
            vec3(0.0, -1.0, -1.0),
            vec3(1.0, -1.0, -1.0),
            vec3(1.0, 1.0, -1.0),
            vec3(0.0, 1.0, -1.0),
        ];
        let shape = Shape {
            points: &points,
            triangles: &[[0, 1, 2], [0, 2, 3]],
            normals: None,
            named: &[],
        };
        let object = Object {
            shape: scene.add_shape(&shape).unwrap(),
            material: scene.add_material(Material::default()).unwrap(),
            to_world: DAffine3::IDENTITY,
        };
        scene.add_object(object).unwrap();
        let mut picture = picture(&mut renderer, &mut scene, 1);
        let guides = [
            (Guide::SurfaceColor, 1.0),
            (Guide::Normal, 1.0),
            (Guide::MirrorColor, 1.0),
            (Guide::Motion, 1.0),
            // Single numbers are in all four channels.
            (Guide::Roughness, 0.0),
            (Guide::Depth, 0.0),
        ];
        for (kept, count) in [(Guides::Still, 2), (Guides::Moving, 6)] {
            picture.set_guides(kept).unwrap();
            let mut camera = *picture.camera();
            // Two of them, so that there is motion.
            for x in [0.0, 0.25] {
                camera.to_world.translation.x = x;
                picture.set_camera(camera);
                renderer.finish(&mut scene, &mut picture, 3).unwrap();
            }
            for (guide, alpha) in &guides[..count] {
                let read = picture.read_guide(*guide).unwrap();
                assert!(read.iter().any(|value| *value != read[0]), "{guide:?}");
                let painted = covered(picture.size(), |encoder, target| {
                    renderer.paint_guide(&picture, *guide, encoder, target, FORMAT)
                });
                for (painted, read) in painted.into_iter().zip(read) {
                    let right = read.extend(if *alpha == 0.0 { read.x } else { *alpha });
                    let off = (Vec4::from(painted) - right).abs();
                    let allowed = 1e-6 * right.abs().max(Vec4::splat(1e-3));
                    assert!(
                        off.cmple(allowed).all(),
                        "{guide:?}: {painted:?}, not {right}"
                    );
                }
            }
        }
    }

    /// A pixel is empty when all its samples went wrong.
    #[test]
    fn guides_without_samples_are_empty() {
        let (mut renderer, mut scene) = open();
        // Brighter than a picture can hold.
        scene.set_sky(Sky::even(Vec3::splat(3e38))).unwrap();
        let mut picture = picture(&mut renderer, &mut scene, 1);
        picture.set_guides(Guides::Moving).unwrap();
        renderer.finish(&mut scene, &mut picture, 1).unwrap();
        // Of this picture and the one before.
        assert_eq!(picture.broken_samples(), 2 * 32);
        for guide in [Guide::SurfaceColor, Guide::Depth] {
            let painted = covered(picture.size(), |encoder, target| {
                renderer.paint_guide(&picture, guide, encoder, target, FORMAT)
            });
            assert_eq!(painted, [[0.0; 4]; 32]);
        }
    }

    /// Two walls, a lamp and the sky side by side, and masks for each, for some and for none.
    #[test]
    fn a_mask_shows_what_was_asked_for_only() {
        let (mut renderer, mut scene) = open();
        // As wide as two pixels, and higher than the picture.
        let points = [
            vec3(0.0, -1.0, -1.0),
            vec3(0.5, -1.0, -1.0),
            vec3(0.5, 1.0, -1.0),
            vec3(0.0, 1.0, -1.0),
        ];
        let shape = Shape {
            points: &points,
            triangles: &[[0, 1, 2], [0, 2, 3]],
            normals: None,
            named: &[],
        };
        let shape = scene.add_shape(&shape).unwrap();
        let material = scene.add_material(Material::matte(Vec3::ONE)).unwrap();
        let [left, middle] = [-1.0, -0.5].map(|x| {
            let object = Object {
                shape,
                material,
                to_world: DAffine3::from_translation(dvec3(x, 0.0, 0.0)),
            };
            scene.add_object(object).unwrap()
        });
        let lamp = Light {
            form: LightForm::Rectangle {
                center: dvec3(0.25, 0.0, -1.0),
                right: 0.5 * Vec3::NEG_X,
                up: 2.0 * Vec3::Y,
            },
            radiance: Vec3::ONE,
            beam: None,
            seen_by_camera: true,
        };
        let lamp = scene.add_light(lamp).unwrap();
        let ordinary = picture(&mut renderer, &mut scene, 1);
        let mut smooth = picture(&mut renderer, &mut scene, 1);
        smooth.keep_masks(true).unwrap();
        // So that no pixel shows two of them.
        smooth.set_place_in_pixel(Some(Vec2::ZERO));
        renderer.finish(&mut scene, &mut smooth, 16).unwrap();
        assert!(smooth.has_smooth_masks());
        // An object that is gone does not come back with the next one in its place.
        scene.remove_object(left).unwrap();
        let other = scene.add_object(*scene.object(middle).unwrap()).unwrap();
        let [left, middle, other] = [left, middle, other].map(Seen::Object);
        let lamp = Seen::Light(lamp);
        let masks: [(&[_], _); 7] = [
            (&[left], [true, false, false, false]),
            (&[middle], [false, true, false, false]),
            (&[lamp], [false, false, true, false]),
            (&[lamp, left], [true, false, true, false]),
            (&[middle, lamp, left], [true, true, true, false]),
            (&[other], [false; 4]),
            (&[], [false; 4]),
        ];
        for (picture, scale) in [(&ordinary, 2), (&smooth, 1)] {
            for (things, places) in masks {
                let pixels = covered(scale * uvec2(8, 4), |encoder, target| {
                    renderer.paint_mask(picture, things, encoder, target, FORMAT)
                });
                for (i, pixel) in pixels.into_iter().enumerate() {
                    let is_there = places[(i as u32 % (8 * scale) / (2 * scale)) as usize];
                    assert_eq!(pixel, [f32::from(is_there); 4], "{things:?}, pixel {i}");
                }
            }
        }
    }

    /// So much light that nobody can count with it. Then the mask is about the middle of the pixel.
    #[test]
    fn a_mask_also_shows_what_went_wrong() {
        let (mut renderer, mut scene) = open();
        scene.set_sky(Sky::even(Vec3::splat(3e38))).unwrap();
        let points = [
            vec3(-0.5, -1.0, -1.0),
            vec3(0.5, -1.0, -1.0),
            vec3(0.5, 1.0, -1.0),
            vec3(-0.5, 1.0, -1.0),
        ];
        let shape = Shape {
            points: &points,
            triangles: &[[0, 1, 2], [0, 2, 3]],
            normals: None,
            named: &[],
        };
        let object = Object {
            shape: scene.add_shape(&shape).unwrap(),
            material: scene.add_material(Material::matte(Vec3::ONE)).unwrap(),
            to_world: DAffine3::IDENTITY,
        };
        let card = [Seen::Object(scene.add_object(object).unwrap())];
        let mut picture = picture(&mut renderer, &mut scene, 1);
        picture.keep_masks(true).unwrap();
        renderer.finish(&mut scene, &mut picture, 17).unwrap();
        assert_eq!(picture.broken_samples(), 17 * 32);
        assert!(picture.has_smooth_masks());
        let painted = covered(picture.size(), |encoder, target| {
            renderer.paint_mask(&picture, &card, encoder, target, FORMAT)
        });
        let read = picture.read_mask(&card).unwrap();
        for (i, (painted, read)) in painted.into_iter().zip(read).enumerate() {
            let is_there = (2..6).contains(&(i % 8));
            assert_eq!([painted[0], read], [f32::from(is_there); 2], "pixel {i}");
        }
    }

    /// The sky is too bright to count with, but not what is in front of it. Pixels that show nothing
    /// but sky have no light at all, and take nothing away from their neighbors.
    #[test]
    fn what_went_wrong_does_not_darken_its_neighbors() {
        let (mut renderer, mut scene) = open();
        scene.set_sky(Sky::even(Vec3::splat(3e38))).unwrap();
        let points = [
            vec3(-9.0, -9.0, -1.0),
            vec3(0.0, -9.0, -1.0),
            vec3(0.0, 9.0, -1.0),
            vec3(-9.0, 9.0, -1.0),
        ];
        let shape = Shape {
            points: &points,
            triangles: &[[0, 1, 2], [0, 2, 3]],
            normals: None,
            named: &[],
        };
        let color = vec3(0.25, 0.5, 1.0);
        let object = Object {
            shape: scene.add_shape(&shape).unwrap(),
            material: scene.add_material(Material::unlit(color)).unwrap(),
            to_world: DAffine3::IDENTITY,
        };
        scene.add_object(object).unwrap();
        let picture = picture(&mut renderer, &mut scene, 4);
        assert!(picture.broken_samples() > 0);
        let size = uvec2(80, 40);
        let painted = covered(size, |encoder, target| {
            renderer.paint(&picture, encoder, target, FORMAT)
        });
        let (nothing, card): (Vec<_>, Vec<_>) = painted.into_iter().partition(|p| *p == [0.0; 4]);
        assert!(nothing.len() > 1000 && card.len() > 1600, "{}", card.len());
        for pixel in card {
            let off = Vec4::from(pixel) - color.extend(1.0);
            assert!(off.abs().max_element() < 1e-6, "{pixel:?}");
        }
    }

    /// A white card is its own mask, on targets of every size.
    #[test]
    fn smooth_masks_are_blended_like_the_picture() {
        let (mut renderer, mut scene) = open();
        let points = [
            vec3(0.0, -0.4, -1.0),
            vec3(0.7, 0.0, -1.0),
            vec3(0.0, 0.4, -1.0),
            vec3(-0.6, 0.1, -1.0),
        ];
        let shape = Shape {
            points: &points,
            triangles: &[[0, 1, 2], [0, 2, 3]],
            normals: None,
            named: &[],
        };
        let object = Object {
            shape: scene.add_shape(&shape).unwrap(),
            material: scene.add_material(Material::unlit(Vec3::ONE)).unwrap(),
            to_world: DAffine3::IDENTITY,
        };
        let card = Seen::Object(scene.add_object(object).unwrap());
        // Other things that are wanted as well make no difference.
        let others = [0; 5].map(|_| {
            let other = scene.add_object(object).unwrap();
            scene.remove_object(other).unwrap();
            Seen::Object(other)
        });
        let mut picture = picture(&mut renderer, &mut scene, 1);
        picture.keep_masks(true).unwrap();
        // It starts over, so all of its samples count for the mask.
        picture.set_bounces(0);
        renderer.finish(&mut scene, &mut picture, 32).unwrap();
        for size in [uvec2(8, 4), uvec2(16, 8), uvec2(37, 5)] {
            let whole = covered(size, |encoder, target| {
                renderer.paint(&picture, encoder, target, FORMAT)
            });
            let wanted: Vec<Seen> = others.into_iter().chain([card]).collect();
            let mask = covered(size, |encoder, target| {
                renderer.paint_mask(&picture, &wanted, encoder, target, FORMAT)
            });
            assert!(mask.iter().any(|mask| mask[0] > 0.1 && mask[0] < 0.9));
            for (mask, whole) in mask.iter().zip(whole) {
                let off = (Vec4::from(*mask) - Vec4::splat(whole[0])).abs();
                assert!(off.max_element() < 1e-6, "{mask:?}, not {}", whole[0]);
            }
            if size == picture.size() {
                let read = picture.read_mask(&wanted).unwrap();
                assert!(mask.iter().zip(read).all(|(mask, read)| mask[0] == read));
            }
        }
    }
}
