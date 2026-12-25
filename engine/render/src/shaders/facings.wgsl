// Tables that say how often a surface should choose each part of a sky with a picture. There is
// one for every way to face, and all of them are on one texture. `chances.wgsl` makes them, and
// `dome.wgsl` uses them.

// So many ways to face there are along each side of a square. Below them are as many again, for
// open surfaces: light from behind counts for those as well. Matches `FACINGS` in `chances.rs`.
const FACINGS = 33u;

// So many rows of pixels a table has on its first level, and twice as many columns. Every pixel
// has four parts of the sky. Matches `TABLE` in `chances.rs`.
const TABLE = 8u;

// On the last level, a table has one pixel for each half of the sky.
const TABLE_LEVELS = 4u;

// Which table is for a surface. They are counted from the left and from above.
fn table_facing(direction: vec3f, is_open: bool) -> vec2u {
    let place = round((0.5 + 0.5 * flattened(direction)) * f32(FACINGS - 1u));
    return vec2u(place) + vec2u(0u, select(0u, FACINGS, is_open));
}

// Where a surface faces that the table fits best.
fn facing_of(table: vec2u) -> vec3f {
    let place = vec2f(f32(table.x), f32(table.y % FACINGS)) / f32(FACINGS - 1u);
    return unfolded(2.0 * place - 1.0);
}

// The first pixel of a table on one of its levels.
fn corner_of(table: vec2u, level: u32) -> vec2u {
    return table * (vec2u(2u * TABLE, TABLE) >> vec2u(level));
}
