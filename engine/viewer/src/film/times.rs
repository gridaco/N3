//! When the pictures of a film are taken.

use n3_hydra::Time;

use super::Order;
use crate::Error;

/// All in frames of the file, unless it says something else.
#[derive(Debug, Clone, PartialEq)]
pub struct Times {
    first: f64,
    /// From one picture to the next.
    step: f64,
    /// How many pictures there are.
    pub count: u32,
    pub pictures_a_second: f64,
    /// When the shutter opens and closes, counted from each picture.
    shutter: [f64; 2],
}

/// As in most film cameras. What moves is blurred over half of its way to the next picture.
const USUAL_SHUTTER: f64 = 0.5;

/// An hour with 60 pictures a second. Whoever asks for more has mistyped a number.
const MOST_PICTURES: f64 = 216_000.0;

impl Times {
    /// `time` is the one of the file, and `shutter` what its camera says.
    pub fn new(order: &Order, time: Time, shutter: Option<[f64; 2]>) -> Result<Self, Error> {
        let first = order.first_frame.or(time.ends.map(|[first, _]| first));
        let last = order.last_frame.or(time.ends.map(|[_, last]| last));
        let (Some(first), Some(last)) = (first, last) else {
            return Err(Error::NothingMoves);
        };
        let pictures_a_second = order.pictures_a_second.unwrap_or(time.pictures_a_second);
        let step = time.frames_a_second / pictures_a_second;
        // The last picture must not get lost only because a third is not exact.
        let count = ((last - first) / step + 1e-6).floor() + 1.0;
        if !(1.0..=MOST_PICTURES).contains(&count) {
            return Err(Error::Times { first, last, count });
        }
        // The shutter is open as long before each picture as after it.
        let around = |part: f64| [-0.5 * part * step, 0.5 * part * step];
        let of_camera = shutter.filter(|[open, close]| close > open);
        let shutter = match order.shutter {
            Some(part) => around(part),
            None => of_camera.unwrap_or(around(USUAL_SHUTTER)),
        };
        Ok(Self {
            first,
            step,
            count: count as u32,
            pictures_a_second,
            shutter,
        })
    }

    pub fn of(&self, picture: u32) -> f64 {
        self.first + self.step * f64::from(picture)
    }

    /// Many of the pictures, to know what comes: the first, the last, and what is between them.
    pub fn looks(&self) -> impl Iterator<Item = f64> + use<> {
        // Where wings beat, no picture is like the one before, and it takes many to know what is
        // usual.
        const MOST: u32 = 256;
        let times = self.clone();
        let count = times.count.min(MOST);
        (0..count).map(move |look| times.of(look * (times.count - 1) / (count - 1).max(1)))
    }

    /// So many moments while the shutter is open for a picture, all as far apart.
    pub fn moments(&self, picture: u32, count: u32) -> impl Iterator<Item = f64> + use<> {
        let [open, close] = self.shutter;
        let from = self.of(picture) + open;
        let apart = (close - open) / f64::from(count);
        (0..count).map(move |i| from + apart * (f64::from(i) + 0.5))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::film::tests::order;

    const TIME: Time = Time {
        ends: Some([10.0, 34.0]),
        frames_a_second: 48.0,
        pictures_a_second: 48.0,
    };
    const STILL: Time = Time { ends: None, ..TIME };

    #[test]
    fn a_film_has_the_frames_of_the_file_unless_somebody_wants_others() {
        let of = |order: Order, time| {
            let times = Times::new(&order, time, None).unwrap();
            let last = times.of(times.count - 1);
            (times.count, times.of(0), last, times.pictures_a_second)
        };
        assert_eq!(of(order(), TIME), (25, 10.0, 34.0, 48.0));
        // It counts in seconds.
        let seconds = Time {
            ends: Some([0.0, 2.5]),
            frames_a_second: 1.0,
            pictures_a_second: 24.0,
        };
        let (count, first, last, speed) = of(order(), seconds);
        assert_eq!((count, first, speed), (61, 0.0, 24.0));
        assert!((last - 2.5).abs() < 1e-9, "{last}");
        let slower = Order {
            pictures_a_second: Some(24.0),
            ..order()
        };
        assert_eq!(of(slower, TIME), (13, 10.0, 34.0, 24.0));
        // A step of 48/36 is no exact number, and still the last frame is in the film.
        let uneven = Order {
            pictures_a_second: Some(36.0),
            ..order()
        };
        let (count, _, last, _) = of(uneven, TIME);
        assert_eq!(count, 19);
        assert!((last - 34.0).abs() < 1e-9, "{last}");
        let part = Order {
            first_frame: Some(12.0),
            last_frame: Some(15.5),
            ..order()
        };
        assert_eq!(of(part.clone(), TIME), (4, 12.0, 15.0, 48.0));
        assert_eq!(of(part, STILL), (4, 12.0, 15.0, 48.0));
    }

    #[test]
    fn some_looks_tell_what_comes() {
        let looks = |last_frame| {
            let order = Order {
                first_frame: Some(10.0),
                last_frame: Some(last_frame),
                ..order()
            };
            let times = Times::new(&order, TIME, None).unwrap();
            times.looks().collect::<Vec<_>>()
        };
        assert_eq!(looks(10.0), [10.0]);
        assert_eq!(looks(12.0), [10.0, 11.0, 12.0]);
        let many = looks(1000.0);
        assert_eq!((many.len(), many[0], many[255]), (256, 10.0, 1000.0));
        let apart = many.windows(2).map(|two| two[1] - two[0]);
        assert!(
            apart
                .into_iter()
                .all(|apart| (3.0..=4.0).contains(&apart))
        );
    }

    #[test]
    fn what_cannot_be_a_film_says_why() {
        let refused = Times::new(&order(), STILL, None);
        assert!(matches!(refused, Err(Error::NothingMoves)));
        for (first, last) in [(20.0, 10.0), (0.0, 1e9), (0.0, f64::NAN)] {
            let order = Order {
                first_frame: Some(first),
                last_frame: Some(last),
                ..order()
            };
            let refused = Times::new(&order, TIME, None);
            assert!(matches!(refused, Err(Error::Times { .. })), "{refused:?}");
        }
    }

    #[test]
    fn the_shutter_is_open_for_half_the_time_unless_somebody_says_more() {
        let of = |part, camera| {
            let order = Order {
                pictures_a_second: Some(24.0),
                shutter: part,
                ..order()
            };
            let times = Times::new(&order, TIME, camera).unwrap();
            times.moments(3, 4).collect::<Vec<_>>()
        };
        // Picture 3 is at frame 16, and the next one two frames later.
        let half = vec![15.625, 15.875, 16.125, 16.375];
        assert_eq!(of(None, None), half);
        // This is how most cameras say nothing.
        assert_eq!(of(None, Some([0.0, 0.0])), half);
        assert_eq!(of(Some(1.0), None), [15.25, 15.75, 16.25, 16.75]);
        assert_eq!(of(None, Some([0.0, 0.8])), [16.1, 16.3, 16.5, 16.7]);
        assert_eq!(of(Some(0.0), Some([0.0, 0.8])), [16.0; 4]);
    }
}
