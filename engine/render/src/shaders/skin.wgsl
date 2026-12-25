// Light that goes below the skin of things: of a hand, of wax, of marble.
//
// It goes in where the matte part of a surface would send it on, and spreads in there like from a
// matte surface. `walk_below.wgsl` follows it from turn to turn until it comes out again at another
// place, and `out_of_skin.wgsl` sends it on from there, once more like from a matte surface. So
// where light does not get far below, this looks just like something matte.

// Whether a program knows about this. If not, skin looks matte.
override HAS_SKIN: bool = false;

// What light meets below the skin, for each color.
struct Skin {
    // How much of it turns or is lost on every meter.
    extinction: vec3f,
    // Which part of that turns.
    albedo: vec3f,
}

// How far light of each color gets below the skin until it meets something, on average.
fn ways_in_skin(settings: OpenPbr) -> vec3f {
    return max(settings.subsurface_radius, 0.0) * max(settings.subsurface_radius_scale, vec3f(0.0));
}

// Paths have to stay clear of the walls, so much shorter ways than that cannot be followed.
fn shortest_way(surface: Surface) -> f32 {
    return 4.0 * clearance(surface);
}

fn is_deep(surface: Surface, settings: OpenPbr) -> bool {
    return any(ways_in_skin(settings) > vec3f(shortest_way(surface)));
}

// Such that a thick block has the color of the settings. The formula is by van de Hulst, turned
// around by Kulla and Conty in "Revisiting Physically Based Shading at Imageworks" (2017). For
// light that goes in like here, the block is up to 0.002 too bright, and that only in dark colors.
//
// Where light mostly goes on nearly straight, it turns less often here instead, but then evenly in
// all directions. That looks the same from a few turns on, and takes a fraction of the steps.
fn skin_of(surface: Surface, settings: OpenPbr) -> Skin {
    let color = saturate(settings.subsurface_color);
    let s = 4.09712 + 4.20863 * color - sqrt(9.59217 + (41.6808 + 17.7126 * color) * color);
    let lost = saturate(s * s);
    let g = clamp(settings.subsurface_scatter_anisotropy, -MOST_ANISOTROPY, MOST_ANISOTROPY);
    let ways = max(ways_in_skin(settings), vec3f(shortest_way(surface)));
    return Skin((1.0 - g) / (1.0 - g * lost) / ways, 1.0 - lost);
}
