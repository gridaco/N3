use std::ptr::NonNull;

use objc2::rc::Retained;
use objc2_metal::MTLComputeCommandEncoder;

use super::levels;
use super::stage::Stage;
use super::{History, Settings};
use crate::Error;
use crate::metal;

/// Spreads the light a little before the scaler gets to see it.
///
/// The scaler thinks of colors as a screen shows them. There, a lot of light in a few pixels is
/// worth less than the same light in all of them, so it swallows some of what is noisy. It also
/// keeps old light for too long where noise hides that the light has changed.
///
/// Only light is spread, and only over the same surface. The colors, edges and mirrors of the
/// scene stay as sharp as they are.
pub(super) struct Calm {
    polish: Retained<metal::Program>,
    lift: Retained<metal::Program>,
    judge: Retained<metal::Program>,
    accumulate: Retained<metal::Program>,
    spread: Retained<metal::Program>,
    lay: Retained<metal::Program>,
}

/// How far apart the pixels are that come together, one time after the other.
const STEPS: [i32; 3] = [1, 2, 4];
/// Reflections and caustics can have very few samples even on a large, flat surface.
const THROUGH: [i32; 5] = [1, 2, 4, 8, 16];
const LENS: [i32; 6] = [1, 2, 4, 8, 16, 24];

const SOURCE: &str = include_str!("calm.metal");

impl Calm {
    pub fn new(device: &metal::Device) -> Result<Self, Error> {
        let source = [levels::SOURCE, SOURCE].concat();
        let program = metal::compile(device, &source)?;
        Ok(Self {
            polish: program("polish")?,
            lift: program("lift")?,
            judge: program("judge")?,
            accumulate: program("accumulate")?,
            spread: program("spread")?,
            lay: program("lay")?,
        })
    }

    /// Multiplies the light with the scale, and spreads it. The layers and the levels have to be
    /// at their places.
    pub fn work(&self, pass: &metal::Pass, stage: &Stage, settings: Settings, history: History) {
        let through = settings.axes[0] > 0.0;
        let painted = stage.from.map(|side| side as usize);
        let [mut last, mut next] = [&stage.light[0], &stage.light[1]];
        let mut run = |program| {
            // SAFETY: these are the textures that the programs name.
            unsafe {
                pass.setTexture_atIndex(Some(last), 7);
                pass.setTexture_atIndex(Some(next), 8);
            }
            metal::dispatch(pass, program, painted);
            (last, next) = (next, last);
        };
        if through {
            run(&self.polish);
        }
        run(&self.lift);
        run(&self.judge);
        if through {
            let [dx, dy] = history.change;
            let change = [dx, dy, if history.fresh { 1.0 } else { 0.0 }, 0.0];
            // SAFETY: one float4 and two pairs of half-float images, as in
            // accumulate. Reads and writes always go to different textures.
            unsafe {
                pass.setBytes_length_atIndex(
                    NonNull::from(&change).cast(),
                    size_of_val(&change),
                    5,
                );
                for i in 0..2 {
                    pass.setTexture_atIndex(Some(&stage.history[history.read][i]), 11 + i);
                    pass.setTexture_atIndex(Some(&stage.history[1 - history.read][i]), 13 + i);
                }
            }
            run(&self.accumulate);
        }
        let steps: &[i32] = if settings.scale > 0.0 {
            &LENS
        } else if through {
            &THROUGH
        } else {
            &STEPS
        };
        for &step in steps {
            // SAFETY: the program wants a number at this place, and it is copied.
            unsafe { pass.setBytes_length_atIndex(NonNull::from(&step).cast(), 4, 2) };
            run(&self.spread);
        }
        run(&self.lay);
    }
}
