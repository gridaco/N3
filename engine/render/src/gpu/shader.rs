/// Joins shader parts into one module. A part can use everything before it, and a
/// part with an `enable` line must come first.
pub(crate) fn shader_module(
    device: &wgpu::Device,
    label: &str,
    parts: &[&str],
) -> wgpu::ShaderModule {
    device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some(label),
        source: wgpu::ShaderSource::Wgsl(parts.join("\n").into()),
    })
}
