use std::path::Path;

use n3_denoise::{Error, Quality, Still};
use n3_render::{Picture, Renderer};

use crate::clean::paint;

/// Takes the noise out of finished pictures, one after the other, with Intel's noise remover. It
/// waits for each of them, for example to make a film.
pub struct Cleaner {
    still: Still,
}

/// The card loses work when any program makes the system restart it. When that happens more often
/// to the same picture, there is another reason.
const MOST_LOSSES: u32 = 3;

impl Cleaner {
    /// `intel` is the folder with Intel's library, such as
    /// [`CleanPicture::intel`](crate::CleanPicture::intel).
    pub fn new(device: &wgpu::Device, queue: &wgpu::Queue, intel: &Path) -> Result<Self, Error> {
        Ok(Self {
            still: Still::open(device, queue, intel)?,
        })
    }

    /// The same picture without noise, in linear light. It stays what it is until the next one is
    /// asked for.
    ///
    /// # Panics
    ///
    /// If the picture does not [keep](Picture::set_guides)
    /// [what this needs](n3_render::Guides::Still).
    pub fn clean(
        &mut self,
        renderer: &mut Renderer,
        picture: &Picture,
    ) -> Result<wgpu::Texture, Error> {
        let mut losses = 0;
        loop {
            match self.try_to_clean(renderer, picture) {
                Err(Error::LostWork | Error::NotPainted) if losses < MOST_LOSSES => losses += 1,
                done => return done,
            }
        }
    }

    fn try_to_clean(
        &mut self,
        renderer: &mut Renderer,
        picture: &Picture,
    ) -> Result<wgpu::Texture, Error> {
        let size = picture.size().into();
        let painting = |layer, encoder: &mut _, target: &_, format| {
            paint(renderer, picture, layer, encoder, target, format);
        };
        self.still.start(size, Quality::High, painting)?;
        let clean = self.still.wait()?;
        Ok(clean.expect("it was just started").clone())
    }
}
