//! The graphics card that draws.

use n3_render::{Needs, RaySearch};

use crate::Error;

pub fn instance() -> wgpu::Instance {
    wgpu::Instance::new(wgpu::InstanceDescriptor {
        flags: Needs::flags(),
        ..wgpu::InstanceDescriptor::new_without_display_handle()
    })
}

/// The one that can draw into the window, if there is a window.
pub fn open(
    instance: &wgpu::Instance,
    window: Option<&wgpu::Surface<'_>>,
) -> Result<(wgpu::Adapter, wgpu::Device, wgpu::Queue), Error> {
    pollster::block_on(async {
        let options = wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::HighPerformance,
            compatible_surface: window,
            ..Default::default()
        };
        let adapter = instance.request_adapter(&options).await;
        let adapter = adapter.map_err(|error| Error::NoCard(error.to_string()))?;
        let needs = Needs::of(&adapter, RaySearch::Software);
        let device = adapter
            .request_device(&wgpu::DeviceDescriptor {
                label: Some("viewer"),
                required_features: needs.features,
                required_limits: needs.limits,
                ..Default::default()
            })
            .await;
        let (device, queue) = device.map_err(|error| Error::NoCard(error.to_string()))?;
        Ok((adapter, device, queue))
    })
}
