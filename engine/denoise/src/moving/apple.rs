use std::ops::RangeInclusive;

use objc2::rc::Retained;
use objc2::runtime::{AnyClass, ProtocolObject};
use objc2_metal::{MTLPixelFormat, MTLTextureUsage};
use objc2_metal_fx::{
    MTLFXTemporalDenoisedScaler, MTLFXTemporalDenoisedScalerBase,
    MTLFXTemporalDenoisedScalerDescriptor as Descriptor,
};

use super::Frame;
use crate::metal;

/// Whether this Mac and its system have it.
pub(super) fn is_there(device: &metal::Device) -> bool {
    // An older system does not know the class, and to name it there would end the program.
    // SAFETY: this only asks.
    AnyClass::get(c"MTLFXTemporalDenoisedScalerDescriptor").is_some()
        && unsafe { Descriptor::supportsDevice(device) }
}

/// How many times larger the pictures can become. The device has to be a supported one.
pub(super) fn enlargement(device: &metal::Device) -> RangeInclusive<f32> {
    // SAFETY: these only ask.
    unsafe {
        Descriptor::supportedInputContentMinScaleForDevice(device)
            ..=Descriptor::supportedInputContentMaxScaleForDevice(device)
    }
}

/// With a side of less than this, Apple's code ends the program.
pub(super) const SMALLEST: u32 = 4;

/// The textures that the scaler reads, in the order of [`super::stage::LAYERS`].
pub(super) type Layers<T> = [T; 7];

/// Apple's scaler for one size.
pub(super) struct Scaler(Retained<ProtocolObject<dyn MTLFXTemporalDenoisedScaler>>);

impl Scaler {
    /// The device has to be a supported one, and the sizes have to be allowed. `None` means that
    /// the card has no room.
    pub fn new(
        device: &metal::Device,
        [from, to]: [[u32; 2]; 2],
        layers: Layers<MTLPixelFormat>,
        result: MTLPixelFormat,
    ) -> Option<Self> {
        let [color, surface, mirror, normal, roughness, depth, motion] = layers;
        // SAFETY: these set what they say, and the sizes were checked.
        unsafe {
            let wishes = Descriptor::new();
            wishes.setReactiveMaskTextureEnabled(true);
            wishes.setReactiveMaskTextureFormat(MTLPixelFormat::R8Unorm);
            wishes.setColorTextureFormat(color);
            wishes.setDiffuseAlbedoTextureFormat(surface);
            wishes.setSpecularAlbedoTextureFormat(mirror);
            wishes.setNormalTextureFormat(normal);
            wishes.setRoughnessTextureFormat(roughness);
            wishes.setDepthTextureFormat(depth);
            wishes.setMotionTextureFormat(motion);
            wishes.setOutputTextureFormat(result);
            wishes.setInputWidth(from[0] as usize);
            wishes.setInputHeight(from[1] as usize);
            wishes.setOutputWidth(to[0] as usize);
            wishes.setOutputHeight(to[1] as usize);
            // Otherwise it begins with programs that are worse, or slower.
            wishes.setRequiresSynchronousInitialization(true);
            wishes.newTemporalDenoisedScalerWithDevice(device).map(Self)
        }
    }

    /// What the textures have to allow.
    pub fn usages(&self) -> (Layers<MTLTextureUsage>, MTLTextureUsage, MTLTextureUsage) {
        let scaler = &*self.0;
        // SAFETY: these only ask.
        unsafe {
            let layers = [
                scaler.colorTextureUsage(),
                scaler.diffuseAlbedoTextureUsage(),
                scaler.specularAlbedoTextureUsage(),
                scaler.normalTextureUsage(),
                scaler.roughnessTextureUsage(),
                scaler.depthTextureUsage(),
                scaler.motionTextureUsage(),
            ];
            (
                layers,
                scaler.outputTextureUsage(),
                scaler.reactiveTextureUsage(),
            )
        }
    }

    /// Tells it once what to read and where to write.
    pub fn connect(
        &self,
        layers: Layers<&metal::Texture>,
        exposure: &metal::Texture,
        result: &metal::Texture,
        reactive: &metal::Texture,
    ) {
        let [color, surface, mirror, normal, roughness, depth, motion] = layers.map(Some);
        let scaler = &*self.0;
        // SAFETY: the textures have the sizes, the formats and the usages that it was made for.
        unsafe {
            scaler.setColorTexture(color);
            scaler.setDiffuseAlbedoTexture(surface);
            scaler.setSpecularAlbedoTexture(mirror);
            scaler.setNormalTexture(normal);
            scaler.setRoughnessTexture(roughness);
            scaler.setDepthTexture(depth);
            scaler.setMotionTexture(motion);
            scaler.setExposureTexture(Some(exposure));
            scaler.setReactiveMaskTexture(Some(reactive));
            scaler.setOutputTexture(Some(result));
            // Larger numbers are nearer.
            scaler.setDepthReversed(true);
            // Motion is in pixels already.
            scaler.setMotionVectorScaleX(1.0);
            scaler.setMotionVectorScaleY(1.0);
        }
    }

    #[cfg(test)]
    pub fn raw(&self) -> &ProtocolObject<dyn MTLFXTemporalDenoisedScaler> {
        &self.0
    }

    /// Records its work for one picture.
    ///
    /// It also has a place for the camera's matrices, which make no difference without a layer
    /// that says how far away the things are that one sees in mirrors.
    pub fn work(&self, commands: &metal::Commands, frame: &Frame, is_fresh: bool) {
        let scaler = &*self.0;
        // SAFETY: the textures are connected.
        unsafe {
            // It asks where the middle of the pixel is, seen from the place that was looked at.
            scaler.setJitterOffsetX(-frame.place_in_pixel[0]);
            scaler.setJitterOffsetY(-frame.place_in_pixel[1]);
            scaler.setShouldResetHistory(is_fresh);
            scaler.encodeToCommandBuffer(commands);
        }
    }
}
