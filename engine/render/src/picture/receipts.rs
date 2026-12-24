use std::collections::VecDeque;
use std::time::{Duration, Instant};

use crate::Error;
use crate::gpu::{Gpu, Letter, Stopwatch, Times};

use super::pace::Load;

/// The slices the graphics card works on, and what it says about the finished ones.
///
/// The last pass of a slice writes its number down. wgpu on Metal does not say when the
/// card drops work (gfx-rs/wgpu#9545), but then the number is missing.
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

/// A finished slice whose time is on its way.
#[derive(Debug)]
struct Timing {
    paths: u32,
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
}

/// How long the card was busy with how many paths.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Measured {
    pub paths: u32,
    pub took: Duration,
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
        }
    }

    /// Ends the slice's command list, hands it in and starts waiting for its receipt.
    pub fn submit(
        &mut self,
        gpu: &Gpu,
        mut encoder: wgpu::CommandEncoder,
        ticket: Ticket,
    ) -> Result<(), Error> {
        let receipt = Letter::send(gpu, &mut encoder, &self.written);
        let submission = gpu
            .queue
            .submit([encoder.finish()])
            .ok_or(Error::LostWork)?;
        self.working.push_back(Working {
            ticket,
            submission,
            submitted: Instant::now(),
            receipt,
        });
        Ok(())
    }

    /// Takes in everything that has arrived, and returns the times that are now known.
    pub fn collect(&mut self, gpu: &Gpu) -> Result<Vec<Measured>, Error> {
        while let Some(oldest) = self.working.front() {
            let Some(written) = oldest.receipt.open()? else {
                break;
            };
            let done = self.working.pop_front().expect("there is an oldest one");
            if written.serial != done.ticket.serial {
                return Err(Error::LostWork);
            }
            self.broken = written.broken;
            let Ticket {
                paths, stopwatch, ..
            } = done.ticket;
            self.timing.push_back(Timing {
                paths,
                at_most: done.submitted.elapsed(),
                times: stopwatch.read(gpu),
                stopwatch,
            });
        }
        let mut measured = Vec::new();
        while let Some(oldest) = self.timing.front() {
            let took = match &oldest.times {
                None => None,
                Some(letter) => match letter.open()? {
                    None => break,
                    Some(times) => Stopwatch::between(gpu, times),
                },
            };
            let timing = self.timing.pop_front().expect("there is an oldest one");
            measured.push(Measured {
                paths: timing.paths,
                // Without a time from the card, the longest it can have been. That errs
                // on the careful side: slices stay smaller than they could be.
                took: took.map_or(timing.at_most, |took| took.min(timing.at_most)),
            });
            self.idle.push(timing.stopwatch);
        }
        Ok(measured)
    }
}
