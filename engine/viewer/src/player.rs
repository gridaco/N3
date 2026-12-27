//! Which frame of a file's animation is shown, and whether it goes on by itself.

use n3_hydra::Time;

/// Plays at the file's own speed. When the pictures cannot keep up, it leaves out some and does not
/// get slower.
#[derive(Debug)]
pub struct Player {
    time: Time,
    /// The first frame and the last.
    ends: [f64; 2],
    /// How many frames after the first it is, with the part that has passed since the last picture.
    passed: f64,
    /// When somebody last looked, in seconds. Only while it plays.
    seen_at: Option<f64>,
    is_held: bool,
}

impl Player {
    /// At the first frame, and still. `None` when the file has nothing to play.
    pub fn new(time: Time) -> Option<Self> {
        Some(Self {
            time,
            ends: time.ends?,
            passed: 0.0,
            seen_at: None,
            is_held: false,
        })
    }

    pub fn ends(&self) -> [f64; 2] {
        self.ends
    }

    pub fn pictures_a_second(&self) -> f64 {
        self.time.pictures_a_second
    }

    /// Whether no picture is between two frames.
    pub fn has_whole_frames(&self) -> bool {
        self.ends[0].fract() == 0.0 && self.step().fract() == 0.0
    }

    pub fn is_playing(&self) -> bool {
        self.seen_at.is_some()
    }

    /// `now` is in seconds of any clock, always the same one.
    pub fn play(&mut self, now: f64) {
        self.seen_at = Some(now);
    }

    pub fn pause(&mut self) {
        self.seen_at = None;
    }

    /// Whether a hand is on it. Then it stays where that wants it, and plays on from there.
    pub fn hold(&mut self, yes: bool) {
        self.is_held = yes;
    }

    /// Another frame may come at any moment.
    pub fn is_moving(&self) -> bool {
        self.is_playing() || self.is_held
    }

    /// Goes on to where it is now. After the last frame it starts over.
    pub fn go_on(&mut self, now: f64) {
        let Some(before) = &mut self.seen_at else {
            return;
        };
        let seconds = now - std::mem::replace(before, now);
        if !self.is_held {
            let frames = seconds * self.time.frames_a_second;
            self.passed = (self.passed + frames).rem_euclid(self.length() + self.step());
        }
    }

    /// The one to show. There are as many between the first and the last as the file wants to have
    /// pictures there, also when it could show more.
    pub fn frame(&self) -> f64 {
        // Three thirds must not count as less than one.
        let pictures = (self.passed / self.step() + 1e-6).floor();
        self.ends[0] + (pictures * self.step()).min(self.length())
    }

    /// Goes to the picture that is nearest to a frame, and plays on from there if it does. Who asks
    /// for a frame may have only two digits of it.
    pub fn show(&mut self, frame: f64) {
        let pictures = ((frame - self.ends[0]) / self.step()).round();
        self.passed = (pictures * self.step()).clamp(0.0, self.length());
    }

    /// From the first frame to the last. That one is shown as long as any other.
    fn length(&self) -> f64 {
        self.ends[1] - self.ends[0]
    }

    /// From one picture to the next, in frames.
    fn step(&self) -> f64 {
        self.time.frames_a_second / self.time.pictures_a_second
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TIME: Time = Time {
        ends: Some([10.0, 34.0]),
        frames_a_second: 10.0,
        pictures_a_second: 10.0,
    };

    fn player() -> Player {
        Player::new(TIME).unwrap()
    }

    #[test]
    fn it_keeps_time_however_seldom_somebody_looks() {
        for step in [0.013, 0.1, 0.7, 40.0] {
            let mut player = player();
            player.play(5.0);
            for count in 1..200 {
                let now = 5.0 + step * f64::from(count);
                player.go_on(now);
                // Far enough from where the next frame begins.
                let passed = (now - 5.0) * 10.0;
                if (passed - passed.round()).abs() > 1e-6 {
                    let right = 10.0 + (passed % 25.0).floor();
                    assert_eq!(player.frame(), right, "{count} steps of {step}");
                }
            }
        }
    }

    /// Its pictures are 30 a second, whatever it counts.
    const SECONDS: Time = Time {
        ends: Some([0.0, 2.5]),
        frames_a_second: 1.0,
        pictures_a_second: 30.0,
    };

    #[test]
    fn a_file_that_counts_in_seconds_shows_what_is_between_them() {
        let mut player = Player::new(SECONDS).unwrap();
        assert!(!player.has_whole_frames());
        player.play(0.0);
        for picture in 0..76 {
            // In the middle of the time in which it is shown.
            player.go_on((f64::from(picture) + 0.5) / 30.0);
            let frame = player.frame();
            assert!((frame - f64::from(picture) / 30.0).abs() < 1e-9, "{frame}");
        }
        player.go_on(76.5 / 30.0);
        assert_eq!(player.frame(), 0.0);
    }

    #[test]
    fn whoever_asks_for_a_frame_gets_the_nearest_picture() {
        let mut player = Player::new(SECONDS).unwrap();
        for picture in 0..76 {
            let right = f64::from(picture) / 30.0;
            for beside in [-0.015, 0.0, 0.015] {
                player.show(right + beside);
                let frame = player.frame();
                assert!((frame - right).abs() < 1e-9, "{frame}, not {right}");
            }
        }
        // This one begins between two frames, so all its pictures are there.
        let time = Time {
            ends: Some([0.5, 4.5]),
            ..TIME
        };
        let mut player = Player::new(time).unwrap();
        assert!(!player.has_whole_frames());
        player.show(2.4);
        assert_eq!(player.frame(), 2.5);
    }

    #[test]
    fn some_files_have_nothing_to_play() {
        let still = Time { ends: None, ..TIME };
        assert!(Player::new(still).is_none());
        assert!(player().has_whole_frames());
    }

    #[test]
    fn a_pause_takes_no_time() {
        let mut player = player();
        player.go_on(3.0);
        assert_eq!((player.is_playing(), player.frame()), (false, 10.0));
        player.play(7.0);
        player.go_on(7.55);
        player.pause();
        player.go_on(9.0);
        assert_eq!((player.is_playing(), player.frame()), (false, 15.0));
        player.play(20.0);
        player.go_on(20.1);
        assert_eq!((player.is_playing(), player.frame()), (true, 16.0));
        player.show(33.0);
        player.go_on(20.25);
        assert_eq!(player.frame(), 34.0);
        player.go_on(20.35);
        assert_eq!(player.frame(), 10.0);
    }

    #[test]
    fn it_does_not_run_away_from_a_hand() {
        let mut player = player();
        player.play(0.0);
        player.go_on(0.5);
        player.hold(true);
        player.show(20.0);
        player.go_on(5.0);
        assert_eq!((player.is_moving(), player.frame()), (true, 20.0));
        player.hold(false);
        player.go_on(5.35);
        assert_eq!((player.is_moving(), player.frame()), (true, 23.0));
        player.pause();
        assert!(!player.is_moving());
        player.hold(true);
        assert!(player.is_moving());
    }

    #[test]
    fn there_is_nothing_before_the_first_frame_and_behind_the_last() {
        let mut player = player();
        for (asked, shown) in [(-5.0, 10.0), (99.0, 34.0), (12.0, 12.0)] {
            player.show(asked);
            assert_eq!(player.frame(), shown);
        }
    }
}
