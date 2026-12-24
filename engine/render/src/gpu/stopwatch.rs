use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use super::{Gpu, Letter};

/// Gives out stopwatches. They all share one set of queries, because a Metal device has
/// room for about thirty sets and is lost when somebody asks for more.
#[derive(Debug, Clone)]
pub(crate) struct Stopwatches(Arc<Places>);

#[derive(Debug)]
struct Places {
    /// None when the card has no timer.
    queries: Option<wgpu::QuerySet>,
    /// The places in the set that nobody uses.
    free: Mutex<Vec<Place>>,
}

/// Where the set has two queries for one stopwatch.
type Place = u32;

/// Enough for hundreds of pictures that are drawn at the same time.
const PLACES: Place = 1 << 10;

impl Stopwatches {
    pub fn new(device: &wgpu::Device) -> Self {
        let offered = device.features().contains(wgpu::Features::TIMESTAMP_QUERY);
        Self(Arc::new(Places {
            queries: offered.then(|| {
                device.create_query_set(&wgpu::QuerySetDescriptor {
                    label: Some("stopwatches"),
                    ty: wgpu::QueryType::Timestamp,
                    count: 2 * PLACES,
                })
            }),
            free: Mutex::new((0..PLACES).collect()),
        }))
    }
}

/// Measures how long the graphics card is busy with one pass.
///
/// The time has to be asked for in a submission of its own, once the pass is done. On
/// macOS, times that are read in the same submission often come out as zero
/// (gfx-rs/wgpu#9414).
#[derive(Debug)]
pub(crate) struct Stopwatch {
    shared: Arc<Places>,
    /// None when all places are taken. Then the time stays unknown.
    place: Option<Place>,
    times: wgpu::Buffer,
}

/// When the pass began and when it ended, in ticks.
pub(crate) type Times = [u64; 2];

const TIMES: u64 = size_of::<Times>() as u64;

impl Stopwatch {
    pub fn new(gpu: &Gpu) -> Self {
        let shared = gpu.stopwatches.0.clone();
        let place = shared.free().pop();
        Self {
            shared,
            place,
            times: gpu.device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("stopwatch"),
                size: TIMES,
                usage: wgpu::BufferUsages::QUERY_RESOLVE | wgpu::BufferUsages::COPY_SRC,
                mapped_at_creation: false,
            }),
        }
    }

    /// The set, and the first of this stopwatch's two queries in it.
    fn queries(&self) -> Option<(&wgpu::QuerySet, u32)> {
        Some((self.shared.queries.as_ref()?, 2 * self.place?))
    }

    /// Belongs into the descriptor of the pass to measure.
    pub fn on_pass(&self) -> Option<wgpu::ComputePassTimestampWrites<'_>> {
        let (query_set, first) = self.queries()?;
        Some(wgpu::ComputePassTimestampWrites {
            query_set,
            beginning_of_pass_write_index: Some(first),
            end_of_pass_write_index: Some(first + 1),
        })
    }

    /// Asks for the times. The pass must be done, not just submitted.
    pub fn read(&self, gpu: &Gpu) -> Option<Letter<Times>> {
        let (queries, first) = self.queries()?;
        let mut encoder = gpu.device.create_command_encoder(&Default::default());
        encoder.resolve_query_set(queries, first..first + 2, &self.times, 0);
        let letter = Letter::send(&gpu.device, &mut encoder, &self.times, 0..TIMES);
        // Without a device the letter never arrives and the time stays unknown.
        gpu.submit(encoder).ok()?;
        Some(letter)
    }

    /// How long the pass took, which must be done. Waits for the card.
    #[cfg(test)]
    pub fn time(&self, gpu: &Gpu) -> Option<Duration> {
        let letter = self.read(gpu)?;
        let everything = wgpu::PollType::wait_indefinitely();
        gpu.device.poll(everything).ok()?;
        Self::between(gpu, letter.open().ok()??[0])
    }

    /// `None` when the card did not write the times down.
    pub fn between(gpu: &Gpu, [start, end]: Times) -> Option<Duration> {
        if start == 0 || end <= start {
            return None;
        }
        let nanoseconds = (end - start) as f64 * f64::from(gpu.queue.get_timestamp_period());
        Some(Duration::from_secs_f64(nanoseconds * 1e-9))
    }
}

impl Drop for Stopwatch {
    fn drop(&mut self) {
        self.shared.free().extend(self.place);
    }
}

impl Places {
    fn free(&self) -> std::sync::MutexGuard<'_, Vec<Place>> {
        // Whoever panicked in between left the list whole.
        self.free.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

#[cfg(test)]
mod tests {
    use std::time::Instant;

    use super::*;
    use crate::gpu::shader_module;
    use crate::gpu::testing::test_gpu;

    /// The pace of all drawing hangs on this clock, so it must never say zero.
    #[test]
    fn every_pass_takes_some_time_but_not_more_than_we_waited() {
        let gpu = test_gpu();
        let module = shader_module(
            &gpu.device,
            "busy",
            &["
@group(0) @binding(0) var<storage, read_write> sums: array<u32>;

@compute @workgroup_size(64)
fn busy(@builtin(global_invocation_id) id: vec3u) {
    var sum = id.x;
    for (var i = 0u; i < 1000u; i++) {
        sum = sum * 1664525u + 1013904223u;
    }
    sums[id.x] = sum;
}"],
        );
        let pipeline = gpu
            .device
            .create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
                label: Some("busy"),
                layout: None,
                module: &module,
                entry_point: Some("busy"),
                compilation_options: Default::default(),
                cache: None,
            });
        let sums = gpu.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("sums"),
            size: 4 * 64 * 256,
            usage: wgpu::BufferUsages::STORAGE,
            mapped_at_creation: false,
        });
        let group = gpu.bind_group("busy", &pipeline.get_bind_group_layout(0), &[&sums]);
        let stopwatch = Stopwatch::new(&gpu);
        for _ in 0..50 {
            let started = Instant::now();
            let mut encoder = gpu.device.create_command_encoder(&Default::default());
            {
                let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor {
                    label: Some("busy"),
                    timestamp_writes: stopwatch.on_pass(),
                });
                pass.set_pipeline(&pipeline);
                pass.set_bind_group(0, &group, &[]);
                pass.dispatch_workgroups(256, 1, 1);
            }
            gpu.run(encoder).unwrap();
            let waited = started.elapsed();
            let took = stopwatch.time(&gpu).expect("the time came out as zero");
            assert!(took <= waited, "{took:?} of work within {waited:?}");
        }
    }

    /// Slices beyond that are still drawn, only nobody knows how long they took.
    #[test]
    fn places_run_out_and_come_back() {
        let shared = test_gpu();
        let gpu = Gpu::new(&shared.device, &shared.queue);
        let mut all: Vec<_> = (0..PLACES).map(|_| Stopwatch::new(&gpu)).collect();
        assert!(all.iter().all(|stopwatch| stopwatch.on_pass().is_some()));
        let one_more = Stopwatch::new(&gpu);
        assert!(one_more.on_pass().is_none() && one_more.read(&gpu).is_none());
        all.pop();
        assert!(Stopwatch::new(&gpu).on_pass().is_some());
    }
}
