use std::time::Duration;

use glam::UVec2;

use crate::{Camera, Error, Picture, Renderer, Scene};

/// The time for the card when many pictures a second are possible. It leaves some of a
/// sixtieth of a second to everything else.
const SMOOTH: Duration = Duration::from_millis(10);
/// The time for the card in heavy scenes, and at rest. About thirty pictures a second.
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
}

impl LivePicture {
    pub(crate) fn new(renderer: &Renderer, size: UVec2, camera: Camera) -> Result<Self, Error> {
        Ok(Self {
            quick: renderer.new_picture(size.map(|side| side.div_ceil(2)), camera)?,
            full: renderer.new_picture(size, camera)?,
            camera,
            asked: None,
        })
    }

    pub fn size(&self) -> UVec2 {
        self.full.size()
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

    /// Whether this is a good moment to change the scene. At other times a change throws
    /// away what is half drawn, and when that happens at every call, nothing is ever
    /// shown.
    pub fn is_ready_for_changes(&self) -> bool {
        !self.quick.is_underway()
    }

    /// The time to give [`Self::advance`] next in a window that is painted up to sixty
    /// times a second. While things move, it is as much as the next picture needs, as far
    /// as known and within reason. So every frame shows a new picture if the scene allows it.
    pub fn usual_budget(&self, scene: &Scene) -> Duration {
        if self.asked == Some((self.camera, scene.version())) {
            return LONGEST;
        }
        // A small surprise should not cost a picture.
        let needed = self.quick.time_after_a_change().mul_f64(1.1);
        needed.clamp(SMOOTH, LONGEST)
    }

    /// Like [`Renderer::advance`].
    pub fn advance(
        &mut self,
        renderer: &mut Renderer,
        scene: &mut Scene,
        budget: Duration,
    ) -> Result<(), Error> {
        let asked = (self.camera, scene.version());
        if self.asked != Some(asked) {
            self.asked = Some(asked);
            self.full.start_over();
        }
        // The card may have given up a part of it.
        renderer.collect(scene, &mut self.quick)?;
        if self.quick.shows(asked) {
            self.full.set_camera(self.camera);
            if !self.full.has_begun() {
                self.full.learn_pace_from(&self.quick);
            }
            return renderer.advance(scene, &mut self.full, budget);
        }
        // What is half drawn is finished, unless the world has changed. Then it starts over
        // anyway, and must not show the new world through an old camera.
        if !self.quick.is_underway() || !self.quick.draws(scene.version()) {
            self.quick.set_camera(self.camera);
        }
        renderer.advance(scene, &mut self.quick, budget)
    }

    /// The best picture there is. While there is none, keep showing the last one. The card may
    /// still be busy with it, so reading it back can fail with [`Error::NotDrawnYet`].
    pub fn best(&self) -> Option<&Picture> {
        let (quick, full) = (&self.quick, &self.full);
        // With as many samples, the full picture is no noisier and shows more detail.
        let best = if full.samples() >= quick.samples() {
            full
        } else {
            quick
        };
        (best.samples() > 0).then_some(best)
    }
}

#[cfg(test)]
mod tests {
    use glam::{DAffine3, Vec3, dvec3, uvec2};

    use super::*;
    use crate::gpu::testing::test_gpu;
    use crate::{Projection, Sky};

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
