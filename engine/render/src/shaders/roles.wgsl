// Who sees an object, and what it is in front of: one word for each object. `Role` in
// `scene/role.rs` says what it means for a scene. For the search, the next two bits say how light
// gets to the other side of its surface, and all above them are a rank, see `places.wgsl`.

// The lowest bits say which rays meet the object. A ray may be of several kinds at once.
const RAYS_CAMERA = 1u;
const RAYS_MATTE = 2u;
const RAYS_MIRROR = 4u;
const RAYS_GLASS = 8u;
const RAYS_SHADOW = 16u;

// The object's own light belongs to the layer of artwork.
const ARTWORK = 32u;

// How light gets to the other side: not at all, into a body like glass, a drink or skin, or
// through a sheet like a pane or a leaf, and then it is outside again.
const CLOSED = 0u;
const BODY = 1u;
const SHEET = 2u;

fn way_through(role: u32) -> u32 {
    return (role >> 6u) & 3u;
}

fn rank_of(role: u32) -> u32 {
    return role >> 8u;
}

// Light on matte things comes from all sides. Whatever throws a shadow takes some of it away, and
// if matte things do not see it, it is black for them.
const RAYS_FROM_MATTE = RAYS_MATTE | RAYS_SHADOW;

// Lamps and the sky shine along the way of matte rays through whatever throws no shadow, whether
// matte things see it or not. For all others, it is up to what they meet themselves.
fn rays_of_light(rays: u32) -> u32 {
    return select(rays, RAYS_SHADOW, (rays & RAYS_SHADOW) != 0u);
}

// How far light from lamps and the sky comes along a path. That goes where the search says
// whether it gave up, because nobody asks for that later.
fn with_reach_of_light(hit: Hit, reach: f32) -> Hit {
    return Hit(hit.distance, hit.object, hit.triangle, bitcast<u32>(reach), hit.weights);
}

fn reach_of_light(hit: Hit) -> f32 {
    return bitcast<f32>(hit.gave_up);
}
