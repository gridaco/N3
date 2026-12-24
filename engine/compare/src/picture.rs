//! Pictures the way renderers make them: linear light, not yet made ready for a screen.

use std::path::Path;

use exr::prelude::{
    AnyChannel, AnyChannels, Encoding, FlatSamples, Image, Layer, LayerAttributes, ReadChannels,
    ReadLayers, WritableImage,
};

use crate::Error;

/// Radiance in nits with Rec. 709 primaries, row by row from the top left.
#[derive(Clone, Debug, PartialEq)]
pub struct Picture {
    size: [u32; 2],
    pixels: Vec<[f32; 3]>,
}

impl Picture {
    /// Fails when a value is not a number, because no average would survive it.
    pub fn new(size: [u32; 2], pixels: Vec<[f32; 3]>) -> Result<Self, Error> {
        let wanted = size[0] as usize * size[1] as usize;
        if pixels.len() != wanted {
            return Err(Error::PixelCount {
                size,
                wanted,
                found: pixels.len(),
            });
        }
        if let Some(at) = pixels.iter().position(|p| p.iter().any(|v| !v.is_finite())) {
            let width = size[0] as usize;
            return Err(Error::NotANumber {
                column: at % width,
                row: at / width,
            });
        }
        Ok(Self { size, pixels })
    }

    /// The same value everywhere.
    pub fn plain(size: [u32; 2], value: f32) -> Self {
        let count = size[0] as usize * size[1] as usize;
        Self {
            size,
            pixels: vec![[value; 3]; count],
        }
    }

    pub fn size(&self) -> [u32; 2] {
        self.size
    }

    pub fn pixels(&self) -> &[[f32; 3]] {
        &self.pixels
    }

    /// Reads the channels R, G and B of an EXR file.
    pub fn read(path: &Path) -> Result<Self, Error> {
        Channels::read(path)?.picture()
    }

    /// Writes an EXR file with 32 bits for each value.
    pub fn write(&self, path: &Path) -> Result<(), Error> {
        let channel = |name: &str, i: usize| {
            let values = self.pixels.iter().map(|p| p[i]).collect();
            AnyChannel::new(name, FlatSamples::F32(values))
        };
        let channels = AnyChannels::sort((0..3).map(|i| channel(["R", "G", "B"][i], i)).collect());
        let size = (self.size[0] as usize, self.size[1] as usize);
        let layer = Layer::new(
            size,
            LayerAttributes::default(),
            Encoding::SMALL_FAST_LOSSLESS,
            channels,
        );
        Image::from_layer(layer)
            .write()
            .non_parallel()
            .to_file(path)
            .map_err(|why| Error::file(path, why))
    }
}

/// How bright a color looks, by the Rec. 709 weights.
pub fn luminance(color: [f32; 3]) -> f64 {
    let [r, g, b] = color.map(f64::from);
    0.2126 * r + 0.7152 * g + 0.0722 * b
}

/// All channels of an EXR file, by name.
pub(crate) struct Channels {
    path: std::path::PathBuf,
    pub size: [u32; 2],
    channels: Vec<(String, FlatSamples)>,
}

impl Channels {
    pub fn read(path: &Path) -> Result<Self, Error> {
        let image = exr::prelude::read()
            .no_deep_data()
            .largest_resolution_level()
            .all_channels()
            .first_valid_layer()
            .all_attributes()
            .non_parallel()
            .from_file(path)
            .map_err(|why| Error::file(path, why))?;
        let layer = image.layer_data;
        let whole = image.attributes.display_window;
        if layer.size != whole.size || layer.attributes.layer_position != whole.position {
            return Err(Error::file(path, "it holds only a part of the picture"));
        }
        Ok(Self {
            path: path.to_owned(),
            size: [layer.size.x() as u32, layer.size.y() as u32],
            channels: layer
                .channel_data
                .list
                .into_iter()
                .map(|channel| (channel.name.to_string(), channel.sample_data))
                .collect(),
        })
    }

    pub fn picture(&self) -> Result<Picture, Error> {
        let [r, g, b] = [self.lengths("R")?, self.lengths("G")?, self.lengths("B")?];
        let pixels = r.zip(g).zip(b).map(|((r, g), b)| [r, g, b]).collect();
        Picture::new(self.size, pixels).map_err(|why| Error::file(&self.path, why))
    }

    /// The values of a channel that holds light or lengths.
    pub fn lengths(&self, name: &str) -> Result<impl Iterator<Item = f32> + '_, Error> {
        Ok(self.channel(name)?.values_as_f32())
    }

    /// The values of a channel that counts something.
    pub fn numbers(&self, name: &str) -> Result<Vec<u32>, Error> {
        match self.channel(name)? {
            FlatSamples::U32(values) => Ok(values.clone()),
            _ => Err(Error::file(
                &self.path,
                format!("its channel {name} does not hold whole numbers"),
            )),
        }
    }

    fn channel(&self, name: &str) -> Result<&FlatSamples, Error> {
        self.channels
            .iter()
            .find(|(found, _)| found == name)
            .map(|(_, samples)| samples)
            .ok_or_else(|| Error::file(&self.path, format!("it has no channel {name}")))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_picture_survives_the_way_through_a_file() {
        let pixels = (0..12).map(|i| [i as f32 * 0.1, 1e-7, 3.0e6]).collect();
        let picture = Picture::new([4, 3], pixels).unwrap();
        let path = std::env::temp_dir().join(format!("n3-compare-{}.exr", std::process::id()));
        picture.write(&path).unwrap();
        let back = Picture::read(&path);
        std::fs::remove_file(&path).unwrap();
        assert_eq!(back.unwrap(), picture);
    }

    #[test]
    fn a_value_that_is_no_number_is_refused_with_its_place() {
        let mut pixels = vec![[0.5; 3]; 12];
        pixels[6][1] = f32::NAN;
        let refused = Picture::new([4, 3], pixels).unwrap_err();
        assert!(matches!(refused, Error::NotANumber { column: 2, row: 1 }));
    }

    #[test]
    fn green_looks_brighter_than_blue() {
        assert!((luminance([1.0; 3]) - 1.0).abs() < 1e-12);
        assert!(luminance([0.0, 1.0, 0.0]) > 9.0 * luminance([0.0, 0.0, 1.0]));
    }
}
