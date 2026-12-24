use std::time::Duration;

use super::{Gpu, Letter};

/// Measures how long the graphics card is busy with one pass.
///
/// The time has to be asked for in a submission of its own, once the pass is done. On
/// macOS, times that are read in the same submission often come out as zero
/// (gfx-rs/wgpu#9414).
#[derive(Debug)]
pub(crate) struct Stopwatch {
    /// None when the card has no timer.
    queries: Option<wgpu::QuerySet>,
    times: wgpu::Buffer,
}

/// When the pass began and when it ended, in ticks.
pub(crate) type Times = [u64; 2];

impl Stopwatch {
    pub fn new(gpu: &Gpu) -> Self {
        let offered = gpu
            .device
            .features()
            .contains(wgpu::Features::TIMESTAMP_QUERY);
        Self {
            queries: offered.then(|| {
                gpu.device.create_query_set(&wgpu::QuerySetDescriptor {
                    label: Some("stopwatch"),
                    ty: wgpu::QueryType::Timestamp,
                    count: 2,
                })
            }),
            times: gpu.device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("stopwatch"),
                size: size_of::<Times>() as u64,
                usage: wgpu::BufferUsages::QUERY_RESOLVE | wgpu::BufferUsages::COPY_SRC,
                mapped_at_creation: false,
            }),
        }
    }

    /// Belongs into the descriptor of the pass to measure.
    pub fn on_pass(&self) -> Option<wgpu::ComputePassTimestampWrites<'_>> {
        self.queries
            .as_ref()
            .map(|query_set| wgpu::ComputePassTimestampWrites {
                query_set,
                beginning_of_pass_write_index: Some(0),
                end_of_pass_write_index: Some(1),
            })
    }

    /// Asks for the times. The pass must be done, not just submitted.
    pub fn read(&self, gpu: &Gpu) -> Option<Letter<Times>> {
        let queries = self.queries.as_ref()?;
        let mut encoder = gpu.device.create_command_encoder(&Default::default());
        encoder.resolve_query_set(queries, 0..2, &self.times, 0);
        let letter = Letter::send(gpu, &mut encoder, &self.times);
        // When this is lost as well, the letter never arrives and the time stays unknown.
        gpu.queue.submit([encoder.finish()]);
        Some(letter)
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
            gpu.submit_and_wait(encoder).unwrap();
            let waited = started.elapsed();
            let letter = stopwatch.read(&gpu).expect("this card has a timer");
            gpu.device
                .poll(wgpu::PollType::wait_indefinitely())
                .unwrap();
            let times = letter.open().unwrap().expect("we waited for it");
            let took = Stopwatch::between(&gpu, times).expect("the time came out as zero");
            assert!(took <= waited, "{took:?} of work within {waited:?}");
        }
    }
}
