// The pass between two rounds.

// How many groups of 64 have to work on the paths, and how many on the shadow rays.
@group(0) @binding(0) var<storage, read_write> workgroups: array<array<u32, 3>, 2>;

// Whoever is on the list for the next round takes part from now on.
@compute @workgroup_size(1)
fn count() {
    waiting.paths = atomicExchange(&waiting.next_paths, 0u);
    waiting.shadow_rays = atomicExchange(&waiting.next_shadow_rays, 0u);
    waiting.half = 1u - waiting.half;
    workgroups[0] = array(groups_of_64(waiting.paths), 1u, 1u);
    workgroups[1] = array(groups_of_64(waiting.shadow_rays), 1u, 1u);
}

fn groups_of_64(count: u32) -> u32 {
    return (count + 63u) / 64u;
}
