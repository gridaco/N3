//! Clean pictures, the way a screen takes them.

use n3_render::Error;

use crate::canvas::{Look, Screen, Shown};

const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;

/// Makes pictures as bright and as colorful as in the window.
pub struct Printer {
    device: wgpu::Device,
    queue: wgpu::Queue,
    screen: Screen,
}

impl Printer {
    pub fn new(device: &wgpu::Device, queue: &wgpu::Queue) -> Self {
        Self {
            device: device.clone(),
            queue: queue.clone(),
            screen: Screen::new(device, FORMAT),
        }
    }

    /// Red, green, blue and 255 for every pixel.
    pub fn print(&self, picture: &wgpu::Texture, exposure: f32) -> Result<Vec<u8>, Error> {
        let size = picture.size();
        let paper = self.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("print"),
            size,
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: FORMAT,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
            texture_binding_view_dimension: None,
        });
        let width = 4 * size.width;
        let row = width.next_multiple_of(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT);
        let copy = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("print"),
            size: u64::from(row) * u64::from(size.height),
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let mut encoder = self.device.create_command_encoder(&Default::default());
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("print"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: &paper.create_view(&Default::default()),
                depth_slice: None,
                resolve_target: None,
                ops: Default::default(),
            })],
            ..Default::default()
        });
        let shown = Shown::without_selection(&self.device, picture);
        let area = [0, 0, size.width, size.height];
        self.screen
            .show(&shown, &Look::plain(exposure), area, &mut pass);
        drop(pass);
        encoder.copy_texture_to_buffer(
            paper.as_image_copy(),
            wgpu::TexelCopyBufferInfo {
                buffer: &copy,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(row),
                    rows_per_image: None,
                },
            },
            size,
        );
        encoder.map_buffer_on_submit(&copy, wgpu::MapMode::Read, .., |_| {});
        self.queue.submit([encoder.finish()]);
        let everything = wgpu::PollType::wait_indefinitely();
        let waited = self.device.poll(everything);
        waited.map_err(|error| Error::Device(error.to_string()))?;
        let bytes = copy.get_mapped_range(..).map_err(|_| Error::LostWork)?;
        let rows = bytes.chunks_exact(row as usize);
        let pixels = rows.flat_map(|row| &row[..width as usize]);
        whole(pixels.copied().collect())
    }
}

/// The screen's shader covers every pixel. The last byte of one says so, unless the card has lost
/// the work.
fn whole(print: Vec<u8>) -> Result<Vec<u8>, Error> {
    let covered = print.iter().skip(3).step_by(4);
    if covered.min() == Some(&u8::MAX) {
        Ok(print)
    } else {
        Err(Error::LostWork)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_print_that_got_lost_is_no_black_picture() {
        let black = [0, 0, 0, 255].repeat(6);
        assert_eq!(whole(black.clone()).unwrap(), black);
        let half = [black, vec![0; 24]].concat();
        assert!(matches!(whole(half), Err(Error::LostWork)));
    }
}
