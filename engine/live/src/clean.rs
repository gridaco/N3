use std::collections::HashMap;
use std::fmt;
use std::path::{Path, PathBuf};
use std::time::Duration;

use n3_denoise::{Frame, Layer, Moving, Optics, Quality, Still};
use n3_render::{Error, Guide, Guides, LivePicture, Picture, Projection, Renderer, Scene};
use wgpu::util::TextureBlitter;

/// A [`LivePicture`] whose noise is taken out before anybody sees it.
///
/// While things move, Apple's noise remover makes a large picture of every small one. It
/// remembers the pictures before, so they hardly flicker. When things stand still, Intel's takes
/// over as soon as the large picture has a few samples, and again whenever it has twice as many.
/// Nobody waits for that: until a clean picture is there, the one before stays.
///
/// The clean picture stays to the end. Measured in three rooms, one plain, one full of shiny things
/// and one with fine patterns: with up to 1,000 samples it is closer to the right one than the
/// large picture itself, and with 4,000 as close.
///
/// One of the two may be missing, or both. Then the pictures keep their noise that it would have
/// been for.
pub struct CleanPicture {
    device: wgpu::Device,
    queue: wgpu::Queue,
    /// The folder with Intel's library.
    intel: PathBuf,
    live: LivePicture,
    moving: Remover<Moving>,
    still: Remover<Still>,
    /// The edition of the last small picture that was there.
    quick: Option<u64>,
    /// What Intel's got last, if that still matters.
    given: Option<State>,
    shown: Shown,
    shows_noise: bool,
    blitters: HashMap<wgpu::TextureFormat, TextureBlitter>,
}

/// What the large picture was at some moment.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct State {
    edition: u64,
    samples: u32,
}

enum Shown {
    /// The live picture's best one, as it is. When it `waits`, a clean one of the last small
    /// picture may still take its place.
    Noisy { waits: bool },
    /// Made from the last small picture.
    Moving(wgpu::TextureView),
    /// Made from the large picture when it was in this state.
    Still(wgpu::TextureView, State),
}

/// A noise remover, or why there is none.
struct Remover<T> {
    tool: Result<T, n3_denoise::Error>,
    /// Grows with each loss, and shrinks with everything that goes well.
    trouble: u32,
}

/// With fewer samples, the last picture from when things moved is as good.
const FIRST: u32 = 4;

/// From here on it is worth it to take more care than speed.
const CAREFUL: u32 = 32;

/// Without Intel's, the large picture needs that many to be better than the last one from when
/// things moved.
const ALONE: u32 = 32;

/// The card loses work when any program makes the system restart it. So a noise remover may fail
/// now and then, but not four times in a row.
const MOST_TROUBLE: u32 = 6;

impl<T> Remover<T> {
    fn new(tool: Result<T, n3_denoise::Error>) -> Self {
        Self { tool, trouble: 0 }
    }

    fn went_well(&mut self) {
        self.trouble = self.trouble.saturating_sub(1);
    }

    /// Lost work can be repeated. Everything else would only happen again. Without the device
    /// nothing works any more, so the caller has to hear of that.
    fn failed(&mut self, error: n3_denoise::Error) -> Result<(), Error> {
        match error {
            n3_denoise::Error::DeviceLost => return Err(Error::DeviceLost),
            // The card had given up a part of our own picture.
            n3_denoise::Error::NotPainted => return Ok(()),
            _ => self.trouble += 2,
        }
        if self.trouble > MOST_TROUBLE || !matches!(error, n3_denoise::Error::LostWork) {
            self.tool = Err(error);
        }
        Ok(())
    }
}

impl fmt::Debug for CleanPicture {
    fn fmt(&self, out: &mut fmt::Formatter) -> fmt::Result {
        let mut out = out.debug_struct("CleanPicture");
        out.field("live", &self.live).finish_non_exhaustive()
    }
}

impl CleanPicture {
    /// Where `just engine setup` puts Intel's library.
    pub fn intel() -> PathBuf {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        root.join(Still::FOLDER)
    }

    /// `intel` is the folder with Intel's library.
    ///
    /// Without that, or on a computer that cannot do it, this does not fail. Then
    /// [`Self::problems`] says what is missing.
    pub fn new(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        live: LivePicture,
        intel: &Path,
    ) -> Result<Self, Error> {
        let mut clean = Self {
            device: device.clone(),
            queue: queue.clone(),
            intel: intel.to_owned(),
            live,
            moving: Remover::new(Moving::new(device, queue)),
            still: Remover::new(Still::open(device, queue, intel)),
            quick: None,
            given: None,
            shown: Shown::Noisy { waits: false },
            shows_noise: false,
            blitters: HashMap::new(),
        };
        clean.prepare()?;
        Ok(clean)
    }

    /// Goes on with another picture, for example one of another size. What is shown stays until
    /// that has something new.
    pub fn go_on_with(&mut self, live: LivePicture) -> Result<(), Error> {
        self.live = live;
        self.quick = None;
        // What was too large before may fit now.
        if self.moving.tool.is_err() {
            self.moving = Remover::new(Moving::new(&self.device, &self.queue));
        }
        if self.still.tool.is_err() {
            self.still = Remover::new(Still::open(&self.device, &self.queue, &self.intel));
        }
        self.prepare()
    }

    /// Apple's needs a moment before the first picture.
    fn prepare(&mut self) -> Result<(), Error> {
        let sizes = [self.live.quick_size(), self.live.size()].map(Into::into);
        if let Ok(moving) = &mut self.moving.tool
            && let Err(error) = moving.prepare(sizes[0], sizes[1])
        {
            self.moving.failed(error)?;
        }
        self.keep_guides()
    }

    /// Those that the noise removers ask for.
    fn keep_guides(&mut self) -> Result<(), Error> {
        let quick = match self.moving.tool {
            Ok(_) => Guides::Moving,
            Err(_) => Guides::None,
        };
        let full = match self.still.tool {
            Ok(_) => Guides::Still,
            Err(_) => Guides::None,
        };
        self.live.keep_guides(quick, full)?;
        self.live.use_optical_guides(quick == Guides::Moving);
        Ok(())
    }

    /// Why some pictures keep their noise or miss some light, if they do. Each is a sentence.
    pub fn problems(&self) -> impl Iterator<Item = String> {
        let moving = self.moving.tool.as_ref().err();
        let still = self.still.tool.as_ref().err();
        let problem = |what, error: Option<&n3_denoise::Error>| {
            error.map(|error| format!("{what} keep their noise: {error}."))
        };
        let broken = self.live.broken_samples();
        let missing = (broken > 0).then(|| {
            format!("Some light is missing: {broken} samples went wrong and are left out.")
        });
        [
            problem("Pictures in motion", moving),
            problem("Pictures that stand still", still),
            missing,
        ]
        .into_iter()
        .flatten()
    }

    /// Whether to paint what the renderer has, with its noise. The noise removers go on, so the
    /// clean picture is back as soon as somebody asks for it.
    pub fn show_noise(&mut self, yes: bool) {
        self.shows_noise = yes;
    }

    /// The picture behind what is shown, for everything but its colors.
    pub fn live(&self) -> &LivePicture {
        &self.live
    }

    /// For cameras and settings. It has to be [advanced](Self::advance) through this one.
    pub fn live_mut(&mut self) -> &mut LivePicture {
        &mut self.live
    }

    /// Whether so many samples are in what is shown, and all materials look the way they should.
    pub fn is_finished(&self, samples: u32) -> bool {
        let Some(full) = self.live.full() else {
            return false;
        };
        let shown = match &self.shown {
            // The large picture also starts over by itself, when a material is ready.
            Shown::Still(_, state) if state.edition == full.edition() => state.samples,
            Shown::Noisy { .. } if self.still.tool.is_err() => full.samples(),
            _ => 0,
        };
        shown >= samples && !full.is_provisional()
    }

    /// Like [`LivePicture::advance`]. It never waits for a noise remover.
    pub fn advance(
        &mut self,
        renderer: &mut Renderer,
        scene: &mut Scene,
        budget: Duration,
    ) -> Result<(), Error> {
        self.live.advance(renderer, scene, budget)?;
        self.clean_quick(renderer)?;
        self.take_still()?;
        self.give_full(renderer)
    }

    /// Takes the noise out of each small picture as soon as it is there.
    fn clean_quick(&mut self, renderer: &mut Renderer) -> Result<(), Error> {
        let Some(quick) = self.live.quick() else {
            return Ok(());
        };
        let before = self.quick.replace(quick.edition());
        if before != self.quick {
            // Whatever is shown is of an older world.
            self.shown = Shown::Noisy { waits: true };
        }
        let (Ok(moving), Shown::Noisy { waits: true }) = (&mut self.moving.tool, &self.shown)
        else {
            return Ok(());
        };
        let frame = Frame {
            from: quick.size().into(),
            to: self.live.size().into(),
            place_in_pixel: quick.place_in_pixel().unwrap_or_default().into(),
            is_cut: before.is_none(),
        };
        let mut paint =
            |layer, encoder: &mut wgpu::CommandEncoder, target: &wgpu::TextureView, format| {
                paint(renderer, quick, layer, encoder, target, format);
            };
        // Use the camera that produced these pixels. The caller may already be
        // asking for the next one, with a different lens.
        let optics = optics_of(quick);
        let clean = match moving.next_with_optics(frame, optics, &mut paint) {
            // That was about an earlier picture, and this one is not painted yet.
            Err(n3_denoise::Error::NotPainted) => {
                moving.next_with_optics(frame, optics, &mut paint)
            }
            clean => clean,
        };
        match clean {
            Ok(Some(clean)) => {
                self.shown = Shown::Moving(clean.create_view(&Default::default()));
                self.moving.went_well();
                Ok(())
            }
            // It still prepares. The next call comes soon.
            Ok(None) => Ok(()),
            // The next call tries again, unless that is no use.
            Err(error) => {
                self.moving.failed(error)?;
                self.keep_guides()
            }
        }
    }

    /// Shows the next clean picture of the large one as soon as it is there.
    fn take_still(&mut self) -> Result<(), Error> {
        let Ok(still) = &mut self.still.tool else {
            return Ok(());
        };
        let clean = match still.finished() {
            Ok(None) => return Ok(()),
            Ok(Some(clean)) => clean.create_view(&Default::default()),
            Err(error) => return self.still_failed(error),
        };
        self.still.went_well();
        // The large picture may be gone since then, or show something else. But an older clean one
        // has to go now, because the next one is painted over it.
        let edition = self.live.full().map(Picture::edition);
        let is_newer = matches!(self.shown, Shown::Still(..));
        let wanted = |given: &State| is_newer || Some(given.edition) == edition;
        if let Some(state) = self.given.filter(wanted) {
            self.shown = Shown::Still(clean, state);
        }
        Ok(())
    }

    /// Hands the large picture to Intel's noise remover when that is worth it.
    fn give_full(&mut self, renderer: &mut Renderer) -> Result<(), Error> {
        let Some(full) = self.live.full() else {
            return Ok(());
        };
        let state = State {
            edition: full.edition(),
            samples: full.samples(),
        };
        let Ok(still) = &mut self.still.tool else {
            if state.samples >= ALONE {
                self.shown = Shown::Noisy { waits: false };
            }
            return Ok(());
        };
        let wanted = match self.given {
            Some(given) if given.edition == state.edition => {
                (given.samples + 1).next_power_of_two()
            }
            _ => FIRST,
        };
        if state.samples < wanted || still.is_busy() {
            return Ok(());
        }
        let size = full.size().into();
        let quality = quality_for(state.samples);
        let started = still.start(size, quality, |layer, encoder, target, format| {
            paint(renderer, full, layer, encoder, target, format);
        });
        match started {
            Ok(()) => {
                self.given = Some(state);
                Ok(())
            }
            Err(error) => self.still_failed(error),
        }
    }

    fn still_failed(&mut self, error: n3_denoise::Error) -> Result<(), Error> {
        // It gets the same picture again.
        self.given = None;
        self.still.failed(error)?;
        self.keep_guides()
    }

    /// Paints the best picture there is over all of the target, which should have the size of
    /// the picture. False: there is nothing new, and the caller should keep showing what it has.
    ///
    /// The MetalFX picture in motion is opaque. For a transparent layer, take the picture
    /// from [`Self::live`] and use [`Renderer::paint`] or [`Renderer::paint_layer`] directly.
    pub fn paint(
        &mut self,
        renderer: &mut Renderer,
        encoder: &mut wgpu::CommandEncoder,
        target: &wgpu::TextureView,
        format: wgpu::TextureFormat,
    ) -> bool {
        let clean = match &self.shown {
            Shown::Moving(clean) | Shown::Still(clean, _) if !self.shows_noise => clean,
            _ => {
                let Some(best) = self.live.best() else {
                    return false;
                };
                renderer.paint(best, encoder, target, format);
                return true;
            }
        };
        let device = &self.device;
        let blitter = self.blitters.entry(format);
        let blitter = blitter.or_insert_with(|| TextureBlitter::new(device, format));
        blitter.copy(device, encoder, clean, target);
        true
    }
}

/// How much care is worth it for a picture with so many samples.
fn quality_for(samples: u32) -> Quality {
    if samples < CAREFUL {
        Quality::Fast
    } else {
        Quality::High
    }
}

fn optics_of(picture: &Picture) -> Optics {
    if !picture.uses_optical_guides() {
        return Optics::Surface;
    }
    let camera = picture.camera();
    if let Some(lens) = camera.lens
        && lens.radius > 0.0
        && camera.projection == Projection::Perspective
    {
        let window = (camera.window_high - camera.window_low).abs();
        let scale = picture.size().as_vec2() / window * lens.radius;
        Optics::Lens {
            scale: scale.to_array(),
            focus: lens.focus,
        }
    } else {
        Optics::Through
    }
}

/// Paints what a noise remover asks for.
pub fn paint(
    renderer: &mut Renderer,
    picture: &Picture,
    layer: Layer,
    encoder: &mut wgpu::CommandEncoder,
    target: &wgpu::TextureView,
    format: wgpu::TextureFormat,
) {
    let guide = match layer {
        Layer::Color => return renderer.paint(picture, encoder, target, format),
        Layer::SurfaceColor => Guide::SurfaceColor,
        Layer::MirrorColor => Guide::MirrorColor,
        Layer::Normal => Guide::Normal,
        Layer::Roughness => Guide::Roughness,
        Layer::Depth => Guide::Depth,
        Layer::Motion => Guide::Motion,
    };
    renderer.paint_guide(picture, guide, encoder, target, format);
}

#[cfg(test)]
mod tests;
