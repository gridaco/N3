use std::marker::PhantomData;
use std::ops::Range;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};

use bytemuck::AnyBitPattern;

use super::put;

/// Values on their way from the graphics card to the processor.
///
/// A card that is restarted drops all work it has accepted, and wgpu on Metal does not say so
/// (gfx-rs/wgpu#9545). The memory for the values then holds whatever it held before. So the
/// card writes a seal behind them, a number that no letter had before.
#[derive(Debug)]
pub(crate) struct Letter<T> {
    readable: wgpu::Buffer,
    seal: u32,
    /// Whether wgpu has said what became of it.
    is_known: Arc<AtomicBool>,
    content: PhantomData<T>,
}

/// The letter will never arrive, and nothing is known about what the card did before it.
#[derive(Debug)]
pub(crate) struct Lost;

const SEAL: u64 = size_of::<u32>() as u64;

impl<T> Letter<T> {
    /// Copies a part of `from` at this point of `encoder`, once it is submitted. The part
    /// counts bytes.
    pub fn send(
        device: &wgpu::Device,
        encoder: &mut wgpu::CommandEncoder,
        from: &wgpu::Buffer,
        part: Range<u64>,
    ) -> Self {
        Self::send_all(device, encoder, from, &[part])
    }

    /// The same for several parts. In the letter, they follow each other.
    pub fn send_all(
        device: &wgpu::Device,
        encoder: &mut wgpu::CommandEncoder,
        from: &wgpu::Buffer,
        parts: &[Range<u64>],
    ) -> Self {
        let size = |part: &Range<u64>| part.end - part.start;
        let letter = Self::new(device, parts.iter().map(size).sum());
        let mut end = 0;
        for part in parts {
            encoder.copy_buffer_to_buffer(from, part.start, &letter.readable, end, size(part));
            end += size(part);
        }
        letter.seal(device, encoder);
        letter.post(encoder);
        letter
    }

    fn new(device: &wgpu::Device, size: u64) -> Self {
        static LAST: AtomicU32 = AtomicU32::new(0);
        Self {
            readable: device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("letter"),
                size: size + SEAL,
                usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            }),
            seal: LAST.fetch_add(1, Ordering::Relaxed),
            is_known: Arc::default(),
            content: PhantomData,
        }
    }

    fn seal(&self, device: &wgpu::Device, encoder: &mut wgpu::CommandEncoder) {
        let end = self.readable.size() - SEAL;
        let seal = bytemuck::bytes_of(&self.seal);
        put(device, encoder, &self.readable, end, seal);
    }

    fn post(&self, encoder: &mut wgpu::CommandEncoder) {
        let is_known = self.is_known.clone();
        encoder.map_buffer_on_submit(&self.readable, wgpu::MapMode::Read, .., move |_| {
            is_known.store(true, Ordering::Release);
        });
    }
}

impl Letter<u8> {
    /// Says nothing but that the card has done everything in `encoder` so far.
    pub fn empty(device: &wgpu::Device, encoder: &mut wgpu::CommandEncoder) -> Self {
        let letter = Self::new(device, 0);
        letter.seal(device, encoder);
        letter.post(encoder);
        letter
    }

    /// As if the card was restarted before it got to an empty letter.
    #[cfg(test)]
    pub fn lost(device: &wgpu::Device, encoder: &mut wgpu::CommandEncoder) -> Self {
        let letter = Self::new(device, 0);
        letter.post(encoder);
        letter
    }
}

impl<T: AnyBitPattern> Letter<T> {
    /// The values, or `None` while they are still on their way. They can only arrive while
    /// the device is polled.
    pub fn open(&self) -> Result<Option<Vec<T>>, Lost> {
        // The news of a letter may go to another thread that asks the device as well, and nobody
        // knows when that one passes it on. By then the memory can be read, so this only waits
        // for news as long as it cannot.
        let is_known = self.is_known.load(Ordering::Acquire);
        let bytes = match self.readable.get_mapped_range(..) {
            Ok(bytes) => bytes,
            Err(_) if is_known => return Err(Lost),
            Err(_) => return Ok(None),
        };
        let (values, seal) = bytes.split_at(bytes.len() - SEAL as usize);
        if seal != bytemuck::bytes_of(&self.seal) {
            return Err(Lost);
        }
        let values = values.chunks_exact(size_of::<T>());
        Ok(Some(values.map(bytemuck::pod_read_unaligned).collect()))
    }

    /// The values, for whoever has waited for the commands that send them. By then they are
    /// there.
    pub fn read(&self) -> Result<Vec<T>, Lost> {
        self.open()?.ok_or(Lost)
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;
    use crate::gpu::testing::test_gpu;

    /// Letters come and go, so a new one often gets the memory of an old one that has arrived.
    #[test]
    fn a_lost_letter_is_noticed_whatever_its_memory_held_before() {
        let gpu = test_gpu();
        let device = &gpu.device;
        for round in 0..100 {
            let mut encoder = device.create_command_encoder(&Default::default());
            let letter = if round % 2 == 0 {
                Letter::empty(device, &mut encoder)
            } else {
                Letter::lost(device, &mut encoder)
            };
            assert!(matches!(letter.open(), Ok(None)), "nobody has sent it");
            gpu.submit(encoder).unwrap();
            device.poll(wgpu::PollType::wait_indefinitely()).unwrap();
            assert_eq!(letter.open().is_ok(), round % 2 == 0, "round {round}");
        }
    }

    /// The other thread is the host's, and does something slow when the card is done.
    #[test]
    fn nothing_is_lost_when_another_thread_hears_of_it_first() {
        let gpu = test_gpu();
        let device = &gpu.device;
        let is_over = AtomicBool::new(false);
        std::thread::scope(|scope| {
            scope.spawn(|| {
                while !is_over.load(Ordering::Relaxed) {
                    device.poll(wgpu::PollType::Poll).unwrap();
                }
            });
            let answers: Vec<_> = (0..30)
                .map(|_| {
                    let mut encoder = device.create_command_encoder(&Default::default());
                    let hosts = Letter::<u8>::new(device, 0);
                    hosts.seal(device, &mut encoder);
                    let mode = wgpu::MapMode::Read;
                    encoder.map_buffer_on_submit(&hosts.readable, mode, .., |_| {
                        std::thread::sleep(Duration::from_millis(10));
                    });
                    let ours = Letter::empty(device, &mut encoder);
                    (gpu.run(encoder), ours.open())
                })
                .collect();
            is_over.store(true, Ordering::Relaxed);
            for (answer, letter) in answers {
                answer.unwrap();
                assert!(
                    matches!(letter, Ok(Some(_))),
                    "it is there, whoever knows of it"
                );
            }
        });
    }
}
