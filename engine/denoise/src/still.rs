mod check;
mod intel;
mod sheet;
#[cfg(test)]
mod tests;
mod watch;
mod worker;

use std::path::Path;
use std::sync::Arc;

use objc2::rc::Retained;

use self::check::Check;
use self::sheet::{Grain, Sheet};
use self::worker::{Job, Worker};
use crate::{Error, Layer, metal};

/// Takes the noise out of a picture that stands still, with Intel's Open Image Denoise.
///
/// It looks at one picture at a time and knows nothing of the one before, so a row of its
/// pictures flickers a little.
///
/// A thread of its own does the waiting, and the card works in a queue of its own. So the
/// caller can go on drawing.
pub struct Still {
    device: wgpu::Device,
    queue: wgpu::Queue,
    metal: Retained<metal::Device>,
    check: Arc<Check>,
    worker: Worker,
    state: State,
    /// The last clean picture, which the caller may be showing.
    shown: Option<Arc<Sheet>>,
    /// The picture that is worked on, or the memory for the next one.
    color: Option<Arc<Sheet>>,
    surface: Option<Arc<Sheet>>,
    normal: Option<Arc<Sheet>>,
}

enum State {
    Idle,
    Working,
    Finished(Result<(), Error>),
}

/// How much care to take.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Quality {
    /// For pictures that are soon replaced by better ones.
    Fast,
    /// Closer to the right picture, for four to five times the work.
    High,
}

/// No texture of a Mac is wider or higher.
const LARGEST: u32 = 16384;

impl Still {
    /// Where `get_intel.py` puts the library, from the root of this repository.
    pub const FOLDER: &str = ".cache/engine/oidn/2.5.1";

    /// Loads the library from `folder`. This is the only call besides [`Self::wait`] that
    /// takes its time.
    pub fn open(device: &wgpu::Device, queue: &wgpu::Queue, folder: &Path) -> Result<Self, Error> {
        let metal = metal::device_of(device)?;
        Ok(Self {
            device: device.clone(),
            queue: queue.clone(),
            check: Arc::new(Check::new(&metal)?),
            worker: Worker::hire(folder.into(), metal.clone())?,
            metal,
            state: State::Idle,
            shown: None,
            color: None,
            surface: None,
            normal: None,
        })
    }

    /// Lets the caller paint a picture, and starts taking the noise out of it.
    ///
    /// `paint` is called at once, for [`Layer::Color`], [`Layer::SurfaceColor`] and
    /// [`Layer::Normal`]. It records commands that cover all of the view. Its format is a
    /// float format with four parts.
    ///
    /// Fails with [`Error::Busy`] while the picture before is not finished.
    pub fn start(
        &mut self,
        size: [u32; 2],
        quality: Quality,
        paint: impl FnMut(Layer, &mut wgpu::CommandEncoder, &wgpu::TextureView, wgpu::TextureFormat),
    ) -> Result<(), Error> {
        if self.is_busy() {
            return Err(Error::Busy);
        }
        let job = self.paint(size, quality, paint)?;
        self.worker.give(job);
        self.state = State::Working;
        Ok(())
    }

    /// Everything that happens in the caller's queue.
    fn paint(
        &mut self,
        size: [u32; 2],
        quality: Quality,
        mut paint: impl FnMut(Layer, &mut wgpu::CommandEncoder, &wgpu::TextureView, wgpu::TextureFormat),
    ) -> Result<Job, Error> {
        if size.iter().any(|side| !(1..=LARGEST).contains(side)) {
            return Err(Error::Size(size));
        }
        let color = self.sheet(size, Layer::Color)?;
        let surface = self.sheet(size, Layer::SurfaceColor)?;
        let normal = self.sheet(size, Layer::Normal)?;
        let sheets = [&*color, &*surface, &*normal];

        let encoder = || {
            self.device
                .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                    label: Some("picture with noise"),
                })
        };
        let (marked, looked) = self.checked(|| {
            // What Metal records itself and what wgpu records must not share an encoder.
            let (mut before, mut painting, mut after) = (encoder(), encoder(), encoder());
            let (marked, ()) = metal::record(&mut before, |commands| {
                self.check.mark(commands, sheets);
            })?;
            for (layer, sheet) in [Layer::Color, Layer::SurfaceColor, Layer::Normal]
                .into_iter()
                .zip(sheets)
            {
                paint(layer, &mut painting, &sheet.view, sheet.texture.format());
            }
            let (looked, ()) = metal::record(&mut after, |commands| {
                self.check.look(commands, sheets);
            })?;
            self.queue
                .submit([before.finish(), painting.finish(), after.finish()])
                .ok_or(Error::DeviceLost)?;
            Ok((marked, looked))
        })?;
        Ok(Job {
            sheets: [color, surface, normal],
            quality,
            marked,
            looked,
            check: self.check.clone(),
        })
    }

    /// Whether [`Self::start`] would have to wait.
    pub fn is_busy(&mut self) -> bool {
        if matches!(self.state, State::Working)
            && let Some(answer) = self.worker.ask()
        {
            self.state = State::Finished(answer);
        }
        matches!(self.state, State::Working)
    }

    /// The clean picture, once for each start. Until then, and afterwards, there is `None`.
    ///
    /// It stays what it is until this hands out the next one, so the caller can go on
    /// showing it in the meantime. Its format is [`wgpu::TextureFormat::Rgba32Float`], which
    /// most devices do not filter.
    ///
    /// After an error the picture is lost. The next one can be started.
    pub fn finished(&mut self) -> Result<Option<&wgpu::Texture>, Error> {
        if self.is_busy() {
            return Ok(None);
        }
        match std::mem::replace(&mut self.state, State::Idle) {
            State::Finished(answer) => answer?,
            State::Idle | State::Working => return Ok(None),
        }
        std::mem::swap(&mut self.shown, &mut self.color);
        Ok(self.shown.as_ref().map(|sheet| &sheet.texture))
    }

    /// Like [`Self::finished`], but waits for the picture that was started.
    pub fn wait(&mut self) -> Result<Option<&wgpu::Texture>, Error> {
        if self.is_busy() {
            self.state = State::Finished(self.worker.wait());
        }
        self.finished()
    }

    /// The memory for a layer. It is used again as long as the size stays the same.
    fn sheet(&mut self, size: [u32; 2], layer: Layer) -> Result<Arc<Sheet>, Error> {
        let (place, grain) = match layer {
            Layer::Color => (&mut self.color, Grain::Fine),
            Layer::SurfaceColor => (&mut self.surface, Grain::Coarse),
            _ => (&mut self.normal, Grain::Coarse),
        };
        if let Some(sheet) = place
            && sheet.size() == size
        {
            return Ok(sheet.clone());
        }
        // The old one makes room first.
        *place = None;
        let sheet = Arc::new(Sheet::new(&self.device, &self.metal, size, grain)?);
        Ok(place.insert(sheet).clone())
    }

    /// Runs `make`, and turns what the device says against it into an error.
    fn checked<T>(&self, make: impl FnOnce() -> Result<T, Error>) -> Result<T, Error> {
        let memory = self.device.push_error_scope(wgpu::ErrorFilter::OutOfMemory);
        let validation = self.device.push_error_scope(wgpu::ErrorFilter::Validation);
        let made = make();
        let refused = pollster::block_on(validation.pop());
        let full = pollster::block_on(memory.pop());
        match (refused, full) {
            (Some(error), _) => Err(Error::Device(error.to_string())),
            (None, Some(_)) => Err(Error::OutOfMemory {
                what: "the picture",
            }),
            (None, None) => made,
        }
    }
}
