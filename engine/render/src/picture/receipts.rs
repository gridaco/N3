use std::collections::VecDeque;
use std::time::{Duration, Instant};

use crate::Error;
use crate::gpu::{Gpu, Letter, Lost, Stopwatch, Times};

use super::pace::Load;

/// The slices the graphics card works on, and what it says about the finished ones.
///
/// The last pass of a slice writes its number down, and a [`Letter`] brings it. So nobody takes
/// a slice for done that the card has dropped.
#[derive(Debug)]
pub(super) struct Receipts {
    /// Where the shader writes the number, and how many broken samples it has seen.
    written: wgpu::Buffer,
    working: VecDeque<Working>,
    timing: VecDeque<Timing>,
    idle: Vec<Stopwatch>,
    serial: u32,
    broken: u32,
}

/// Matches `Receipt` in `paths.wgsl`.
#[derive(Debug, Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
#[repr(C)]
struct Written {
    serial: u32,
    broken: u32,
}

/// A slice the card has not confirmed yet.
#[derive(Debug)]
struct Working {
    ticket: Ticket,
    submission: wgpu::SubmissionIndex,
    submitted: Instant,
    receipt: Letter<Written>,
}

impl Working {
    /// What the last pass of the slice wrote, or `None` while the card has not got there.
    fn written(&self) -> Result<Option<Written>, Lost> {
        let written = self.receipt.open()?.map(|written| written[0]);
        match written {
            Some(written) if written.serial != self.ticket.serial => Err(Lost),
            _ => Ok(written),
        }
    }
}

/// A finished slice whose time is on its way.
#[derive(Debug)]
struct Timing {
    paths: u32,
    is_outdated: bool,
    /// From handing it in until it was done, including the wait for earlier work.
    at_most: Duration,
    stopwatch: Stopwatch,
    times: Option<Letter<Times>>,
}

/// What a slice carries from its start to its receipt.
#[derive(Debug)]
pub(crate) struct Ticket {
    pub serial: u32,
    pub paths: u32,
    pub stopwatch: Stopwatch,
    /// The picture shows something else by now.
    is_outdated: bool,
}

/// How long the card was busy with how many paths.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Measured {
    pub paths: u32,
    pub took: Duration,
    /// The picture shows something else by now.
    pub is_outdated: bool,
}

impl Receipts {
    pub fn new(gpu: &Gpu) -> Self {
        Self {
            written: gpu.device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("receipt"),
                size: size_of::<Written>() as u64,
                usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC,
                mapped_at_creation: false,
            }),
            working: VecDeque::new(),
            timing: VecDeque::new(),
            idle: Vec::new(),
            serial: 0,
            broken: 0,
        }
    }

    pub fn written(&self) -> &wgpu::Buffer {
        &self.written
    }

    /// What the card has to do.
    pub fn load(&self) -> Load {
        Load {
            slices: self.working.len(),
            paths: self.working.iter().map(|slice| slice.ticket.paths).sum(),
        }
    }

    pub fn oldest(&self) -> Option<wgpu::SubmissionIndex> {
        self.working.front().map(|slice| slice.submission.clone())
    }

    pub fn broken_samples(&self) -> u32 {
        self.broken
    }

    pub fn next_ticket(&mut self, gpu: &Gpu, paths: u32) -> Ticket {
        self.serial = self.serial.wrapping_add(1);
        Ticket {
            serial: self.serial,
            paths,
            stopwatch: self.idle.pop().unwrap_or_else(|| Stopwatch::new(gpu)),
            is_outdated: false,
        }
    }

    /// Something else is drawn from now on.
    pub fn outdate(&mut self) {
        for slice in &mut self.working {
            slice.ticket.is_outdated = true;
        }
        for slice in &mut self.timing {
            slice.is_outdated = true;
        }
    }

    /// Stops waiting for anything.
    pub fn forget(&mut self) {
        self.working.clear();
        self.timing.clear();
    }

    /// Ends the slice's command list, hands it in and starts waiting for its receipt.
    pub fn submit(
        &mut self,
        gpu: &Gpu,
        mut encoder: wgpu::CommandEncoder,
        ticket: Ticket,
    ) -> Result<(), Error> {
        let all = 0..self.written.size();
        let receipt = Letter::send(&gpu.device, &mut encoder, &self.written, all);
        let submission = gpu.submit(encoder)?;
        self.working.push_back(Working {
            ticket,
            submission,
            submitted: Instant::now(),
            receipt,
        });
        Ok(())
    }

    /// Whether a slice is known to be lost. That is certain for all that were handed in before
    /// something else that has arrived.
    pub fn check(&self, gpu: &Gpu) -> Result<(), Error> {
        if self.working.iter().any(|slice| slice.written().is_err()) {
            return Err(gpu.why_work_is_lost());
        }
        Ok(())
    }

    /// Takes in everything that has arrived, and returns the times that are now known.
    pub fn collect(&mut self, gpu: &Gpu) -> Result<Vec<Measured>, Error> {
        while let Some(oldest) = self.working.front() {
            let written = oldest.written();
            let Some(written) = written.map_err(|Lost| gpu.why_work_is_lost())? else {
                break;
            };
            let done = self.working.pop_front().expect("there is an oldest one");
            self.broken = written.broken;
            let Ticket {
                paths,
                stopwatch,
                is_outdated,
                ..
            } = done.ticket;
            self.timing.push_back(Timing {
                paths,
                is_outdated,
                at_most: done.submitted.elapsed(),
                times: stopwatch.read(gpu),
                stopwatch,
            });
        }
        let mut measured = Vec::new();
        while let Some(oldest) = self.timing.front() {
            let took = match oldest.times.as_ref().map(Letter::open) {
                Some(Ok(Some(times))) => Stopwatch::between(gpu, times[0]),
                Some(Ok(None)) => break,
                // The slice itself is done, so nothing is wrong with the picture.
                Some(Err(Lost)) | None => None,
            };
            let timing = self.timing.pop_front().expect("there is an oldest one");
            measured.push(Measured {
                paths: timing.paths,
                // Without a time from the card, the longest it can have been. That errs
                // on the careful side: slices stay smaller than they could be.
                took: took.map_or(timing.at_most, |took| took.min(timing.at_most)),
                is_outdated: timing.is_outdated,
            });
            self.idle.push(timing.stopwatch);
        }
        Ok(measured)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gpu::testing::test_gpu;

    /// The last pass of a slice writes its number down. Here nothing does, as if the card
    /// had dropped the work.
    #[test]
    fn lost_work_is_noticed_and_then_forgotten() {
        let gpu = test_gpu();
        let mut receipts = Receipts::new(&gpu);
        let encoder = gpu.device.create_command_encoder(&Default::default());
        let ticket = receipts.next_ticket(&gpu, 64);
        receipts.submit(&gpu, encoder, ticket).unwrap();
        assert_eq!(receipts.load().paths, 64);
        assert!(receipts.check(&gpu).is_ok(), "nobody knows yet");
        let everything = wgpu::PollType::wait_indefinitely();
        gpu.device.poll(everything).unwrap();
        assert!(matches!(receipts.check(&gpu), Err(Error::LostWork)));
        assert!(matches!(receipts.collect(&gpu), Err(Error::LostWork)));
        receipts.forget();
        assert_eq!(receipts.load(), Load::default());
        assert_eq!(receipts.collect(&gpu).unwrap(), []);
    }
}
