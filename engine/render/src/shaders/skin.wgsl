// Light that goes below the skin of things: of a hand, of wax, of marble.
//
// It goes in where the matte part of a surface would send it on, and bends there (see `into_skin`).
// `walk_below.wgsl` follows it from turn to turn until it comes out again at another place, and
// `out_of_skin.wgsl` sends it on from there like from a matte surface. So where light does not get
// far below, this looks nearly like something matte.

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

// OpenPBR wants that a thick block without a surface has the color of the settings under an even
// sky. The formula is by van de Hulst, turned around by Kulla and Conty in "Revisiting Physically
// Based Shading at Imageworks" (2017). It is off by up to 0.002, and that only in dark colors.
//
// Below a surface that bends light, more of it is lost: with an index of 1.5, a color of 0.5 looks
// like 0.46. Cycles draws skin in the same way, and leaves out what the surface would mirror back
// into it, too.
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
