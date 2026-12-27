use crate::RaySearch;
use crate::scene::MOST_TEXTURES;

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
        // Threads that run together share work. And the last three are for textures: neighbors in a
        // picture can show different ones.
        let mut wanted = wgpu::Features::TIMESTAMP_QUERY
            | wgpu::Features::SUBGROUP
            | wgpu::Features::TEXTURE_COMPRESSION_BC
            | wgpu::Features::TEXTURE_BINDING_ARRAY
            | wgpu::Features::PARTIALLY_BOUND_BINDING_ARRAY
            | wgpu::Features::SAMPLED_TEXTURE_AND_STORAGE_BUFFER_ARRAY_NON_UNIFORM_INDEXING;
        if search == RaySearch::Hardware {
            wanted |= wgpu::Features::EXPERIMENTAL_RAY_QUERY;
        }
        let features = adapter.features() & wanted;
        let most = adapter.limits();
        let mut limits = wgpu::Limits {
            // Scenes live in a few very large buffers.
            max_buffer_size: most.max_buffer_size,
            max_storage_buffer_binding_size: most.max_storage_buffer_binding_size,
            // Eleven for the paths, nine for the scene, and four for what a picture knows.
            max_storage_buffers_per_shader_stage: 24,
            max_binding_array_elements_per_shader_stage: MOST_TEXTURES,
            max_texture_dimension_2d: most.max_texture_dimension_2d,
            ..Default::default()
        };
        if features.contains(wgpu::Features::EXPERIMENTAL_RAY_QUERY) {
            limits = limits.using_acceleration_structure_values(most);
        }
        Self { features, limits }
    }

    /// For [`wgpu::InstanceDescriptor::flags`]: wgpu's usual ones, without its check of indirect
    /// dispatches.
    ///
    /// Before each of them that check starts a small program of its own, which costs up to 3 ms
    /// for each picture on the move when a scene has thousands of textures. The renderer never
    /// asks for more than every device can do. A host that has indirect calls of its own may want
    /// to keep the check.
    pub fn flags() -> wgpu::InstanceFlags {
        wgpu::InstanceFlags::default().difference(wgpu::InstanceFlags::VALIDATION_INDIRECT_CALL)
    }
}
