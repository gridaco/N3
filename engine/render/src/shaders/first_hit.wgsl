// What the middle of a pixel shows. Matches `FirstHit` in `picture/mod.rs`.

struct FirstHit {
    // Straight ahead, not along the ray. FARTHEST when nothing is met.
    depth: f32,
    // One of the kinds below, and its name in two parts.
    kind: u32,
    index: u32,
    serial: u32,
}

const SEEN_NOTHING = 0u;
const SEEN_OBJECT = 1u;
const SEEN_LIGHT = 2u;
