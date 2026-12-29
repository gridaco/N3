mod apple;
mod calm;
mod levels;
mod programs;
mod stage;
#[cfg(test)]
mod tests;

use std::collections::VecDeque;
use std::ops::RangeInclusive;
use std::sync::Arc;
use std::sync::mpsc::{self, Sender};
use std::thread::{self, JoinHandle};

use objc2::rc::{Retained, autoreleasepool};

use self::programs::{Found, Programs};
use self::stage::{Painted, Stage};
use crate::metal::{self, Handed, Memory};
use crate::still::LARGEST;
use crate::{Error, Layer};

/// Takes the noise out of pictures in motion and makes them larger, with Apple's MetalFX.
///
/// It remembers the pictures before, so a single path for each pixel is enough, and its pictures
/// flicker far less than those of [`Still`](crate::Still). It works in the caller's queue, so
/// the result is there as soon as the caller's next commands need it.
///
/// It also remembers the light. When the light changes, the picture follows within about 16
/// pictures. When it changes more than threefold, the pictures start afresh by themselves, and
/// [`Frame::is_cut`] does that for any change that should be seen at once.
///
/// Not every Mac has it: see [`Self::is_supported`].
pub struct Moving {
    device: wgpu::Device,
    queue: wgpu::Queue,
    metal: Retained<metal::Device>,
    programs: Arc<Programs>,
    /// For the sizes of the last picture.
    stage: Option<Arc<Stage>>,
    making: Option<Making>,
    /// Pictures that the card is working on, or that nobody has looked back at.
    running: VecDeque<Run>,
    /// How often the pictures have started afresh.
    row: u64,
    /// Whether the next one has nothing to remember.
    is_fresh: bool,
    through: bool,
    last_place: [f32; 2],
    read: usize,
}

/// The previous small picture. Motion vectors point between unshifted
/// pixels. Our own samples also move inside each pixel.
#[derive(Clone, Copy)]
struct History {
    read: usize,
    change: [f32; 2],
    fresh: bool,
}

/// The pixels that the caller paints, and those that it wants back.
type Sizes = [[u32; 2]; 2];

/// A thread that prepares for other sizes.
struct Making {
    /// What the caller wants meanwhile. Only the last wish counts.
    wishes: Sender<Sizes>,
    thread: JoinHandle<Result<Stage, Error>>,
}

/// What the caller says about its next picture.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Frame {
    /// The pixels to the right and down that the caller paints.
    pub from: [u32; 2],
    /// The pixels that it wants back. See [`Moving::enlargement`].
    pub to: [u32; 2],
    /// Where the camera looked for light within every pixel: how far to the right of its middle
    /// and below it, from -0.5 to 0.5.
    ///
    /// It has to be another place for each picture, spread evenly over the pixel. That is where
    /// the details of the larger picture come from.
    pub place_in_pixel: [f32; 2],
    /// Whether to forget the pictures before, because this one has nothing to do with them.
    ///
    /// After a mere pause they are still good, if [`Layer::Motion`] is about the last picture
    /// that was painted here.
    pub is_cut: bool,
}

/// Which details the guides show, and whether the picture still needs its lens.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub enum Optics {
    /// Colors and geometry of the first surface. Trace the lens in the input.
    #[default]
    Surface,
    /// The colors follow reflections and refractions. Geometry stays at the front.
    Through,
    /// As [`Self::Through`], with a pinhole input. For a perspective camera a point
    /// at depth `z` covers a disc of radius `scale * abs(1/z - 1/focus)`.
    /// The preview limits this to 48 input pixels and cannot see hidden backgrounds.
    Lens {
        /// Aperture radius in meters times the number of input pixels per meter
        /// on the plane one meter ahead. Give both axes for non-square pixels.
        scale: [f32; 2],
        /// Meters straight ahead that are sharp. May be infinite.
        focus: f32,
    },
}

/// Also `Optics` in the Metal programs. A zero axis pair means surface guides.
#[derive(Default, Clone, Copy)]
#[repr(C)]
struct Settings {
    axes: [f32; 2],
    scale: f32,
    inverse_focus: f32,
}

impl Optics {
    fn settings(self) -> Result<Settings, Error> {
        match self {
            Self::Surface => Ok(Settings::default()),
            Self::Through => Ok(Settings {
                axes: [1.0; 2],
                ..Default::default()
            }),
            Self::Lens { scale, focus } => {
                let longest = scale[0].max(scale[1]);
                let axes = scale.map(|side| side / longest);
                if !axes.into_iter().all(|v| v > 0.0 && v.is_finite())
                    || longest <= 0.0
                    || !(focus > 0.0 && focus.recip().is_finite())
                {
                    return Err(Error::Unsupported(
                        "invalid lens for moving pictures".into(),
                    ));
                }
                Ok(Settings {
                    axes,
                    scale: longest,
                    inverse_focus: focus.recip(),
                })
            }
        }
    }
}

/// The largest radius sets the search range. The two axes still preserve
/// the shape of the aperture in pixels.
#[test]
fn a_moving_lens_keeps_both_axes_and_can_focus_at_infinity() {
    let make = |scale, focus| Optics::Lens { scale, focus }.settings();
    let settings = make([2.0, 8.0], 4.0).unwrap();
    assert_eq!(settings.scale, 8.0);
    assert_eq!(settings.axes, [0.25, 1.0]);
    assert_eq!(settings.inverse_focus, 0.25);
    assert_eq!(make([1.0, 1.0], f32::INFINITY).unwrap().inverse_focus, 0.0);
    assert_eq!(size_of::<Settings>(), 16);

    for bad in [0.0, -1.0, f32::NAN, f32::NEG_INFINITY] {
        assert!(make([1.0, 1.0], bad).is_err());
        assert!(make([bad, 1.0], 1.0).is_err());
        assert!(make([1.0, bad], 1.0).is_err());
    }
    assert!(make([f32::INFINITY, 1.0], 1.0).is_err());
    assert!(make([1.0, f32::INFINITY], 1.0).is_err());
}

/// A picture in the hands of the card.
struct Run {
    /// Only here to keep it alive.
    _stage: Arc<Stage>,
    handed: [Handed; 2],
    found: Memory,
    row: u64,
}

impl Run {
    fn is_over(&self) -> bool {
        self.handed.iter().all(Handed::is_over)
    }

    /// Waits for the end. Says whether the light has changed too much.
    fn end(&self) -> Result<bool, Error> {
        let [marked, worked] = &self.handed;
        // Both have to be over before anything of this is dropped.
        let ends = [marked.end(), worked.end()];
        ends.into_iter().collect::<Result<(), _>>()?;
        programs::read(&self.found)
    }
}

impl Moving {
    /// Whether this system and device support MetalFX temporal denoising.
    /// It works on some earlier chips too, including an M2 Ultra on macOS 26.5.1.
    pub fn is_supported(device: &wgpu::Device) -> bool {
        metal::device_of(device).is_ok_and(|device| apple::is_there(&device))
    }

    /// Fails with [`Error::Unsupported`] where [`Self::is_supported`] says no.
    pub fn new(device: &wgpu::Device, queue: &wgpu::Queue) -> Result<Self, Error> {
        let metal = metal::device_of(device)?;
        if !apple::is_there(&metal) {
            return Err(Error::Unsupported(
                "MetalFX has no noise removal here".into(),
            ));
        }
        Ok(Self {
            device: device.clone(),
            queue: queue.clone(),
            programs: Arc::new(Programs::new(&metal)?),
            metal,
            stage: None,
            making: None,
            running: VecDeque::new(),
            row: 0,
            is_fresh: true,
            through: false,
            read: 0,
            last_place: [0.0; 2],
        })
    }

    /// How many times wider and higher the pictures can become.
    pub fn enlargement(&self) -> RangeInclusive<f32> {
        apple::enlargement(&self.metal)
    }

    /// Says ahead how large the next pictures will be, so that [`Self::next`] is ready for the
    /// first of them. Good moments are when a window opens and when it gets another size.
    ///
    /// A thread prepares for them. That takes about 50 ms, and a second or two when this Mac has
    /// never done it before. If the sizes change again meanwhile, it goes on with the last ones.
    ///
    /// Does nothing when the last picture had these sizes. Otherwise the pictures start afresh,
    /// because there is only room for one pair of sizes.
    pub fn prepare(&mut self, from: [u32; 2], to: [u32; 2]) -> Result<(), Error> {
        self.stage([from, to]).map(|_| ())
    }

    /// Lets the caller paint the next picture, and gives it back larger and without noise.
    ///
    /// `paint` is called at once, for every [`Layer`]. It records commands that cover all of
    /// the view. Its format is a float format that has room for all numbers of the layer.
    ///
    /// The answer is `None` while a thread prepares for the first picture, or for another size.
    /// That takes a few pictures' time. Nothing is painted then. [`Self::prepare`] begins with it
    /// earlier.
    ///
    /// The texture is the same each time. Whatever the caller hands in to its queue before the
    /// next call sees this picture. Its format is [`wgpu::TextureFormat::Rgba32Float`], which
    /// most devices do not filter. Alpha is 1.
    ///
    /// [`Error::LostWork`] and [`Error::NotPainted`] are about an earlier picture. Instead of
    /// that one, the clean picture before it has stayed. Nothing is painted then, and the next one
    /// starts afresh.
    ///
    /// This keeps the caller for about a millisecond, nearly all of it in Apple's code.
    pub fn next(
        &mut self,
        frame: Frame,
        paint: impl FnMut(Layer, &mut wgpu::CommandEncoder, &wgpu::TextureView, wgpu::TextureFormat),
    ) -> Result<Option<&wgpu::Texture>, Error> {
        self.next_with_optics(frame, Optics::Surface, paint)
    }

    /// Like [`Self::next`], with guides that can follow light through a window or a
    /// mirror. See [`Optics`] and [`Layer::MirrorColor`].
    pub fn next_with_optics(
        &mut self,
        frame: Frame,
        optics: Optics,
        mut paint: impl FnMut(Layer, &mut wgpu::CommandEncoder, &wgpu::TextureView, wgpu::TextureFormat),
    ) -> Result<Option<&wgpu::Texture>, Error> {
        self.look_back(false)?;
        let settings = optics.settings()?;
        let through = optics != Optics::Surface;
        if frame.is_cut || self.through != through {
            self.start_afresh();
            self.through = through;
        }
        let Some(stage) = self.stage([frame.from, frame.to])? else {
            return Ok(None);
        };
        let found = Found::memory(&self.metal)?;
        let history = History {
            read: self.read,
            change: std::array::from_fn(|i| frame.place_in_pixel[i] - self.last_place[i]),
            fresh: std::mem::take(&mut self.is_fresh),
        };
        let handed = metal::around(
            &self.device,
            &self.queue,
            |commands| Programs::mark(commands, &stage),
            |encoder| {
                for Painted { layer, view, .. } in &stage.layers {
                    paint(*layer, encoder, view, view.texture().format());
                }
            },
            |commands| {
                self.programs
                    .work(commands, &stage, &found, &frame, history, settings);
            },
        );
        let handed = handed.inspect_err(|_| self.start_afresh())?;
        self.last_place = frame.place_in_pixel;
        self.read = 1 - self.read;
        self.running.push_back(Run {
            _stage: stage,
            handed,
            found,
            row: self.row,
        });
        Ok(self.stage.as_ref().map(|stage| &stage.result))
    }

    /// Waits until everything is ready and done, also when some of it ends in an error. For
    /// programs that have nothing else to do.
    pub fn wait(&mut self) -> Result<(), Error> {
        let ready = match self.making.take() {
            Some(making) => self.take_over(making),
            None => Ok(()),
        };
        self.look_back(true).and(ready)
    }

    /// Uses what the thread has made.
    fn take_over(&mut self, making: Making) -> Result<(), Error> {
        let gone = Error::Device("the thread that prepares for a new size has died".into());
        self.stage = Some(Arc::new(making.thread.join().unwrap_or(Err(gone))?));
        self.start_afresh();
        Ok(())
    }

    fn start_afresh(&mut self) {
        self.row += 1;
        self.is_fresh = true;
    }

    /// Asks how the pictures ended that the card is done with, or waits for all of them.
    fn look_back(&mut self, waits: bool) -> Result<(), Error> {
        let mut result = Ok(());
        while let Some(run) = self.running.pop_front_if(|run| waits || run.is_over()) {
            let end = run.end();
            // If the pictures have started afresh since, it does not matter any more.
            if run.row == self.row && !matches!(end, Ok(false)) {
                // Something is lost, or the light has changed too much.
                self.start_afresh();
                result = end.map(|_| ());
            }
        }
        result
    }

    /// What is needed for pictures of these sizes, as soon as it is there.
    fn stage(&mut self, sizes: Sizes) -> Result<Option<Arc<Stage>>, Error> {
        let is_made = |making: &mut Making| making.thread.is_finished();
        if let Some(making) = self.making.take_if(is_made) {
            self.take_over(making)?;
        }
        if let Some(stage) = &self.stage
            && stage.sizes() == sizes
        {
            return Ok(Some(stage.clone()));
        }
        self.check(sizes)?;
        // It makes room for the next one.
        self.stage = None;
        if let Some(making) = &self.making {
            // If it has just stopped listening, we ask again after taking over what it has made.
            let _ = making.wishes.send(sizes);
        } else {
            self.making = Some(self.make(sizes)?);
        }
        Ok(None)
    }

    /// Prepares for `sizes` on a thread, or for the last ones that are wished for meanwhile. When
    /// somebody pulls at the corner of a window, there are many of them.
    fn make(&self, mut sizes: Sizes) -> Result<Making, Error> {
        let (device, metal) = (self.device.clone(), self.metal.clone());
        let programs = self.programs.clone();
        let (wishes, inbox) = mpsc::channel();
        let make = move || {
            loop {
                // This thread has no pool that Apple's code could leave its things in.
                let stage = autoreleasepool(|_| Stage::new(&device, &metal, &programs, sizes))?;
                match inbox.try_iter().last() {
                    Some(last) if last != sizes => sizes = last,
                    _ => return Ok(stage),
                }
            }
        };
        let thread = thread::Builder::new()
            .name("noise removal".into())
            .spawn(make)
            .map_err(|error| Error::Unsupported(error.to_string()))?;
        Ok(Making { wishes, thread })
    }

    /// Refuses sizes that Apple's code does not take. With some of them it ends the program.
    fn check(&self, [from, to]: Sizes) -> Result<(), Error> {
        for size in [from, to] {
            let sides = apple::SMALLEST..=LARGEST;
            if size.iter().any(|side| !sides.contains(side)) {
                return Err(Error::Size(size));
            }
        }
        let range = self.enlargement();
        let mut pairs = from.into_iter().zip(to);
        if pairs.any(|(from, to)| !range.contains(&(to as f32 / from as f32))) {
            return Err(Error::Enlargement { from, to });
        }
        Ok(())
    }
}

impl Drop for Moving {
    /// Waits for the card, which would otherwise lose the memory that it is working with.
    fn drop(&mut self) {
        // Whatever comes of it, there is nobody left to tell.
        let _ = self.wait();
    }
}
