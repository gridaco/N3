//! A thread of our own, so that the caller's never waits.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::mpsc::{self, Receiver, Sender, TryRecvError};
use std::thread::{self, JoinHandle};

use objc2::rc::{Retained, autoreleasepool};

use super::Quality;
use super::check::Check;
use super::intel::Intel;
use super::sheet::Sheet;
use super::watch::WatchedQueue;
use crate::Error;
use crate::metal::{self, Handed};

/// A painted picture that waits for its noise to be removed.
pub(super) struct Job {
    /// Color, surface color and normal. The result goes into the first.
    pub sheets: [Arc<Sheet>; 3],
    pub quality: Quality,
    /// The marks before the painting, and the look for them afterwards.
    pub marked: Handed,
    pub looked: Handed,
    pub check: Arc<Check>,
}

pub(super) struct Worker {
    /// Taken away to tell the thread that there will be no more.
    jobs: Option<Sender<Job>>,
    answers: Receiver<Result<(), Error>>,
    thread: Option<JoinHandle<()>>,
}

impl Worker {
    /// Waits until Intel's library is loaded.
    pub fn hire(folder: PathBuf, device: Retained<metal::Device>) -> Result<Self, Error> {
        let (jobs, inbox) = mpsc::channel::<Job>();
        let (outbox, answers) = mpsc::channel();
        let thread = thread::Builder::new()
            .name("noise removal".into())
            .spawn(move || {
                let mut desk = match Desk::set_up(&folder, &device) {
                    Ok(desk) => desk,
                    Err(error) => return drop(outbox.send(Err(error))),
                };
                let mut answer = Ok(());
                // Nobody listens any more, or nobody asks any more.
                while outbox.send(answer).is_ok()
                    && let Ok(job) = inbox.recv()
                {
                    answer = desk.remove_noise(&job);
                }
            })
            .map_err(|error| Error::Unsupported(error.to_string()))?;
        let mut worker = Self {
            jobs: Some(jobs),
            answers,
            thread: Some(thread),
        };
        worker.wait().map(|()| worker)
    }

    pub fn give(&self, job: Job) {
        // If the thread is gone, whoever asks for the answer hears of it.
        let _ = self.jobs.as_ref().map(|jobs| jobs.send(job));
    }

    /// The answer to the job that was given, if it is there.
    pub fn ask(&mut self) -> Option<Result<(), Error>> {
        match self.answers.try_recv() {
            Ok(answer) => Some(answer),
            Err(TryRecvError::Empty) => None,
            Err(TryRecvError::Disconnected) => Some(Err(gone())),
        }
    }

    pub fn wait(&mut self) -> Result<(), Error> {
        self.answers.recv().unwrap_or_else(|_| Err(gone()))
    }
}

fn gone() -> Error {
    Error::Intel("the thread that uses it has died".into())
}

impl Drop for Worker {
    /// Waits for the thread. A program that ends while the library is working can crash.
    fn drop(&mut self) {
        self.jobs = None;
        if let Some(thread) = self.thread.take() {
            // If it has died, there is nobody left to tell.
            let _ = thread.join();
        }
    }
}

/// What the thread works with.
pub(super) struct Desk {
    pub intel: Intel,
    /// Dropped after the library, which uses it.
    pub queue: WatchedQueue,
}

impl Desk {
    pub fn set_up(folder: &Path, device: &metal::Device) -> Result<Self, Error> {
        autoreleasepool(|_| {
            let queue = WatchedQueue::new(device)?;
            let intel = Intel::open(folder, device, queue.raw())?;
            Ok(Self { intel, queue })
        })
    }

    pub fn remove_noise(&mut self, job: &Job) -> Result<(), Error> {
        job.marked.end()?;
        job.looked.end()?;
        if !job.check.is_all_painted() {
            return Err(Error::NotPainted);
        }
        let [color, surface, normal] = &job.sheets;
        // This thread has no pool that Apple's code could leave its things in.
        let done = autoreleasepool(|_| {
            let done = self.intel.run([color, surface, normal], job.quality);
            // Also when the library complains, because the reason may be here.
            self.queue.end().and(done)
        });
        if done.is_err() {
            self.intel.forget();
        }
        done
    }
}
