use crate::RaySearch;

/// What the renderer asks of the device its caller opens.
///
/// A host adds its own needs: join the features, and combine the limits with
/// [`wgpu::Limits::or_better_values_from`].
#[derive(Debug, Clone)]
pub struct Needs {
    pub features: wgpu::Features,
    pub limits: wgpu::Limits,
}

impl Needs {
    /// The needs of a renderer that searches with `search`, as far as `adapter` can meet
    /// them.
    ///
    /// [`RaySearch::Hardware`] is experimental in wgpu, so for it the caller also has to
    /// pass [`wgpu::ExperimentalFeatures::enabled`] when opening the device.
    pub fn of(adapter: &wgpu::Adapter, search: RaySearch) -> Self {
        let mut wanted = wgpu::Features::TIMESTAMP_QUERY;
        if search == RaySearch::Hardware {
            wanted |= wgpu::Features::EXPERIMENTAL_RAY_QUERY;
        }
        let features = adapter.features() & wanted;
        let most = adapter.limits();
        let mut limits = wgpu::Limits {
            // Scenes live in a few very large buffers.
            max_buffer_size: most.max_buffer_size,
            max_storage_buffer_binding_size: most.max_storage_buffer_binding_size,
            // Seven for the scene and seven for the paths.
            max_storage_buffers_per_shader_stage: 14,
            ..Default::default()
        };
        if features.contains(wgpu::Features::EXPERIMENTAL_RAY_QUERY) {
            limits = limits.using_acceleration_structure_values(most);
        }
        Self { features, limits }
    }
}
