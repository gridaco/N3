// Skies with a picture. Their light comes from infinitely far away, like that of a sun.
//
// Bright directions have to be chosen more often than dark ones. How often is written in a
// table with several levels, which `chances.wgsl` makes. On the way from the last level to
// the first, each step chooses one of four parts of the sky by its weight. After Clarberg and
// others, "Wavelet Importance Sampling" (2005).

// Where a direction is on the picture: (0, 0) is its upper left corner, and (1, 1) is
// opposite of it.
fn place_on_dome(light: Light, direction: vec3f) -> vec2f {
    let local = vec3f(dot(direction, light.right), dot(direction, light.up), dot(direction, light.center));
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

// More than any table has.
const MOST_LEVELS = 16u;

fn point_on_dome(light: Light, u: vec2f) -> Towards {
    let levels = textureNumLevels(textures[light.chances]);
    var cell = vec2u(0u);
    var rest = u;
    for (var i = 1u; i <= min(levels, MOST_LEVELS); i++) {
        let weights = textureLoad(textures[light.chances], cell, levels - i);
        let row = choose(weights.x + weights.y, weights.z + weights.w, rest.y);
        let columns = select(weights.xy, weights.zw, row.which == 1u);
        let column = choose(columns.x, columns.y, rest.x);
        cell = 2u * cell + vec2u(column.which, row.which);
        rest = vec2f(column.rest, row.rest);
    }
    let density = density_of_cell(light, cell);
    if density <= 0.0 {
        return NOT_IN_SIGHT;
    }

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

fn dome_density(light: Light, direction: vec3f) -> f32 {
    let grid = grid_of(light);
    let cell = min(vec2u(place_on_dome(light, direction) * vec2f(grid)), grid - 1u);
    return density_of_cell(light, cell);
}

// The mean of all directions and of the three colors.
fn mean_of_dome(light: Light) -> f32 {
    let last = textureNumLevels(textures[light.chances]) - 1u;
    let sum = dot(textureLoad(textures[light.chances], vec2u(0u), last), vec4f(1.0));
    // The table has all pixels in it, each multiplied by the sine of its angle to a pole. The
    // mean of that sine is 2 / PI.
    let pixels = vec2f(textureDimensions(textures[light.picture]));
    return sum * PI / (6.0 * pixels.x * pixels.y);
}

// How many cells the sky is divided into. Each pixel of the first level has four.
fn grid_of(light: Light) -> vec2u {
    return 2u * textureDimensions(textures[light.chances], 0);
}

// Inside a cell, every direction is equally likely.
fn density_of_cell(light: Light, cell: vec2u) -> f32 {
    let last = textureNumLevels(textures[light.chances]) - 1u;
    let all_weights = dot(textureLoad(textures[light.chances], vec2u(0u), last), vec4f(1.0));
    if all_weights <= 0.0 {
        return 0.0;
    }
    let weights = textureLoad(textures[light.chances], cell / 2u, 0);
    let weight = weights[(cell.x & 1u) + 2u * (cell.y & 1u)];
    let grid = grid_of(light);
    let covers = 2.0 * PI / f32(grid.x) * height_of_row(cell.y, grid);
    return weight / all_weights / covers;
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
