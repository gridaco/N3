// The passes between two others. They say how many groups of 64 the next ones need.

struct Workgroups {
    // To search for what paths meet, for what is between them and the lamps, and for where they
    // come out from below the skin.
    searches: array<array<u32, 3>, 3>,
    // To look at every one of those shadow rays.
    shadow_rays: array<u32, 3>,
    kinds: array<array<u32, 3>, KINDS>,
}

// Threads that search go on with other rays when they are done, so more than the card can run at
// the same time would find nothing to do.
const MOST_SEARCHERS = 1u << 16u;

@group(2) @binding(0) var<storage, read_write> workgroups: Workgroups;

// Before anything else. The slice before may have left something behind.
@compute @workgroup_size(1)
fn start() {
    atomicStore(&waiting.counts[NEXT_PATHS], 0u);
    atomicStore(&waiting.counts[NEXT_SHADOW_RAYS], 0u);
    atomicStore(&waiting.counts[NEXT_BELOW], 0u);
    atomicStore(&waiting.work, select(NOT_STARTED, 0u, receipt.given_up == slice.given_up));
    atomicStore(&waiting.longest, 0u);
    waiting.waited = 0u;
    waiting.rounds = 0u;
    waiting.fewest = 0u;
}

// Whoever is on the list for the next round takes part from now on.
@compute @workgroup_size(1)
fn count() {
    let given_up = is_given_up();
    let paths = atomicLoad(&waiting.counts[NEXT_PATHS]);
    let below = atomicLoad(&waiting.counts[NEXT_BELOW]);
    // Those below the skin of something take part in the same rounds.
    let left = paths + below;
    waiting.rounds += 1u;
    if waiting.rounds == 2u {
        waiting.fewest = left / slice.few;
    }
    let is_over = given_up || waiting.rounds > slice.patience && left < waiting.fewest;
    waiting.paths = select(paths, 0u, is_over);
    waiting.below = select(below, 0u, is_over);
    waiting.shadow_rays = select(atomicLoad(&waiting.counts[NEXT_SHADOW_RAYS]), 0u, given_up);
    waiting.waited += atomicExchange(&waiting.longest, 0u);
    waiting.half = 1u - waiting.half;
    let rays = array(waiting.paths, waiting.shadow_rays, waiting.below);
    for (var i = 0u; i < 3u; i++) {
        workgroups.searches[i] = array(groups_of_64(min(rays[i], MOST_SEARCHERS)), 1u, 1u);
    }
    workgroups.shadow_rays = array(groups_of_64(waiting.shadow_rays), 1u, 1u);
    for (var i = 0u; i < MET + KINDS; i++) {
        atomicStore(&waiting.counts[i], 0u);
    }
}

// What the paths of this round have met is known, and before that, what the shadow rays did.
@compute @workgroup_size(1)
fn count_kinds() {
    let paths_taken = atomicLoad(&waiting.counts[TAKEN_PATHS]);
    let shadow_rays_taken = atomicLoad(&waiting.counts[TAKEN_SHADOW_RAYS]);
    let below_taken = atomicLoad(&waiting.counts[TAKEN_BELOW]);
    let are_all_taken = paths_taken >= waiting.paths && shadow_rays_taken >= waiting.shadow_rays;
    if !are_all_taken || below_taken < waiting.below {
        // All threads have done what they may do, and that was not enough for all rays.
        atomicMax(&waiting.work, slice.most_work);
    }
    for (var kind = 0u; kind < KINDS; kind++) {
        let met = atomicLoad(&waiting.counts[MET + kind]);
        workgroups.kinds[kind] = array(groups_of_64(met), 1u, 1u);
    }
}

fn groups_of_64(count: u32) -> u32 {
    return (count + 63u) / 64u;
}
