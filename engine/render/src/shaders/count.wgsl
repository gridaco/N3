// The passes between two others. They say how many groups of 64 the next ones need.

struct Workgroups {
    paths: array<u32, 3>,
    shadow_rays: array<u32, 3>,
    kinds: array<array<u32, 3>, KINDS>,
}

@group(2) @binding(0) var<storage, read_write> workgroups: Workgroups;

// Whoever is on the list for the next round takes part from now on.
@compute @workgroup_size(1)
fn count() {
    waiting.paths = atomicExchange(&waiting.next_paths, 0u);
    waiting.shadow_rays = atomicExchange(&waiting.next_shadow_rays, 0u);
    waiting.half = 1u - waiting.half;
    workgroups.paths = array(groups_of_64(waiting.paths), 1u, 1u);
    workgroups.shadow_rays = array(groups_of_64(waiting.shadow_rays), 1u, 1u);
    for (var kind = 0u; kind < KINDS; kind++) {
        atomicStore(&waiting.kinds[kind], 0u);
    }
}

// What the paths of this round have met is known.
@compute @workgroup_size(1)
fn count_kinds() {
    for (var kind = 0u; kind < KINDS; kind++) {
        workgroups.kinds[kind] = array(groups_of_64(atomicLoad(&waiting.kinds[kind])), 1u, 1u);
    }
}

fn groups_of_64(count: u32) -> u32 {
    return (count + 63u) / 64u;
}
