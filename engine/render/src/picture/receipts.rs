use std::collections::VecDeque;
use std::mem::offset_of;
use std::time::{Duration, Instant};

use crate::Error;
use crate::gpu::{Gpu, Letter, Lost, Stopwatch, Times};

use super::Part;
use super::pace::{Load, Toll};

/// The slices the graphics card works on, and what it says about the finished ones.
///
/// The last pass of a slice writes its number down, and a [`Letter`] brings it. So nobody takes
/// a slice for done that the card has dropped.
#[derive(Debug)]
pub(super) struct Receipts {
    /// Where the shader writes the number, and what else there is to say.
    written: wgpu::Buffer,
    working: VecDeque<Working>,
    timing: VecDeque<Timing>,
    idle: Vec<Stopwatch>,
    serial: u32,
    broken: u32,
    /// How many slices the card has given up, as far as known.
    given_up: u32,
}

/// `NOT_STARTED` in `paths.wgsl`.
const NOT_STARTED: u32 = u32::MAX;

/// Matches `Receipt` in `paths.wgsl`.
#[derive(Debug, Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
#[repr(C)]
struct Written {
    begun_cells: u32,
    serial: u32,
    broken: u32,
    work: u32,
    waited: u32,
    given_up: u32,
}

impl Written {
    /// What became of the slice that wrote this.
    fn outcome(&self, ticket: &Ticket) -> Outcome {
        if self.work == NOT_STARTED {
            Outcome::NotStarted
        } else if self.given_up != ticket.given_up {
            Outcome::GivenUp
        } else {
            Outcome::Drawn
        }
    }
}

/// A slice the card has not confirmed yet.
#[derive(Debug)]
struct Working {
    ticket: Ticket,
    passes: u32,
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
    toll: Toll,
    /// From handing it in until it was done, including the wait for earlier work.
    at_most: Duration,
    stopwatch: Stopwatch,
    times: Option<Letter<Times>>,
}

/// What a slice carries from its start to its receipt.
#[derive(Debug)]
pub(crate) struct Ticket {
    pub serial: u32,
    pub part: Part,
    /// The card gives the slice up when it counts more work than this.
    pub most_work: u32,
    /// How many the card had given up before, as far as known.
    pub given_up: u32,
    pub stopwatch: Stopwatch,
    /// The picture shows something else by now.
    is_outdated: bool,
}

/// A slice that has come to its end.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Done {
    pub part: Part,
    pub toll: Toll,
    pub outcome: Outcome,
    /// The picture shows something else by now.
    pub is_outdated: bool,
}

/// What became of a slice.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Outcome {
    /// It is in the picture.
    Drawn,
    /// It was too much work, and nothing of it is in the picture.
    GivenUp,
    /// So was one before it, which nobody knew yet when this one was handed in.
    NotStarted,
}

/// How long the card was busy with a slice.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Timed {
    pub toll: Toll,
    pub took: Duration,
}

impl Receipts {
    pub fn new(gpu: &Gpu) -> Self {
        Self {
            written: gpu.device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("receipt"),
                size: size_of::<Written>() as u64,
                usage: wgpu::BufferUsages::STORAGE
                    | wgpu::BufferUsages::COPY_SRC
                    | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            }),
            working: VecDeque::new(),
            timing: VecDeque::new(),
            idle: Vec::new(),
            serial: 0,
            broken: 0,
            given_up: 0,
        }
    }

    pub fn written(&self) -> &wgpu::Buffer {
        &self.written
    }

    /// Notes that no cell has a sample any more.
    pub fn start_over(&self, encoder: &mut wgpu::CommandEncoder) {
        let first = offset_of!(Written, begun_cells) as u64;
        let size = size_of::<u32>() as u64;
        encoder.clear_buffer(&self.written, first, Some(size));
    }

    /// What the card has to do.
    pub fn load(&self) -> Load {
        Load {
            slices: self.working.len(),
            paths: self
                .working
                .iter()
                .map(|slice| slice.ticket.part.cells)
                .sum(),
        }
    }

    pub fn oldest(&self) -> Option<wgpu::SubmissionIndex> {
        self.working.front().map(|slice| slice.submission.clone())
    }

    pub fn broken_samples(&self) -> u32 {
        self.broken
    }

    pub fn next_ticket(&mut self, gpu: &Gpu, part: Part, most_work: u32) -> Ticket {
        self.serial = self.serial.wrapping_add(1);
        Ticket {
            serial: self.serial,
            part,
            most_work,
            given_up: self.given_up,
            stopwatch: self.idle.pop().unwrap_or_else(|| Stopwatch::new(gpu)),
            is_outdated: false,
        }
    }

    /// Something else is drawn from now on.
    pub fn outdate(&mut self) {
        for slice in &mut self.working {
            slice.ticket.is_outdated = true;
        }
    }

    /// Stops waiting for anything.
    pub fn forget(&mut self) {
        self.working.clear();
        self.timing.clear();
    }

    /// Ends the slice's command list, hands it in and starts waiting for its receipt.
    /// `passes` is how many programs the list starts.
    pub fn submit(
        &mut self,
        gpu: &Gpu,
        mut encoder: wgpu::CommandEncoder,
        ticket: Ticket,
        passes: u32,
    ) -> Result<(), Error> {
        let all = 0..self.written.size();
        let receipt = Letter::send(&gpu.device, &mut encoder, &self.written, all);
        let submission = gpu.submit(encoder)?;
        self.working.push_back(Working {
            ticket,
            passes,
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

    /// Slices that are not in the picture and that nobody has collected yet, as far as known.
    pub fn missing(&self) -> impl Iterator<Item = Part> {
        let current = self
            .working
            .iter()
            .filter(|slice| !slice.ticket.is_outdated);
        current.filter_map(|slice| {
            let written = slice.written().ok()??;
            let is_missing = written.outcome(&slice.ticket) != Outcome::Drawn;
            is_missing.then_some(slice.ticket.part)
        })
    }

    /// For all slices that the card has worked on and nobody has collected yet: how much work
    /// they were allowed to be, how much they were, and how many steps the card waited for slow
    /// threads.
    #[cfg(test)]
    pub fn counted(&self) -> Vec<[u32; 3]> {
        let written = self.working.iter().filter_map(|slice| {
            let Written { work, waited, .. } = slice.written().ok()??;
            (work != NOT_STARTED).then_some([slice.ticket.most_work, work, waited])
        });
        written.collect()
    }

    /// Takes in the slices that have come to their end since the last call.
    pub fn collect(&mut self, gpu: &Gpu) -> Result<Vec<Done>, Error> {
        let mut all_done = Vec::new();
        while let Some(oldest) = self.working.front() {
            let written = oldest.written();
            let Some(written) = written.map_err(|Lost| gpu.why_work_is_lost())? else {
                break;
            };
            let Working {
                ticket,
                passes,
                submitted,
                ..
            } = self.working.pop_front().expect("there is an oldest one");
            self.broken = written.broken;
            self.given_up = written.given_up;
            let outcome = written.outcome(&ticket);
            let toll = Toll {
                passes,
                waited: written.waited,
                work: written.work,
            };
            all_done.push(Done {
                part: ticket.part,
                toll,
                outcome,
                is_outdated: ticket.is_outdated,
            });
            // The passes of the others return at once, and say nothing about the card.
            if outcome != Outcome::Drawn {
                self.idle.push(ticket.stopwatch);
                continue;
            }
            self.timing.push_back(Timing {
                toll,
                at_most: submitted.elapsed(),
                times: ticket.stopwatch.read(gpu),
                stopwatch: ticket.stopwatch,
            });
        }
        Ok(all_done)
    }

    /// The times that have arrived since the last call.
    pub fn times(&mut self, gpu: &Gpu) -> Vec<Timed> {
        let mut all_timed = Vec::new();
        while let Some(oldest) = self.timing.front() {
            let took = match oldest.times.as_ref().map(Letter::open) {
                Some(Ok(Some(times))) => Stopwatch::between(gpu, times[0]),
                Some(Ok(None)) => break,
                // The slice itself is done, so nothing is wrong with the picture.
                Some(Err(Lost)) | None => None,
            };
            let timing = self.timing.pop_front().expect("there is an oldest one");
            all_timed.push(Timed {
                toll: timing.toll,
                // Without a time from the card, the longest it can have been. That errs
                // on the careful side: slices stay smaller than they could be.
                took: took.map_or(timing.at_most, |took| took.min(timing.at_most)),
            });
            self.idle.push(timing.stopwatch);
        }
        all_timed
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
        let part = Part {
            first_cell: 0,
            cells: 64,
            sample: 0,
        };
        let ticket = receipts.next_ticket(&gpu, part, u32::MAX);
        receipts.submit(&gpu, encoder, ticket, 0).unwrap();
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
