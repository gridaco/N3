// The passes between two others. They say how many groups of 64 the next ones need.

struct Workgroups {
    paths: array<u32, 3>,
    shadow_rays: array<u32, 3>,
    kinds: array<array<u32, 3>, KINDS>,
}

@group(2) @binding(0) var<storage, read_write> workgroups: Workgroups;

// Before anything else. The slice before may have left something behind.
@compute @workgroup_size(1)
fn start() {
    atomicStore(&waiting.next_paths, 0u);
    atomicStore(&waiting.next_shadow_rays, 0u);
    atomicStore(&waiting.work, select(NOT_STARTED, 0u, receipt.given_up == slice.given_up));
    atomicStore(&waiting.longest, 0u);
    waiting.waited = 0u;
}

// Whoever is on the list for the next round takes part from now on.
@compute @workgroup_size(1)
fn count() {
    let given_up = is_given_up();
    waiting.paths = select(atomicExchange(&waiting.next_paths, 0u), 0u, given_up);
    waiting.shadow_rays = select(atomicExchange(&waiting.next_shadow_rays, 0u), 0u, given_up);
    waiting.waited += atomicExchange(&waiting.longest, 0u);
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
