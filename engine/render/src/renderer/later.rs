//! Programs that take long to make, and only when somebody needs them.

use std::sync::mpsc::{Receiver, TryRecvError, channel};

use crate::Error;
use crate::gpu::Gpu;

/// Something that takes about a second to make, so another thread does it.
#[derive(Debug)]
pub(super) enum Later<T> {
    /// Nobody has asked for it.
    Missing,
    Coming(Receiver<Result<T, Error>>),
    Ready(T),
}

impl<T: Send + 'static> Later<T> {
    /// Has it made, if nobody has asked for it before.
    pub fn start(&mut self, gpu: &Gpu, make: impl FnOnce() -> T + Send + 'static) {
        if !matches!(self, Self::Missing) {
            return;
        }
        let (done, coming) = channel();
        let gpu = gpu.clone();
        std::thread::spawn(move || {
            let made = gpu.checked("the programs for materials", make);
            // Nobody is listening when the renderer is gone.
            let _ = done.send(made);
        });
        *self = Self::Coming(coming);
    }

    /// Takes over what the other thread has made. Waits for it when told to. After an error
    /// it can be asked for again.
    pub fn receive(&mut self, wait: bool) -> Result<(), Error> {
        let Self::Coming(coming) = self else {
            return Ok(());
        };
        let made = if wait {
            coming.recv().map_err(|_| TryRecvError::Disconnected)
        } else {
            coming.try_recv()
        };
        let made = match made {
            Ok(made) => made,
            Err(TryRecvError::Empty) => return Ok(()),
            Err(TryRecvError::Disconnected) => {
                let what = "a program for materials could not be made";
                Err(Error::Device(what.into()))
            }
        };
        *self = Self::Missing;
        *self = Self::Ready(made?);
        Ok(())
    }

    pub fn get(&self) -> Option<&T> {
        match self {
            Self::Ready(made) => Some(made),
            _ => None,
        }
    }
}
