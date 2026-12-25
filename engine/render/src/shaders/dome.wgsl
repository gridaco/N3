// Skies with a picture. Their light comes from infinitely far away, like that of a sun.
//
// A surface should mostly ask the directions that give it much light. So it first chooses one of
// 512 parts of the sky, for which there is a table for every way to face, and then a direction in
// this part: the brighter, the more often. Both tables have several levels, which `chances.wgsl`
// makes. On the way from the last level to the first, each step chooses one of four areas by its
// weight. After Clarberg and others, "Wavelet Importance Sampling" (2005).
//
// A place in a cloud faces nowhere. It wants light from all parts of the sky alike, and the second
// table also knows how bright those are.

// Where a direction is on the picture: (0, 0) is its upper left corner, and (1, 1) is
// opposite of it.
fn place_on_dome(light: Light, direction: vec3f) -> vec2f {
    let local = turned_with(light, direction);
    // Straight up and down, every longitude is right.
    let is_pole = all(local.xz == vec2f(0.0));
    let longitude = select(atan2(local.x, local.z), 0.0, is_pole);
    return vec2f(0.5 - longitude / (2.0 * PI), atan2(length(local.xz), local.y) / PI);
}

// Beyond the left edge, the picture goes on at the right one.
const AROUND = vec2u(BEYOND_REPEAT, BEYOND_CLAMP);

fn color_of_dome(light: Light, direction: vec3f) -> vec3f {
    let place = place_on_dome(light, direction);
    return read_texture(light.picture, vec2f(place.x, 1.0 - place.y), AROUND, vec4f(0.0)).rgb;
}

// Which of the tables is for a surface.
fn table_for(light: Light, receiver: Receiver) -> vec2u {
    return table_facing(turned_with(light, receiver.facing), receiver.is_open);
}

// A direction as the picture knows it: +Y is straight up, and +Z is in the middle.
fn turned_with(light: Light, direction: vec3f) -> vec3f {
    return vec3f(dot(direction, light.right), dot(direction, light.up), dot(direction, light.center));
}

// One of the parts of the sky, for a surface.
fn part_by_chance(light: Light, table: vec2u, u: vec2f) -> Area {
    let halves = corner_of(table, TABLE_LEVELS - 1u);
    let left = dot(textureLoad(textures[light.facings], halves, TABLE_LEVELS - 1u), vec4f(1.0));
    let right = dot(textureLoad(textures[light.facings], halves + vec2u(1u, 0u), TABLE_LEVELS - 1u), vec4f(1.0));
    let half = choose(left, right, u.x);
    var area = Area(vec2u(half.which, 0u), vec2f(half.rest, u.y));
    for (var above = TABLE_LEVELS; above > 0u; above--) {
        let pixel = corner_of(table, above - 1u) + area.cell;
        area = one_of_four(area, textureLoad(textures[light.facings], pixel, above - 1u));
    }
    return area;
}

fn point_on_dome(light: Light, receiver: Receiver, u: vec2f) -> Towards {
    var area = Area(vec2u(0u), u);
    var level = textureNumLevels(textures[light.chances]);
    if !is_in_cloud(receiver) {
        area = part_by_chance(light, table_for(light, receiver), u);
        level = level_of_parts(light);
    }
    for (var above = level; above > 0u; above--) {
        area = one_of_four(area, textureLoad(textures[light.chances], area.cell, above - 1u));
    }
    let density = density_of_cell(light, receiver, area.cell);
    if density <= 0.0 {
        return NOT_IN_SIGHT;
    }

    let cell = area.cell;
    let rest = area.rest;
    let grid = grid_of(light);
    let longitude = 2.0 * PI * (0.5 - (f32(cell.x) + rest.x) / f32(grid.x));
    // Counted from the closer pole, because small angles have more digits.
    let row = min(cell.y, grid.y - 1u - cell.y);
    let step = PI / f32(grid.y);
    let to_edge = sin(0.5 * step * f32(row));
    let below_one = 2.0 * to_edge * to_edge + rest.y * height_of_row(row, grid);
    let height = 1.0 - below_one;
    let aside = sqrt(below_one * (2.0 - below_one));
    let up = select(-height, height, row == cell.y);
    let direction = aside * sin(longitude) * light.right + up * light.up + aside * cos(longitude) * light.center;
    return Towards(direction, FARTHEST, density);
}

struct Area {
    // Counted in areas of its size from the upper left corner of the sky.
    cell: vec2u,
    // What is left of the random numbers.
    rest: vec2f,
}

// One of the four that an area is divided into, by their weights.
fn one_of_four(area: Area, weights: vec4f) -> Area {
    let row = choose(weights.x + weights.y, weights.z + weights.w, area.rest.y);
    let columns = select(weights.xy, weights.zw, row.which == 1u);
    let column = choose(columns.x, columns.y, area.rest.x);
    return Area(2u * area.cell + vec2u(column.which, row.which), vec2f(column.rest, row.rest));
}

fn dome_density(light: Light, receiver: Receiver, direction: vec3f) -> f32 {
    let grid = grid_of(light);
    let cell = min(vec2u(place_on_dome(light, direction) * vec2f(grid)), grid - 1u);
    return density_of_cell(light, receiver, cell);
}

// The mean of all directions and of the three colors.
fn mean_of_dome(light: Light) -> f32 {
    // The table has all pixels in it, each multiplied by the sine of its angle to a pole. The
    // mean of that sine is 2 / PI.
    let pixels = vec2f(textureDimensions(textures[light.picture]));
    return weight_of_all(light) * PI / (6.0 * pixels.x * pixels.y);
}

// The sum of the weights of all parts of the sky.
fn weight_of_all(light: Light) -> f32 {
    let last = textureNumLevels(textures[light.chances]) - 1u;
    return dot(textureLoad(textures[light.chances], vec2u(0u), last), vec4f(1.0));
}

// How many cells the sky is divided into. Each pixel of the first level has four.
fn grid_of(light: Light) -> vec2u {
    return 2u * textureDimensions(textures[light.chances], 0);
}

// The level that has the weights of the parts of the sky.
fn level_of_parts(light: Light) -> u32 {
    return firstTrailingBit(textureDimensions(textures[light.chances], 0).y / TABLE);
}

// Inside a cell, every direction is equally likely.
fn density_of_cell(light: Light, receiver: Receiver, cell: vec2u) -> f32 {
    // Of the part of the sky that it is chosen from.
    var chance = 1.0;
    var weight = 0.0;
    if is_in_cloud(receiver) {
        weight = weight_of_all(light);
    } else {
        let level = level_of_parts(light);
        let part = cell >> vec2u(level);
        chance = one_weight(light.facings, corner_of(table_for(light, receiver), 0u), part, 0u);
        weight = one_weight(light.chances, vec2u(0u), part, level);
    }
    if weight <= 0.0 {
        return 0.0;
    }
    let grid = grid_of(light);
    let covers = 2.0 * PI / f32(grid.x) * height_of_row(cell.y, grid);
    return chance * one_weight(light.chances, vec2u(0u), cell, 0u) / weight / covers;
}

fn one_weight(texture: u32, corner: vec2u, cell: vec2u, level: u32) -> f32 {
    let weights = textureLoad(textures[texture], corner + cell / 2u, level);
    return weights[(cell.x & 1u) + 2u * (cell.y & 1u)];
}

// How much the cosine of the angle to a pole changes from one edge of a row to the other. As
// a difference it would have too few digits.
fn height_of_row(row: u32, grid: vec2u) -> f32 {
    let step = PI / f32(grid.y);
    return 2.0 * sin(step * (f32(row) + 0.5)) * sin(0.5 * step);
}

struct Chosen {
    // 0 or 1.
    which: u32,
    // What is left of the random number: again one between 0 and 1.
    rest: f32,
}

const ALMOST_ONE = 0.99999994;

// Chooses one of two by their weights.
fn choose(first: f32, second: f32, u: f32) -> Chosen {
    let share = first / (first + second);
    if u < share {
        return Chosen(0u, min(u / share, ALMOST_ONE));
    }
    return Chosen(1u, min((u - share) / (1.0 - share), ALMOST_ONE));
}
