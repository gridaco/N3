use std::time::Duration;

use glam::UVec2;

use crate::gpu::Gpu;
use crate::picture::{FULL_LOAD, Slice, Starts};
use crate::scene::{Bound, Common, Demands};
use crate::trace::Search;
use crate::{Camera, Error, Guide, Layer, LivePicture, Picture, RaySearch, Scene, Seen, filter};

mod inspection;
pub use inspection::{Grid, Inspection, InspectionStyle, InspectionView, PointMap, Shading};
mod later;
mod painter;
mod sampling;
mod steps;
mod waiting;

use painter::{Painter, Target};
use steps::{Layouts, SOURCES, Skills, Steps};
use waiting::{Room, Visits, Waiting, count_layout, guide_layout, path_layout, sort_layout};

/// Draws scenes with the graphics device its caller opened. One for each device is enough
/// for any number of scenes and pictures.
///
/// The device must offer what [`crate::Needs`] lists.
#[derive(Debug)]
pub struct Renderer {
    gpu: Gpu,
    search: Search,
    scenes: Common,
    path_layout: wgpu::BindGroupLayout,
    count_layout: wgpu::BindGroupLayout,
    guide_layout: wgpu::BindGroupLayout,
    sort_layout: wgpu::BindGroupLayout,
    steps: Steps,
    filter: wgpu::Buffer,
    waiting: Waiting,
    painter: Painter,
    inspection: Option<std::sync::Arc<inspection::Programs>>,
}

impl Renderer {
    pub fn new(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        search: RaySearch,
    ) -> Result<Self, Error> {
        let gpu = Gpu::new(device, queue);
        gpu.checked("the renderer", || {
            let search = Search::new(&gpu, search);
            let scenes = Common::new(&gpu)?;
            let path_layout = path_layout(&gpu);
            let count_layout = count_layout(&gpu);
            let guide_layout = guide_layout(&gpu);
            let sort_layout = sort_layout(&gpu);
            let layouts = Layouts {
                paths: &path_layout,
                scene: &scenes.layout,
                count: &count_layout,
                guides: &guide_layout,
                sort: &sort_layout,
            };
            let table = filter::table();
            let filter = gpu.device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("pixel filter"),
                size: size_of_val(table.as_slice()) as u64,
                usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
            gpu.write(&filter, 0, bytemuck::cast_slice(&table));
            let least = Room {
                paths: 1,
                rows: 1,
                insides: false,
                starts: false,
                skin: false,
            };
            Ok(Self {
                steps: Steps::new(&gpu, &search, &layouts, SOURCES),
                waiting: Waiting::new(&gpu, &count_layout, least),
                painter: Painter::new(&gpu),
                inspection: None,
                gpu: gpu.clone(),
                search,
                scenes,
                path_layout,
                count_layout,
                guide_layout,
                sort_layout,
                filter,
            })
        })?
    }

    /// An empty scene for this renderer. Others refuse it, also those on the same device.
    pub fn new_scene(&self) -> Result<Scene, Error> {
        self.gpu.checked("the scene", || {
            Scene::new(&self.gpu, &self.search, &self.scenes)
        })
    }

    /// A picture for this renderer. Nothing is drawn yet. Others refuse it, also those on the same
    /// device.
    pub fn new_picture(&self, size: UVec2, camera: Camera) -> Result<Picture, Error> {
        Picture::new(&self.gpu, size, camera)
    }

    /// Like [`Self::new_picture`], for a window.
    pub fn new_live_picture(&self, size: UVec2, camera: Camera) -> Result<LivePicture, Error> {
        LivePicture::new(self, size, camera)
    }

    /// Gives the graphics card work on the picture for about `budget`, and returns without
    /// waiting for it. What is left from earlier calls counts, so a card that cannot keep
    /// up gets less. Meant to be called once per frame, for as long as the picture should
    /// get better: until it has enough [samples](Picture::samples), and is not
    /// [provisional](Picture::is_provisional) any more.
    pub fn advance(
        &mut self,
        scene: &mut Scene,
        picture: &mut Picture,
        budget: Duration,
    ) -> Result<(), Error> {
        self.poll(wgpu::PollType::Poll)?;
        self.submit(scene, picture, budget, u32::MAX, false)
    }

    /// Draws until every pixel has `samples`, and waits for it.
    pub fn finish(
        &mut self,
        scene: &mut Scene,
        picture: &mut Picture,
        samples: u32,
    ) -> Result<(), Error> {
        loop {
            self.submit(scene, picture, FULL_LOAD, samples, true)?;
            let Some(oldest) = picture.oldest_slice() else {
                return Ok(());
            };
            self.poll(wgpu::PollType::Wait {
                submission_index: Some(oldest),
                timeout: None,
            })?;
        }
    }

    /// Like [`Self::finish`], but the picture keeps the samples that it has, whatever happened to
    /// the scene since then, and gets so many more of how it looks now, through a camera that may
    /// have moved as well. So it shows the mean of several moments. What moves is blurred, as on a
    /// film while the shutter is open.
    ///
    /// The mean of its [guides](Picture::set_guides) is about all moments as well, but
    /// [`Guide::Motion`] makes no sense then. The [first hits](Picture::read_first_hits) are those
    /// of the first moment. Nothing in a [provisional](Picture::is_provisional) picture is worth
    /// keeping, so that one starts over.
    ///
    /// When the card has lost something, all moments are gone, and the error says so.
    pub fn expose(
        &mut self,
        scene: &mut Scene,
        picture: &mut Picture,
        camera: Camera,
        samples: u32,
    ) -> Result<(), Error> {
        let losses = self.gpu.losses();
        picture.go_on_with(camera);
        let samples = picture.samples().saturating_add(samples);
        self.finish(scene, picture, samples)?;
        picture.has_gone_on();
        if self.gpu.losses() != losses {
            // Part of it was drawn before the rest of the scene came. Other pictures start over by
            // themselves then, but this one would have fewer moments than anybody knows.
            start_over(scene, picture);
            return Err(Error::LostWork);
        }
        Ok(())
    }

    /// Paints the picture so far over all of `target`, as a step in the caller's own list
    /// of commands. `format` is the one `target` was made with. As long as some pixels wait
    /// for their first sample, `target` keeps what it shows.
    ///
    /// The colors are linear light without any film look, so a format with 16 or 32 bits
    /// for each fits best. They are premultiplied with the alpha channel, which says
    /// [how much of a pixel is covered](Picture::read_alpha).
    pub fn paint(
        &mut self,
        picture: &Picture,
        encoder: &mut wgpu::CommandEncoder,
        target: &wgpu::TextureView,
        format: wgpu::TextureFormat,
    ) {
        let target = Target {
            encoder,
            view: target,
            format,
        };
        self.painter.paint(&self.gpu, picture, None, target);
    }

    /// Like [`Self::paint`], but paints only one of the picture's layers. What both paint, added
    /// up, is what `paint` paints, colors and alpha.
    ///
    /// So a host can change the light of the scene, for example to make it fit on a screen, and lay
    /// its artwork over it as it was drawn. This is right wherever the artwork is, however much of
    /// it is there, and whatever is behind it:
    ///
    /// ```text
    /// share = if scene.a > 0.0 { scene.a } else { artwork.a }
    /// share * film_look(scene.rgb / max(share, 1e-6)) + artwork.rgb
    ///     + (1.0 - scene.a - artwork.a) * background
    /// ```
    ///
    /// Artwork with a varnish also reflects the scene. That light belongs to the scene, although the
    /// scene covers nothing where only artwork is, so there the share is that of the artwork.
    ///
    /// # Panics
    ///
    /// If the picture does not [keep layers](Picture::keep_layers).
    pub fn paint_layer(
        &mut self,
        picture: &Picture,
        layer: Layer,
        encoder: &mut wgpu::CommandEncoder,
        target: &wgpu::TextureView,
        format: wgpu::TextureFormat,
    ) {
        picture.expect_layers();
        let target = Target {
            encoder,
            view: target,
            format,
        };
        self.painter.paint(&self.gpu, picture, Some(layer), target);
    }

    /// Like [`Self::paint`], but paints how much of each pixel `things` cover, in all channels.
    /// Pictures with [smooth masks](Picture::has_smooth_masks) know that exactly, and
    /// [`Picture::read_mask`] says what counts. For others it is one where the middle of a pixel
    /// shows one of them, and zero everywhere else, without blending any pixels.
    pub fn paint_mask(
        &mut self,
        picture: &Picture,
        things: &[Seen],
        encoder: &mut wgpu::CommandEncoder,
        target: &wgpu::TextureView,
        format: wgpu::TextureFormat,
    ) {
        let target = Target {
            encoder,
            view: target,
            format,
        };
        self.painter.mask(&self.gpu, picture, things, target);
    }

    /// Like [`Self::paint`], but paints how far away the middle of each pixel is, in all channels.
    /// See [`FirstHit::depth`](crate::FirstHit::depth). Pixels are not blended.
    pub fn paint_depth(
        &mut self,
        picture: &Picture,
        encoder: &mut wgpu::CommandEncoder,
        target: &wgpu::TextureView,
        format: wgpu::TextureFormat,
    ) {
        let target = Target {
            encoder,
            view: target,
            format,
        };
        self.painter.depth(&self.gpu, picture, target);
    }

    /// Like [`Self::paint`], but paints one of the picture's guides. Where that is a single
    /// number, all channels have it. Pixels are not blended, so `target` should have the size
    /// of the picture.
    ///
    /// # Panics
    ///
    /// If the picture does not [keep](Picture::set_guides) this one.
    pub fn paint_guide(
        &mut self,
        picture: &Picture,
        guide: Guide,
        encoder: &mut wgpu::CommandEncoder,
        target: &wgpu::TextureView,
        format: wgpu::TextureFormat,
    ) {
        let place = picture.place_of(guide);
        let target = Target {
            encoder,
            view: target,
            format,
        };
        self.painter.guide(&self.gpu, picture, place, target);
    }

    /// Finds out what the card has done for the picture since the last time.
    pub(crate) fn collect(
        &mut self,
        scene: &mut Scene,
        picture: &mut Picture,
    ) -> Result<(), Error> {
        self.poll(wgpu::PollType::Poll)?;
        let collected = picture.collect();
        if collected.is_err() {
            start_over(scene, picture);
        }
        collected
    }

    /// Whether a [provisional](Picture::is_provisional) picture would not be one any more if it
    /// went on now.
    pub(crate) fn can_do_better(
        &mut self,
        scene: &mut Scene,
        picture: &Picture,
    ) -> Result<bool, Error> {
        if !picture.is_provisional() {
            return Ok(false);
        }
        let demands = demands_of(scene, picture);
        let ready = self.steps.prepare(demands, false)?;
        Ok(demands.and(ready) == demands)
    }

    fn poll(&self, how: wgpu::PollType) -> Result<(), Error> {
        self.gpu
            .device
            .poll(how)
            .map(drop)
            .map_err(|error| Error::Device(error.to_string()))
    }

    pub(crate) fn submit(
        &mut self,
        scene: &mut Scene,
        picture: &mut Picture,
        budget: Duration,
        samples: u32,
        wait: bool,
    ) -> Result<(), Error> {
        let done = self.try_to_submit(scene, picture, budget, samples, wait);
        if done.is_err() {
            start_over(scene, picture);
        }
        done
    }

    fn try_to_submit(
        &mut self,
        scene: &mut Scene,
        picture: &mut Picture,
        budget: Duration,
        samples: u32,
        wait: bool,
    ) -> Result<(), Error> {
        if !(scene.is_from(&self.gpu) && picture.is_from(&self.gpu)) {
            return Err(Error::OtherRenderer);
        }
        picture.collect()?;
        picture.camera().check()?;
        let mut demands = demands_of(scene, picture);
        let mut ready = self.steps.prepare(demands, wait)?;
        let is_provisional = demands.and(ready) != demands;
        // When everything is ready, the picture starts over.
        picture.set_provisional(is_provisional);
        if is_provisional && demands != scene.demands() {
            // Until then, this one leaves out nothing. So the scene looks the same to all of its
            // pictures, and the others go on as if there was nothing to wait for.
            demands = scene.demands();
            ready = self.steps.prepare(demands, false)?;
        }
        let usable = demands.and(ready);
        let bound = scene.bind(picture.eye(), ready)?;
        let room = self.waiting.room.or(Room {
            paths: picture.most_paths(),
            rows: picture.rows_of_notes(),
            insides: !bound.insides.is_empty(),
            skin: bound.skin,
            starts: bound.touch,
        });
        if room != self.waiting.room {
            self.waiting = self.gpu.checked("the waiting paths", || {
                Waiting::new(&self.gpu, &self.count_layout, room)
            })?;
        }
        let version = scene.version();
        picture.find_left_out(scene)?;
        let picture_bound = self.bind_picture(picture);
        while let Some(slice) = picture.next_slice(version, budget, samples) {
            let mut encoder = self.gpu.device.create_command_encoder(&Default::default());
            picture.begin(&slice, &bound, &mut encoder)?;
            scene.record_changes(&mut encoder);
            let sorts = self.bind_sorting(picture);
            let groups = Groups {
                picture: &picture_bound,
                guides: &self.bind_guides(picture),
                sorts: sorts.as_ref(),
            };
            let starts = picture.starts_in(&bound);
            let passes = self.record(&mut encoder, &slice, starts, &bound, usable, groups);
            picture.submit(slice, encoder, passes)?;
        }
        Ok(())
    }

    /// In the order of the bind group in `paths.wgsl`.
    fn bind_picture(&self, picture: &Picture) -> wgpu::BindGroup {
        let [view, slice, film, first_hits, receipt, left_out] = picture.buffers();
        let Waiting {
            paths,
            hits,
            shadow_rays,
            round,
            insides,
            ways_below,
            ..
        } = &self.waiting;
        let buffers = [
            view,
            slice,
            &self.filter,
            paths,
            hits,
            shadow_rays,
            film,
            first_hits,
            receipt,
            round,
            left_out,
            insides,
            ways_below,
        ];
        self.gpu.bind_group("picture", &self.path_layout, &buffers)
    }

    /// In the order of the bind group in `guides.wgsl`.
    fn bind_guides(&self, picture: &Picture) -> wgpu::BindGroup {
        let [settings, sums, objects, shapes] = picture.guide_buffers();
        let buffers = [settings, &self.waiting.notes, sums, objects, shapes];
        self.gpu.bind_group("guides", &self.guide_layout, &buffers)
    }

    /// In the order of the bind groups in `notes.wgsl` and `sort.wgsl`. `None`: the picture has
    /// nothing to sort.
    fn bind_sorting(&self, picture: &Picture) -> Option<wgpu::BindGroup> {
        if !picture.sorts() {
            return None;
        }
        let [settings, ..] = picture.guide_buffers();
        let notes = &self.waiting.notes;
        let buffers = [settings, notes, picture.artwork(), picture.shares()];
        Some(self.gpu.bind_group("sort", &self.sort_layout, &buffers))
    }

    /// Follows the slice's paths from the camera to their ends. Returns how many programs
    /// that starts.
    ///
    /// For wgpu it is a single pass: its dispatches run one after the other, and each sees
    /// what the ones before it wrote.
    fn record(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        slice: &Slice,
        starts: Starts,
        scene: &Bound,
        usable: Demands,
        groups: Groups,
    ) -> u32 {
        let Groups {
            picture,
            guides,
            sorts,
        } = groups;
        let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor {
            label: Some("slice"),
            timestamp_writes: slice.ticket.stopwatch.on_pass(),
        });
        pass.set_bind_group(0, picture, &[]);
        pass.set_bind_group(1, &scene.tables, &[]);
        let waiting = &self.waiting;
        let mut started = 0;
        let mut run = |step: &wgpu::ComputePipeline, group, visits: Visits| {
            started += 1;
            pass.set_pipeline(step);
            pass.set_bind_group(2, group, &[]);
            visits.dispatch(&mut pass, waiting, slice.ticket.part.cells);
        };
        let steps = &self.steps;
        let count = &waiting.count;
        let search = &scene.search;
        // Things that glow, as if they were lamps.
        let can_choose = !usable.glow.is_empty();
        let needed = Skills {
            glow: can_choose,
            insides: usable.insides,
            skin: usable.skin,
        };
        let shades = scene.kinds.iter().map(|kind| {
            let shade = steps.shade(kind, needed);
            let shade = shade.expect("a scene only has kinds that are ready");
            (shade, Visits::Kind(kind))
        });
        let shades: Vec<_> = shades.collect();
        let searches = steps.searches(usable);
        let searches = searches.expect("only what is ready is usable");
        let from_glow = can_choose.then(|| {
            let steps = steps.seek(usable).zip(steps.glow(usable.glow));
            steps.expect("surfaces only choose what glows when that is ready")
        });
        let walk_below = scene.skin.then(|| {
            let step = steps.walk_below();
            step.expect("light only goes below the skin when that is ready")
        });

        run(&steps.start, count, Visits::Once);
        let look_around = (starts != Starts::InNothing).then(|| {
            let steps = steps.look_around();
            steps.expect("paths only know what they are in when it is ready")
        });
        if let Some(look_around) = look_around {
            run(&look_around.eye, search, Visits::Once);
        }
        run(&steps.begin, guides, Visits::Slice);
        if let (Some(look_around), Starts::Apart) = (look_around, starts) {
            run(&look_around.starts, search, Visits::Slice);
        }
        if slice.looks() {
            run(&searches.look, search, Visits::Slice);
            run(&steps.note, guides, Visits::Slice);
        }
        run(&steps.count, count, Visits::Once);
        // The camera sees one surface, and every bounce leads to one more. The last stretch
        // only picks up light. In between, a path can turn in clouds, and from every surface go
        // below the skin of something.
        let surfaces = slice.bounces + 1;
        let last = surfaces + slice.turns_in(scene) + if scene.skin { surfaces } else { 0 };
        // In motion, a ray can cross several walls, turn in a cloudy liquid and go below
        // the skin of an object. Give those events one shared budget instead of paying the
        // maximum for each kind even when almost all the paths have ended. Keep all the
        // light already collected. Plain mirrors and the full picture keep their own limits.
        let last = if slice.optical_guides && (scene.skin || scene.has_clouds()) {
            last.min(12)
        } else {
            last
        };
        for round in 0..=last {
            run(&searches.search, search, Visits::Rays);
            if let Some(walk_below) = walk_below {
                run(walk_below, search, Visits::Below);
            }
            run(&steps.count_kinds, count, Visits::Once);
            for (shade, visits) in &shades {
                run(shade, guides, *visits);
            }
            if round < last {
                run(&steps.count, count, Visits::Once);
                if let Some((seek, glow)) = from_glow {
                    run(seek, search, Visits::ShadowRays);
                    run(glow, guides, Visits::EachShadowRay);
                } else {
                    run(&searches.shadow, search, Visits::ShadowRays);
                }
            }
        }
        if let Some(sorts) = sorts {
            run(&steps.sort, sorts, Visits::Slice);
        }
        run(&steps.finish, guides, Visits::Slice);
        started
    }
}

/// What the programs have to be able to do for this picture.
fn demands_of(scene: &mut Scene, picture: &Picture) -> Demands {
    let mut demands = scene.demands();
    // Whoever knows that some rays do not meet everything also knows what a picture leaves out.
    demands.roles |= picture.leaves_something_out();
    demands
}

/// How the steps see a picture.
struct Groups<'a> {
    picture: &'a wgpu::BindGroup,
    guides: &'a wgpu::BindGroup,
    /// For its layers and masks, if it keeps any.
    sorts: Option<&'a wgpu::BindGroup>,
}

/// After something went wrong, nobody knows what is in the picture.
fn start_over(scene: &mut Scene, picture: &mut Picture) {
    picture.forget();
    scene.record_again();
}

#[cfg(test)]
mod tests;
