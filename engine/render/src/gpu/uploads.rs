use std::collections::VecDeque;
use std::fmt;

use super::{Letter, Lost};

/// Data on its way from the processor to the graphics card.
///
/// A card that is restarted drops all work it has accepted, see [`Letter`]. A scene that
/// missed a part would look wrong until somebody makes it again. So everything is kept until
/// the card has it, and sent again when it got lost.
#[derive(Debug, Default)]
pub(super) struct Uploads {
    /// Not handed in yet.
    waiting: Batch,
    /// How many bytes that will copy.
    waiting_bytes: u64,
    /// What is written next goes here.
    chunk: Option<Chunk>,
    /// Handed in, the oldest first.
    on_their_way: VecDeque<(Batch, Letter<u8>)>,
    losses: u32,
}

#[derive(Default)]
struct Batch(Vec<Commands>);

/// They can run any number of times, one after the other, and the result is the same.
type Commands = Box<dyn Fn(&mut wgpu::CommandEncoder) + Send>;

/// Memory that the processor writes and the card reads.
#[derive(Debug)]
struct Chunk {
    memory: wgpu::Buffer,
    used: u64,
}

/// The first chunk of a batch is small, and each has twice the size of the one before.
const SMALLEST_CHUNK: u64 = 1 << 16;
const LARGEST_CHUNK: u64 = 1 << 24;

/// More than this does not wait for the next picture. So a large scene is not kept twice while
/// it is loaded.
const LARGEST_BATCH: u64 = 1 << 26;

/// Where a write may start in a chunk. Pixels have at most as many bytes.
const STEP: u64 = 16;

impl Uploads {
    /// Copies bytes into a buffer.
    pub fn write(&mut self, device: &wgpu::Device, to: &wgpu::Buffer, offset: u64, bytes: &[u8]) {
        for (part, bytes) in (0..).zip(bytes.chunks(LARGEST_CHUNK as usize)) {
            let size = bytes.len() as u64;
            let (chunk, at) = self.put(device, size, |mut room| room.copy_from_slice(bytes));
            let (to, offset) = (to.clone(), offset + part * LARGEST_CHUNK);
            self.send(move |encoder| {
                encoder.copy_buffer_to_buffer(&chunk, at, &to, offset, size);
            });
        }
    }

    /// Copies all layers of a texture, row by row and without gaps. When its format has blocks of
    /// pixels, these are rows of blocks.
    pub fn write_texture(&mut self, device: &wgpu::Device, to: &wgpu::Texture, bytes: &[u8]) {
        let (across, down) = to.format().block_dimensions();
        let size = to.size();
        let (width, height) = (size.width / across, size.height / down);
        let block = to.format().block_copy_size(None);
        let row = width as usize * block.expect("the pixels are plain numbers") as usize;
        // The card wants a gap after each row.
        let stride = row.next_multiple_of(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT as usize);
        let most_rows = (LARGEST_CHUNK as usize / stride).max(1);
        for (z, layer) in (0..).zip(bytes.chunks_exact(row * height as usize)) {
            for (strip, rows) in layer.chunks(row * most_rows).enumerate() {
                let height = rows.len() / row;
                let (chunk, offset) = self.put(device, (stride * height) as u64, |mut room| {
                    for (line, row) in rows.chunks_exact(row).enumerate() {
                        let start = line * stride;
                        room.slice(start..start + row.len()).copy_from_slice(row);
                    }
                });
                let to = to.clone();
                self.send(move |encoder| {
                    encoder.copy_buffer_to_texture(
                        wgpu::TexelCopyBufferInfo {
                            buffer: &chunk,
                            layout: wgpu::TexelCopyBufferLayout {
                                offset,
                                bytes_per_row: Some(stride as u32),
                                rows_per_image: None,
                            },
                        },
                        wgpu::TexelCopyTextureInfo {
                            texture: &to,
                            mip_level: 0,
                            origin: wgpu::Origin3d {
                                x: 0,
                                y: (strip * most_rows) as u32 * down,
                                z,
                            },
                            aspect: wgpu::TextureAspect::All,
                        },
                        wgpu::Extent3d {
                            width: size.width,
                            height: height as u32 * down,
                            depth_or_array_layers: 1,
                        },
                    );
                });
            }
        }
    }

    /// Commands that prepare data on the card. They may run more than once.
    pub fn send(&mut self, commands: impl Fn(&mut wgpu::CommandEncoder) + Send + 'static) {
        self.waiting.0.push(Box::new(commands));
    }

    pub fn are_many(&self) -> bool {
        self.waiting_bytes > LARGEST_BATCH
    }

    /// Everything that waits, to be handed in before anything else.
    pub fn record(&mut self, device: &wgpu::Device) -> Option<wgpu::CommandBuffer> {
        // Lets go of what has arrived.
        self.losses();
        if self.waiting.0.is_empty() {
            return None;
        }
        if let Some(chunk) = self.chunk.take() {
            chunk.memory.unmap();
        }
        self.waiting_bytes = 0;
        let batch = std::mem::take(&mut self.waiting);
        let mut encoder = device.create_command_encoder(&Default::default());
        for commands in &batch.0 {
            commands(&mut encoder);
        }
        let letter = Letter::empty(device, &mut encoder);
        self.on_their_way.push_back((batch, letter));
        Some(encoder.finish())
    }

    /// How often the card has lost something so far. That waits to be handed in again.
    pub fn losses(&mut self) -> u32 {
        while let Some((_, letter)) = self.on_their_way.front() {
            match letter.open() {
                Ok(None) => break,
                Ok(Some(_)) => drop(self.on_their_way.pop_front()),
                Err(Lost) => {
                    self.losses += 1;
                    // What came later may have arrived. But it has to stay on top.
                    let batches = self.on_their_way.drain(..);
                    let again: Vec<_> = batches.flat_map(|(batch, _)| batch.0).collect();
                    self.waiting.0.splice(0..0, again);
                }
            }
        }
        self.losses
    }

    /// Lets `write` put bytes into memory that the card can read. Returns where they are.
    fn put(
        &mut self,
        device: &wgpu::Device,
        size: u64,
        write: impl FnOnce(wgpu::BufferViewMut),
    ) -> (wgpu::Buffer, u64) {
        self.waiting_bytes += size;
        let has_room = |chunk: &Chunk| chunk.used + size <= chunk.memory.size();
        if !self.chunk.as_ref().is_some_and(has_room) {
            let next = self.chunk.take().map_or(SMALLEST_CHUNK, |full| {
                full.memory.unmap();
                (2 * full.memory.size()).min(LARGEST_CHUNK)
            });
            self.chunk = Some(Chunk {
                memory: device.create_buffer(&wgpu::BufferDescriptor {
                    label: Some("upload"),
                    size: next.max(size),
                    usage: wgpu::BufferUsages::MAP_WRITE | wgpu::BufferUsages::COPY_SRC,
                    mapped_at_creation: true,
                }),
                used: 0,
            });
        }
        let Chunk { memory, used } = self.chunk.as_mut().expect("it was just made");
        let at = *used;
        *used = (at + size).next_multiple_of(STEP);
        // There is no memory when the device is gone. Whoever hands this in hears of that.
        if let Ok(memory) = memory.get_mapped_range_mut(at..at + size) {
            write(memory);
        }
        (memory.clone(), at)
    }

    /// As if the card was restarted before it got to anything that waits.
    #[cfg(test)]
    pub fn lose(&mut self, device: &wgpu::Device) -> wgpu::CommandBuffer {
        drop(self.record(device).expect("there is something to lose"));
        let mut encoder = device.create_command_encoder(&Default::default());
        let (_, letter) = self.on_their_way.back_mut().expect("it was just handed in");
        *letter = Letter::lost(device, &mut encoder);
        encoder.finish()
    }
}

impl fmt::Debug for Batch {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} commands", self.0.len())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gpu::Gpu;
    use crate::gpu::testing::test_gpu;

    /// Nobody else loses anything on it.
    fn open() -> Gpu {
        let shared = test_gpu();
        Gpu::new(&shared.device, &shared.queue)
    }

    fn list(gpu: &Gpu, words: u64) -> wgpu::Buffer {
        gpu.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("list"),
            size: 4 * words,
            usage: wgpu::BufferUsages::COPY_SRC | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        })
    }

    #[test]
    fn what_gets_lost_is_written_again_below_what_came_later() {
        let gpu = open();
        let list = list(&gpu, 4);
        let write = |place: u64, words: &[u32]| {
            gpu.write(&list, 4 * place, bytemuck::cast_slice(words));
        };
        write(0, &[1, 2, 3, 4]);
        assert_eq!(gpu.read::<u32>(&list).unwrap(), [1, 2, 3, 4]);
        assert_eq!(gpu.losses(), 0);

        write(0, &[5, 5]);
        write(2, &[5]);
        gpu.lose_uploads();
        write(1, &[6]);
        gpu.hand_in().unwrap();
        let everything = wgpu::PollType::wait_indefinitely();
        gpu.device.poll(everything).unwrap();
        assert_eq!(gpu.losses(), 1);
        assert_eq!(gpu.read::<u32>(&list).unwrap(), [5, 6, 5, 4]);
        assert_eq!(gpu.losses(), 1);
    }

    #[test]
    fn writes_of_all_sizes_arrive() {
        let gpu = open();
        // The last one needs three chunks.
        let sizes = [1, 3, SMALLEST_CHUNK / 4, 5, LARGEST_CHUNK / 2 + 7];
        let words = sizes.iter().sum::<u64>() as u32;
        let numbers: Vec<u32> = (0..words).map(|word| word ^ 0x5bd1_e995).collect();
        let list = list(&gpu, u64::from(words));
        let mut start = 0;
        for size in sizes {
            let part = start as usize..(start + size) as usize;
            gpu.write(&list, 4 * start, bytemuck::cast_slice(&numbers[part]));
            start += size;
        }
        assert!(gpu.read::<u32>(&list).unwrap() == numbers);
    }

    #[test]
    fn textures_arrive_row_by_row_and_layer_by_layer() {
        let gpu = open();
        let (d2, d3) = (wgpu::TextureDimension::D2, wgpu::TextureDimension::D3);
        let (small, large, blocks) = (
            wgpu::TextureFormat::R8Unorm,
            wgpu::TextureFormat::Rgba32Float,
            wgpu::TextureFormat::Bc7RgbaUnorm,
        );
        // The last two need two chunks.
        for ([width, height, layers], dimension, format, side, block) in [
            ([3, 5, 4], d2, small, 1, 1),
            ([300, 2, 3], d3, small, 1, 1),
            ([20, 8, 2], d2, blocks, 4, 16),
            ([1000, 1100, 1], d2, large, 1, 16),
            ([4000, 4400, 1], d2, blocks, 4, 16),
        ] {
            let size = wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: layers,
            };
            let texture = gpu.device.create_texture(&wgpu::TextureDescriptor {
                label: Some("texture"),
                size,
                mip_level_count: 1,
                sample_count: 1,
                dimension,
                format,
                usage: wgpu::TextureUsages::COPY_SRC | wgpu::TextureUsages::COPY_DST,
                view_formats: &[],
                texture_binding_view_dimension: None,
            });
            let row = (width / side * block) as usize;
            let height = height / side;
            let bytes = row * (height * layers) as usize;
            let bytes: Vec<u8> = (0..bytes).map(|i| (i * 7 / 5) as u8).collect();
            gpu.write_texture(&texture, &bytes);

            let stride = (row as u32).next_multiple_of(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT);
            let copy = list(&gpu, u64::from(stride * height * layers) / 4);
            let mut encoder = gpu.device.create_command_encoder(&Default::default());
            encoder.copy_texture_to_buffer(
                texture.as_image_copy(),
                wgpu::TexelCopyBufferInfo {
                    buffer: &copy,
                    layout: wgpu::TexelCopyBufferLayout {
                        offset: 0,
                        bytes_per_row: Some(stride),
                        rows_per_image: Some(height),
                    },
                },
                size,
            );
            gpu.submit(encoder).unwrap();
            let copy: Vec<u8> = gpu.read(&copy).unwrap();
            let rows = copy.chunks_exact(stride as usize);
            let rows: Vec<u8> = rows.flat_map(|padded| &padded[..row]).copied().collect();
            assert!(rows == bytes, "{size:?}");
        }
    }
}
