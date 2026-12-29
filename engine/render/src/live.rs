use std::time::Duration;

use glam::{UVec2, Vec2};

use crate::picture::FULL_LOAD;
use crate::scene::Kind;
use crate::{Camera, Error, Guides, Picture, Renderer, Scene, Seen};

/// The time for the card when many pictures a second are possible. It leaves some of a
/// sixtieth of a second to everything else.
const SMOOTH: Duration = Duration::from_millis(10);
/// The time for the card at rest, and the most for a small picture that should be there at once.
/// About thirty pictures a second.
const LONGEST: Duration = Duration::from_millis(25);

/// A picture for a window. While things move it has half the width and height, and it
/// becomes sharp as soon as they stand still.
///
/// Every state of the scene is shown whole or not at all. When one takes longer than the
/// time between two calls, the next has to wait. So a heavy scene moves in larger steps,
/// but it never breaks up and never freezes.
#[derive(Debug)]
pub struct LivePicture {
    quick: Picture,
    full: Picture,
    /// The latest one asked for. The quick picture may still be busy with an older one.
    camera: Camera,
    /// Camera and scene of the last call.
    asked: Option<(Camera, u64)>,
    /// How many quick pictures have begun since they keep guides.
    begun: u32,
    optical_guides: bool,
}

impl LivePicture {
    pub(crate) fn new(renderer: &Renderer, size: UVec2, camera: Camera) -> Result<Self, Error> {
        let mut quick = renderer.new_picture(size.map(|side| side.div_ceil(2)), camera)?;
        quick.end_early();
        Ok(Self {
            quick,
            full: renderer.new_picture(size, camera)?,
            camera,
            asked: None,
            begun: 0,
            optical_guides: false,
        })
    }

    pub fn size(&self) -> UVec2 {
        self.full.size()
    }

    /// The size of the picture for while things move.
    pub fn quick_size(&self) -> UVec2 {
        self.quick.size()
    }

    /// May come at any time, and as often as you like.
    pub fn set_camera(&mut self, camera: Camera) {
        self.camera = camera;
    }

    /// See [`Picture::set_bounces`].
    pub fn set_bounces(&mut self, bounces: u32) {
        self.quick.set_bounces(bounces);
        self.full.set_bounces(bounces);
    }

    /// Which guides for noise removers the small pictures keep, and which the large ones.
    ///
    /// With [`Guides::Moving`], each of the small ones looks through [another
    /// place](Picture::place_in_pixel) in its pixels. So together they know more about the edges
    /// of things than any of them alone.
    pub fn keep_guides(&mut self, quick: Guides, full: Guides) -> Result<(), Error> {
        self.full.set_guides(full)?;
        self.quick.set_guides(quick)?;
        let changes = quick == Guides::Moving;
        self.quick
            .set_place_in_pixel(changes.then(|| place(self.begun)));
        Ok(())
    }

    /// Allow a noise remover to handle mirrors and focus in the small picture. Off by default.
    ///
    /// Requires [moving guides](Guides::Moving). When [active](Picture::uses_optical_guides),
    /// the colors look through polished surfaces, but position, motion, normals and picking
    /// stay on the front. A perspective lens is left to the caller. Use the camera of the
    /// completed small picture, which can still be an earlier one.
    ///
    /// The full picture always traces the camera's actual lens.
    pub fn use_optical_guides(&mut self, yes: bool) {
        if yes != self.optical_guides {
            self.optical_guides = yes;
            self.quick.start_over();
        }
    }

    /// See [`Picture::keep_layers`].
    pub fn keep_layers(&mut self, keep: bool) -> Result<(), Error> {
        self.full.keep_layers(keep)?;
        self.quick.keep_layers(keep)
    }

    /// See [`Picture::keep_masks`]. That is about the large picture. The small ones have a single
    /// sample in each pixel, so their masks always have steps.
    pub fn keep_masks(&mut self, keep: bool) -> Result<(), Error> {
        self.full.keep_masks(keep)
    }

    /// See [`Picture::leave_out`].
    pub fn leave_out(&mut self, things: &[Seen]) {
        self.quick.leave_out(things);
        self.full.leave_out(things);
    }

    /// See [`Picture::show_only`].
    pub fn show_only(&mut self, things: &[Seen]) {
        self.quick.show_only(things);
        self.full.show_only(things);
    }

    /// Whether this is a good moment to change the scene. At other times a change throws
    /// away what is half drawn, and when that happens at every call, nothing is ever
    /// shown.
    pub fn is_ready_for_changes(&self) -> bool {
        // A new pose may still be waiting to start. When the last picture used the
        // whole budget, no slice of this one has been submitted yet.
        self.asked.is_none() || self.quick.samples() > 0
    }

    /// The time to give [`Self::advance`] next in a window that is painted up to sixty
    /// times a second. While things move, it is as much as the next picture needs, as far
    /// as known and within reason. So every frame shows a new picture if the scene allows it.
    /// In a scene that does not, the card gets enough to go on with the picture until long
    /// after the next call.
    pub fn usual_budget(&self, scene: &Scene) -> Duration {
        if self.quick.shows((self.camera, scene.version())) {
            return LONGEST;
        }
        budget_for(
            self.quick.time_after_a_change(),
            self.quick.uses_optical_guides(),
        )
    }

    /// Like [`Renderer::advance`].
    pub fn advance(
        &mut self,
        renderer: &mut Renderer,
        scene: &mut Scene,
        budget: Duration,
    ) -> Result<(), Error> {
        // The card may have given up a part of it.
        renderer.collect(scene, &mut self.quick)?;
        let can_do_better = renderer.can_do_better(scene, &self.quick)?;
        let asked = (self.camera, scene.version());
        if self.asked != Some(asked) || can_do_better {
            self.asked = Some(asked);
            self.full.start_over();
        }
        if self.quick.shows(asked) && !can_do_better {
            self.full.set_camera(self.camera);
            if !self.full.has_begun() {
                self.full.learn_pace_from(&self.quick);
            }
            return renderer.advance(scene, &mut self.full, budget);
        }
        // What is half drawn is finished, unless the world has changed. Then it starts over
        // anyway, and must not show the new world through an old camera.
        let begins = !self.quick.is_underway() || !self.quick.draws(scene.version());
        let next = self.begun.wrapping_add(1);
        if begins {
            self.quick.set_camera(self.camera);
            // Diffuse rooms have no second image to recover. Leave their guide colors and
            // the choice of noise filter alone.
            let optical = self.optical_guides
                && self.quick.guides() == Guides::Moving
                && (self.camera.lens.is_some_and(|lens| lens.radius > 0.0)
                    || scene.demands().kinds.iter().any(|kind| {
                        matches!(
                            kind,
                            Kind::Plain
                                | Kind::Layered
                                | Kind::Glass
                                | Kind::LayeredGlass
                                | Kind::Everything
                        )
                    }));
            self.quick.use_optical_guides(optical);
            // With the same noise in every picture, it would stick to the screen like dirt to a
            // window, and neither the eye nor a noise remover could average it out.
            self.quick.set_seed(next);
            if self.quick.guides() == Guides::Moving {
                self.quick.set_place_in_pixel(Some(place(next)));
            }
        }
        let samples = samples_in(budget, self.quick.time_after_a_change());
        renderer.submit(scene, &mut self.quick, budget, samples, false)?;
        if begins && self.quick.has_begun() {
            self.begun = next;
        }
        Ok(())
    }

    /// The best picture there is. While there is none, keep showing the last one. The card may
    /// still be busy with it, so reading it back can fail with [`Error::NotDrawnYet`].
    pub fn best(&self) -> Option<&Picture> {
        // With as many samples, the full picture is no noisier and shows more detail.
        if self.full.samples() >= self.quick.samples() {
            self.full()
        } else {
            self.quick()
        }
    }

    /// The small picture for while things move, when all of it is drawn or on its way.
    pub fn quick(&self) -> Option<&Picture> {
        Some(&self.quick).filter(|picture| picture.samples() > 0)
    }

    /// The large picture for when they stand still, once each of its pixels has a sample or
    /// will have one soon.
    pub fn full(&self) -> Option<&Picture> {
        Some(&self.full).filter(|picture| picture.samples() > 0)
    }

    /// See [`Picture::broken_samples`]. These are those of both.
    pub fn broken_samples(&self) -> u32 {
        let broken = |picture: &Picture| picture.broken_samples();
        broken(&self.quick).saturating_add(broken(&self.full))
    }
}

/// The time for a small picture that needs so long.
fn budget_for(needed: Duration, optical: bool) -> Duration {
    // A small surprise should not cost a picture.
    let usual = needed.min(FULL_LOAD).mul_f64(1.1);
    if usual > LONGEST {
        return FULL_LOAD;
    }
    // A picture with optical guides stays in one slice when possible. Once only one
    // sample fits, leave room to queue it behind the previous one. Otherwise the card
    // can sit idle until the next refresh. The limit for each slice stays the same.
    if optical && needed > LONGEST / 2 {
        return (usual + needed).min(FULL_LOAD);
    }
    usual.max(SMOOTH)
}

/// How many samples a small picture gets that needs so long for each. Only whole ones: for a few
/// pixels more, the card would need almost as long. And no picture is late because of a second one.
fn samples_in(budget: Duration, needed: Duration) -> u32 {
    let samples = budget.min(LONGEST).as_secs_f64() / needed.as_secs_f64();
    (samples as u32).max(1)
}

/// Where in its pixels a picture looks, seen from the middle. Any 32 pictures that follow each
/// other have looked everywhere. These are Halton's points.
fn place(picture: u32) -> Vec2 {
    let mirrored = |base: u32| {
        let (mut rest, mut share, mut place) = (picture % 32 + 1, 1.0, 0.0);
        while rest > 0 {
            share /= base as f32;
            place += share * (rest % base) as f32;
            rest /= base;
        }
        place
    };
    Vec2::new(mirrored(2), mirrored(3)) - 0.5
}

#[cfg(test)]
mod tests {
    use glam::{DAffine3, Vec3, dvec3, uvec2, vec2, vec3};

    use super::*;
    use crate::gpu::testing::test_gpu;
    use crate::{
        Guide, Layer, Light, LightForm, Material, Object, ObjectId, Projection, Role, Shape, Sky,
    };

    /// The quick picture has five tiles.
    const SIZE: UVec2 = uvec2(320, 64);

    /// A camera at another place for each step.
    fn camera(step: u32) -> Camera {
        let place = DAffine3::from_translation(dvec3(f64::from(step), 0.0, 0.0));
        Camera::centered(place, Projection::Perspective, 1.0, 5.0)
    }

    fn open() -> (Renderer, Scene, LivePicture) {
        let gpu = test_gpu();
        let renderer = Renderer::new(&gpu.device, &gpu.queue, Default::default()).unwrap();
        let mut scene = renderer.new_scene().unwrap();
        scene.set_sky(Sky::even(Vec3::ONE)).unwrap();
        let live = renderer.new_live_picture(SIZE, camera(0)).unwrap();
        (renderer, scene, live)
    }

    /// Waits for everything handed in so far, as a slow window would.
    fn next_frame() {
        let everything = wgpu::PollType::wait_indefinitely();
        test_gpu().device.poll(everything).unwrap();
    }

    /// Draws until `best` is what it should be. How many calls that takes depends on how busy
    /// other programs keep the card.
    fn draw_until(
        (renderer, scene, live): (&mut Renderer, &mut Scene, &mut LivePicture),
        is_right: impl Fn(&Picture) -> bool,
    ) {
        for _ in 0..10_000 {
            let budget = live.usual_budget(scene);
            live.advance(renderer, scene, budget).unwrap();
            next_frame();
            if live.best().is_some_and(&is_right) {
                return;
            }
        }
        panic!("it never comes");
    }

    #[test]
    fn it_is_quick_on_the_move_and_sharp_at_rest() {
        let (mut renderer, mut scene, mut live) = open();
        assert!(live.best().is_none());
        for step in 1..20 {
            live.set_camera(camera(step));
            let is_there = |best: &Picture| *best.camera() == camera(step);
            draw_until((&mut renderer, &mut scene, &mut live), is_there);
            assert_eq!(live.best().unwrap().size(), SIZE / 2);
            assert_eq!(live.quick_size(), SIZE / 2);
        }
        assert_eq!(live.usual_budget(&scene), LONGEST);
        let is_sharp = |best: &Picture| best.size() == SIZE;
        draw_until((&mut renderer, &mut scene, &mut live), is_sharp);
        assert_eq!(*live.best().unwrap().camera(), camera(19));

        // A change of the scene counts like a move.
        scene.set_sky(Sky::even(Vec3::X)).unwrap();
        let is_new = |best: &Picture| best.read_color().unwrap()[0] == Vec3::X;
        draw_until((&mut renderer, &mut scene, &mut live), is_new);
        assert_eq!(live.best().unwrap().size(), SIZE / 2);
    }

    /// A light scene shows a new picture in every frame. In a heavy one, the card always has a
    /// second slice waiting, and still draws only one sample for each picture.
    #[test]
    fn heavy_scenes_keep_the_card_busy() {
        let ms = Duration::from_millis;
        for (needed, budget, samples) in [
            (ms(1), SMOOTH, 10),
            (ms(10), ms(11), 1),
            (ms(22), Duration::from_micros(24_200), 1),
            (ms(26), FULL_LOAD, 1),
            (ms(300), FULL_LOAD, 1),
        ] {
            assert_eq!(budget_for(needed, false), budget, "{needed:?}");
            assert_eq!(samples_in(budget, needed), samples, "{needed:?}");
        }

        assert_eq!(budget_for(ms(10), true), ms(11));
        let two = budget_for(ms(20), true);
        assert!(two >= ms(40) && two < FULL_LOAD);
        assert_eq!(samples_in(two, ms(20)), 1);
        assert_eq!(budget_for(ms(30), true), FULL_LOAD);

        // Nobody knows yet that there is only sky, and this is a large window.
        let (mut renderer, mut scene, _) = open();
        let mut live = renderer
            .new_live_picture(uvec2(1920, 1080), camera(0))
            .unwrap();
        assert_eq!(live.usual_budget(&scene), FULL_LOAD);
        // It stays that way until the small picture is there, however often somebody asks.
        assert!(live.is_ready_for_changes());
        let budget = Duration::from_nanos(1);
        live.advance(&mut renderer, &mut scene, budget).unwrap();
        assert!(live.quick().is_none());
        assert_eq!(live.usual_budget(&scene), FULL_LOAD);
        assert!(!live.is_ready_for_changes());

        // An earlier picture can take the entire budget. Reproduce that state
        // without depending on the speed of the card or how busy it is.
        live.quick.start_over();
        assert!(!live.quick.has_begun());
        assert!(!live.is_ready_for_changes());
        draw_until((&mut renderer, &mut scene, &mut live), |_| true);
        assert!(live.is_ready_for_changes());
        assert!(live.quick().is_some());
    }

    /// Each picture on the move looks through another place in its pixels, and together they look
    /// everywhere.
    #[test]
    fn a_picture_on_the_move_never_looks_through_the_same_place_twice() {
        let (mut renderer, mut scene, mut live) = open();
        live.keep_guides(Guides::Moving, Guides::Still).unwrap();
        let mut places = Vec::new();
        for step in 1..=32 {
            live.set_camera(camera(step));
            let is_there = |best: &Picture| *best.camera() == camera(step);
            draw_until((&mut renderer, &mut scene, &mut live), is_there);
            let best = live.best().unwrap();
            assert_eq!(best.guides(), Guides::Moving);
            // The motion is known, up to the last whole picture.
            let motion = best.read_guide(Guide::Motion).unwrap()[0];
            assert_eq!(motion, Vec3::ZERO);
            places.push(best.place_in_pixel().unwrap());
        }
        for (i, place) in places.iter().enumerate() {
            assert!(place.abs().max_element() < 0.5);
            assert!(
                places[..i]
                    .iter()
                    .all(|other| other.distance(*place) > 0.03)
            );
        }
        // Each quarter of the pixel has a quarter of them.
        for corner in [
            vec2(-0.5, -0.5),
            vec2(-0.5, 0.0),
            vec2(0.0, -0.5),
            Vec2::ZERO,
        ] {
            let is_in = |place: &&Vec2| (**place - corner - 0.25).abs().max_element() < 0.25;
            let count = places.iter().filter(is_in).count();
            assert!((6..=10).contains(&count), "{count}: {places:?}");
        }

        // At rest, light from everywhere in the pixel makes edges smooth.
        let is_sharp = |best: &Picture| best.size() == SIZE;
        draw_until((&mut renderer, &mut scene, &mut live), is_sharp);
        let best = live.best().unwrap();
        assert_eq!(
            (best.guides(), best.place_in_pixel()),
            (Guides::Still, None)
        );

        live.keep_guides(Guides::None, Guides::None).unwrap();
        assert!(live.best().is_none());
        draw_until((&mut renderer, &mut scene, &mut live), |_| true);
        let best = live.best().unwrap();
        assert_eq!((best.guides(), best.place_in_pixel()), (Guides::None, None));
    }

    /// A white triangle with a tip above a wide side, five meters in front of the camera.
    fn add_wall(scene: &mut Scene, half_width: f32, x: f64) -> ObjectId {
        let points = [
            vec3(-half_width, -30.0, -5.0),
            vec3(half_width, -30.0, -5.0),
            vec3(0.0, 60.0, -5.0),
        ];
        let wall = Shape {
            points: &points,
            triangles: &[[0, 1, 2]],
            normals: None,
            named: &[],
        };
        let wall = Object {
            shape: scene.add_shape(&wall).unwrap(),
            material: scene.add_material(Material::matte(Vec3::ONE)).unwrap(),
            to_world: DAffine3::from_translation(dvec3(x, 0.0, 0.0)),
        };
        scene.add_object(wall).unwrap()
    }

    /// Both pictures are told what to keep and what to show.
    #[test]
    fn the_quick_picture_shows_the_same_things() {
        let (mut renderer, mut scene, mut live) = open();
        // The camera sees both of them from everywhere.
        let walls = [0.0, 4.0].map(|x| {
            let wall = add_wall(&mut scene, 1.5, x);
            let layer = Layer::Artwork;
            let role = Role {
                layer,
                ..Default::default()
            };
            scene.set_role(wall, role).unwrap();
            Seen::Object(wall)
        });
        live.keep_layers(true).unwrap();
        live.keep_masks(true).unwrap();
        let shown = |best: &Picture| {
            let hits = best.read_first_hits().unwrap();
            let drawn = best.read_layer(Layer::Artwork).unwrap();
            // At their edges, a pixel has some of both, and light comes from up to two pixels away.
            for (hits, drawn) in hits.windows(5).zip(drawn.windows(5)) {
                let is_there = [0, 1, 2, 3, 4].map(|i| hits[i].seen.is_some());
                if is_there == [true; 5] || is_there == [false; 5] {
                    assert_eq!(drawn[2].w, f32::from(is_there[2]));
                }
            }
            walls.map(|wall| hits.iter().any(|hit| hit.seen == Some(wall)))
        };
        type Change = fn(&mut LivePicture, &[Seen]);
        let changes: [(Change, _); 3] = [
            (|_, _| {}, [true, true]),
            (LivePicture::show_only, [true, false]),
            (LivePicture::leave_out, [false, true]),
        ];
        for (step, (change, right)) in (1..).zip(changes) {
            change(&mut live, &walls[..1]);
            live.set_camera(camera(step));
            for size in [SIZE / 2, SIZE] {
                let samples = if size == SIZE { 16 } else { 1 };
                let is_there = |best: &Picture| {
                    let is_new = *best.camera() == camera(step) && !best.is_provisional();
                    is_new && best.size() == size && best.samples() >= samples
                };
                draw_until((&mut renderer, &mut scene, &mut live), is_there);
                let best = live.best().unwrap();
                assert_eq!(shown(best), right, "step {step}, {size}");
                assert_eq!(best.has_smooth_masks(), size == SIZE);
            }
        }
        live.keep_masks(false).unwrap();
        assert!(!live.full().unwrap().keeps_masks());
    }

    /// What is random in one picture says nothing about the next one. So all of them together
    /// are as clean as a single one with that many samples.
    #[test]
    fn noise_does_not_stay_in_its_place() {
        const PICTURES: u32 = 64;
        let (mut renderer, mut scene, mut live) = open();
        scene.set_sky(Sky::even(Vec3::ZERO)).unwrap();
        add_wall(&mut scene, 60.0, 0.0);
        let lamp = |x: f64, radiance: Vec3| Light {
            form: LightForm::Ball {
                center: dvec3(x, 0.0, -4.0),
                radius: 0.5,
            },
            radiance,
            beam: None,
            seen_by_camera: false,
        };
        scene.add_light(lamp(-1.0, Vec3::X)).unwrap();
        let blue = scene.add_light(lamp(1.0, Vec3::Z)).unwrap();
        let pictures: Vec<Vec<Vec3>> = (0..PICTURES)
            .map(|step| {
                // A change that nobody can see.
                let green = Vec3::Y * step as f32 * 1e-9;
                scene.set_light(blue, lamp(1.0, Vec3::Z + green)).unwrap();
                let before = live.quick().map(Picture::edition);
                let is_new = |best: &Picture| Some(best.edition()) != before;
                draw_until((&mut renderer, &mut scene, &mut live), is_new);
                live.quick().unwrap().read_color().unwrap()
            })
            .collect();
        let mut right = renderer.new_picture(live.quick_size(), camera(0)).unwrap();
        renderer.finish(&mut scene, &mut right, 4096).unwrap();
        let right = right.read_color().unwrap();
        let noise = |picture: &dyn Fn(usize) -> Vec3| {
            let off = (0..right.len()).map(|pixel| picture(pixel).distance_squared(right[pixel]));
            (off.sum::<f32>() / right.len() as f32).sqrt()
        };
        let one = noise(&|pixel| pictures[0][pixel]);
        let sum = |pixel: usize| pictures.iter().map(|picture| picture[pixel]).sum::<Vec3>();
        let all = noise(&|pixel| sum(pixel) / PICTURES as f32);
        // An eighth of it would be left if everything went as expected.
        assert!(all < one / 6.0, "{one} in one picture, {all} in all");
    }

    /// Somebody walks and the camera walks along. Some steps come while the picture of the one
    /// before is still being drawn.
    #[test]
    fn a_camera_stays_with_what_it_follows() {
        let (mut renderer, mut scene, mut live) = open();
        live.set_camera(camera(1));
        let mut shown = Vec::new();
        for call in 1..=100 {
            if call % 9 == 0 || call % 9 == 2 {
                live.set_camera(camera(call));
                scene.set_sky(Sky::even(Vec3::splat(call as f32))).unwrap();
            }
            // One slice for each call, and a picture needs five.
            live.advance(&mut renderer, &mut scene, Duration::from_nanos(1))
                .unwrap();
            next_frame();
            if let Some(best) = live.best() {
                let world = best.read_color().unwrap()[0].x;
                shown.push((world, best.camera().to_world.translation.x as f32));
            }
        }
        assert!(shown.len() > 20, "{shown:?}");
        assert!(shown.iter().all(|(world, eye)| world == eye), "{shown:?}");
    }

    #[test]
    fn a_sharp_picture_takes_over_at_once() {
        let (mut renderer, mut scene, mut live) = open();
        // Nobody knows yet how heavy the scene is. Most are light.
        assert_eq!(live.usual_budget(&scene), SMOOTH);
        // One slice for each call.
        let mut advance = |live: &mut LivePicture| {
            let budget = Duration::from_nanos(1);
            live.advance(&mut renderer, &mut scene, budget).unwrap();
        };
        // News from the card comes a little later than its pictures.
        for step in 1..=5 {
            live.set_camera(camera(step));
            while live
                .best()
                .is_none_or(|best| *best.camera() != camera(step))
            {
                next_frame();
                advance(&mut live);
            }
        }
        advance(&mut live);
        // The sharp picture begins with what the quick one has found out about the scene.
        let [quick, full] = [&live.quick, &live.full].map(Picture::time_after_a_change);
        let has_learned = Duration::ZERO < quick && quick <= full;
        assert!(has_learned, "{quick:?}, {full:?}");
        // With a single sample it is as good, and larger.
        while live.best().unwrap().size() != SIZE {
            next_frame();
            advance(&mut live);
        }
        assert_eq!(live.best().unwrap().samples(), 1);
    }

    /// The time for one call is only enough for a fifth of the quick picture, and the
    /// world changes at every call.
    #[test]
    fn a_heavy_scene_moves_in_larger_steps() {
        let (mut renderer, mut scene, mut live) = open();
        let mut shown = Vec::new();
        for step in 1..=100 {
            live.set_camera(camera(step));
            if live.is_ready_for_changes() {
                scene.set_sky(Sky::even(Vec3::splat(step as f32))).unwrap();
            }
            live.advance(&mut renderer, &mut scene, Duration::from_nanos(1))
                .unwrap();
            next_frame();
            if let Some(best) = live.best() {
                let color = best.read_color().unwrap()[0].x;
                assert_eq!(f64::from(color), best.camera().to_world.translation.x);
                shown.push(color);
            }
        }
        shown.dedup();
        assert!(shown.is_sorted(), "{shown:?}");
        assert!((15..30).contains(&shown.len()), "{shown:?}");
    }
}
