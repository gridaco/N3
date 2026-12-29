// What the passes of one slice hand to each other.
//
// Light is followed backwards: from the camera into the scene, from surface to surface,
// until a path finds where the light comes from. A slice is a group of paths, and it
// goes through these passes:
//
//   start                      forgets what other slices left behind
//   look_around                only if light changes in something close to the camera: is the
//                              camera in there?
//   begin                      every path starts at the camera
//   look, note                 only once for each picture: what is in the middle of
//                              each pixel?
//   search, shade, search      once for every surface a path may meet: what does it
//                              meet, what happens there, and is anything between it
//                              and the lamp it picked?
//   glow                       if it picked something that glows instead: how bright is that?
//   walk                       beside the search, for paths that have gone below the skin of
//                              something: where do they come out?
//   sort                       only for some pictures: in which layer is what the paths
//                              found, and which thing did they see first?
//   finish                     what the paths found goes into the picture
//
// Paths end at different times. So `count` runs in between and makes the next passes
// visit only the ones that go on. There is a `shade` for each kind of material, and
// `count_kinds` makes each visit only what it is made for.
//
// Searching is kept apart from shading. Both stay small, and rays go through memory in
// between, where tests can look at them.

struct View {
    // Camera to world, three rows.
    to_world: array<vec4f, 3>,
    window_low: vec2f,
    window_high: vec2f,
    size: vec2u,
    near: f32,
    far: f32,
    max_bounces: u32,
    seed: u32,
    // 1: lines of sight run side by side. 0: they start in one point.
    parallel: u32,
    // How far apart in the picture tiles are that follow each other.
    tile_step: u32,
    // Where in their pixels all lines of sight are, seen from the middle. `spread` is 1 when the
    // pixel filter spreads them around that place, or 0.
    place_in_pixel: vec2f,
    spread: f32,
    // Half the width of the opening in the lens. Zero: all lines of sight go through its middle.
    lens_radius: f32,
    // One divided by how far straight ahead things are sharp.
    one_by_focus: f32,
    // Where the lights start in `left_out`. Zero: nothing is left out.
    first_light_left_out: u32,
    // 1: light changes on its way through some things, and `insides` has a row for every path.
    has_insides: u32,
    // 1: the camera is or may be in one of them. The last row of `insides` says in which.
    is_in_something: u32,
    // How often a path may turn in clouds. Zero: there are no clouds.
    max_turns: u32,
    // How often it may turn when it goes below the skin of something, see `walk_below.wgsl`.
    max_turns_below: u32,
    // 1: something lets light through, so it matters what touches what. `start_of` knows on what
    // the rays of each path start.
    has_starts: u32,
    // 1: keep the colors behind polished surfaces for a small moving picture.
    optical_guides: u32,
}

// The part of the picture these passes work on.
struct Slice {
    first_cell: u32,
    count: u32,
    sample: u32,
    serial: u32,
    // A slice that turns out to be more work than this is given up.
    most_work: u32,
    // How many the card had given up as far as the host knew when it made this slice.
    given_up: u32,
    // After so many rounds, the last paths end when fewer than one in so many is left of those that
    // have met something.
    patience: u32,
    few: u32,
}

struct Path {
    origin: vec3f,
    // How often it has stopped at a surface or turned in a cloud, in the lowest eight bits, and
    // above them what `asks_from` says about the last time. Or one of the marks below.
    stops: u32,
    direction: vec3f,
    // How likely this direction was, per solid angle.
    density: f32,
    // How much of the light it finds from here on reaches the camera.
    carries: vec3f,
    pixel: u32,
    // The light so far. `is_nothing` is true for it when there was nothing in its way from the
    // camera on, not even a backdrop.
    found: vec3f,
    // How much of the pixel's guides it has still to find, as a color in the lowest 24 bits.
    // Zero: they are complete, or nobody wants them. The bits above say which rays it is one
    // of, once it has met something, and the last one is for IN_A_CROWD.
    guides: u32,
}

// Where the path has stopped last, there may be other surfaces in the same place. See `starts.wgsl`.
const IN_A_CROWD = 0x80000000u;

// Its cell lies beyond the edge of the picture.
const OUTSIDE = 0xffffffffu;
// Something went wrong on the way. It does not count.
const BROKEN = 0xfffffffeu;

// Light that reaches a path from a lamp, unless something is in its way.
struct ShadowRay {
    origin: vec3f,
    // Zero: there is no such light.
    distance: f32,
    direction: vec3f,
    path: u32,
    light: vec3f,
    // Zero: it goes to a lamp. Otherwise to a point on something that glows, and `hits` says
    // which, at this place counted from 1. Then `light` is only a share of what comes from there.
    // The highest eight bits say which rays such a one is one of, as in `roles.wgsl`.
    goal: u32,
}

// All but the highest eight bits.
const GOAL = 0xffffffu;

// Whether a program knows that light can change in things. When nothing does that, one that does not
// know is faster.
override HAS_INSIDES: bool = true;

// What a path is in, besides air: colored glass, and maybe a drink in it. There are four places,
// and more than that only a path in a very strange scene would need. `insides.wgsl` fills them.
struct Insides {
    // The rows of the objects whose walls are around it, or NOBODY where a place is free.
    objects: vec4u,
    // The same for the ray to a light that the path has sent off last.
    of_shadow_ray: vec4u,
    // What it is like in each of them. Says nothing where a place is free.
    things: array<Inside, 4>,
    // How far the path gets before it turns in a cloud, if it does not meet anything else. Counts
    // like the distance of a hit.
    reach: f32,
    // How often it has done that.
    turns: u32,
    // The path has left a wall, and starts so many meters behind it. That is a part of its way.
    behind_wall: f32,
}

// A path that goes below the skin of something. `walk_below.wgsl` finds out where it comes out
// again.
struct WayBelow {
    // As in `Skin`.
    extinction: vec3f,
    // Where it goes in, as in `Hit`.
    object: u32,
    albedo: vec3f,
    triangle: u32,
    // Upright on the surface there.
    upright: vec3f,
    // It starts so far below the surface, to be clear of it.
    clear: f32,
    weights: vec2f,
}

fn is_among(objects: vec4u, object: u32) -> bool {
    return any(objects == vec4u(object));
}

// How many kinds of things there are that a path can meet, each with its own shading program:
// those of materials, a cloud, and a place where it comes out of the skin of something.
const KINDS = 9u;
const CLOUD = 7u;
const EXIT = 8u;

// What `next_number` counts in each round: paths, shadow rays and paths below the skin for the next
// passes, those of this round that some thread has taken, and for each kind of material the paths
// that have met it.
const NEXT_PATHS = 0u;
const NEXT_SHADOW_RAYS = 1u;
const NEXT_BELOW = 2u;
const TAKEN_PATHS = 3u;
const TAKEN_SHADOW_RAYS = 4u;
const TAKEN_BELOW = 5u;
const MET = 6u;

// The work that waits for the passes of this round, and for the next round.
struct Waiting {
    paths: u32,
    shadow_rays: u32,
    below: u32,
    // Which of the first two lists names the paths of this round. The other one fills up.
    half: u32,
    // What all threads of the slice have done so far, in the unit of `work.wgsl`.
    work: atomic<u32>,
    // The most steps of one thread that others had to wait for in this round, and their sum over
    // the rounds before.
    longest: atomic<u32>,
    waited: u32,
    // How many rounds have begun, and how few paths are not worth another one.
    rounds: u32,
    fewest: u32,
    counts: array<atomic<u32>, MET + KINDS>,
    // Several lists, each as long as the slice has paths. The first two name paths, and those that
    // are below the skin of something from the end on. The others, one for each kind of material,
    // say which of this round's paths have met it. The last ones, for clouds and for skin, are only
    // there if there is any. Behind them all is a `Start` for each path, if there `has_starts`.
    list: array<u32>,
}

// What becomes of the picture.
struct Receipt {
    // How many cells of the picture have their first sample. `cover.wgsl` asks for it, too, and
    // knows that it comes first.
    begun_cells: u32,
    // The last slice that has come to its end.
    serial: u32,
    // How many samples went wrong.
    broken: atomic<u32>,
    // How much the last slice took, and how many steps its passes had to wait for their
    // slowest threads.
    work: u32,
    waited: u32,
    // How many slices were too much work.
    given_up: u32,
}

// Instead of the work of a slice that was not even started.
const NOT_STARTED = 0xffffffffu;

@group(0) @binding(0) var<uniform> view: View;
@group(0) @binding(1) var<uniform> slice: Slice;
@group(0) @binding(2) var<storage, read> pixel_filter: array<f32>;
@group(0) @binding(3) var<storage, read_write> paths: array<Path>;
@group(0) @binding(4) var<storage, read_write> hits: array<Hit>;
@group(0) @binding(5) var<storage, read_write> shadow_rays: array<ShadowRay>;
@group(0) @binding(6) var<storage, read_write> film: array<Exposed>;
@group(0) @binding(7) var<storage, read_write> first_hits: array<FirstHit>;
@group(0) @binding(8) var<storage, read_write> receipt: Receipt;
@group(0) @binding(9) var<storage, read_write> waiting: Waiting;
// What the camera looks through although it is there: one bit for each object of the scene, and
// then one for each light.
@group(0) @binding(10) var<storage, read> left_out: array<u32>;
@group(0) @binding(11) var<storage, read_write> insides: array<Insides>;
@group(0) @binding(12) var<storage, read_write> ways_below: array<WayBelow>;

// All threads of the card have to wait in line for a number that they share. So those that run
// together, in a subgroup, send one of them for all, here and in `next_number`.

// Adds up the work of all threads. False: it is more than the slice may take.
fn share_work(work: u32, steps: u32) -> bool {
    let work_of_all = subgroupAdd(work);
    let most_steps = subgroupMax(steps);
    var sum = 0u;
    if subgroupExclusiveAdd(1u) == 0u {
        atomicMax(&waiting.longest, most_steps);
        sum = atomicAdd(&waiting.work, work_of_all) + work_of_all;
    }
    return subgroupBroadcastFirst(sum) < slice.most_work;
}

// Each thread that asks gets another number, from zero on. Threads that ask together must ask for
// the same count. And whoever asks right before it leaves a loop asks together with all others that
// leave it, also earlier or later.
fn next_number(count: u32) -> u32 {
    let before = subgroupExclusiveAdd(1u);
    let all = subgroupAdd(1u);
    var first = 0u;
    if before == 0u {
        first = atomicAdd(&waiting.counts[count], all);
    }
    return subgroupBroadcastFirst(first) + before;
}

fn threads_with(what: bool) -> u32 {
    return subgroupAdd(select(0u, 1u, what));
}

// The slice is much more work than anybody expected. From here on all passes return at
// once, and nothing of it gets into the picture. The host sees it on the receipt and comes
// back with smaller slices.
//
// Others of the same size may be on their way already. They are not even started.
fn is_given_up() -> bool {
    return atomicLoad(&waiting.work) >= slice.most_work;
}

// The path that number `at` of this round is about.
fn path_at(at: u32) -> u32 {
    return waiting.list[waiting.half * slice.count + at];
}

// Where the list for a kind of material starts.
fn list_of(kind: u32) -> u32 {
    return (2u + kind) * slice.count;
}

// See `starts.wgsl`.
fn first_word_of_start(path: u32) -> u32 {
    return (2u + KINDS) * slice.count + 2u * path;
}

// Once somebody knows how far off the surface the next rays start.
fn set_start_off(path: u32, off: f32) {
    let word = first_word_of_start(path) + 1u;
    let rounding = unpack2x16float(waiting.list[word]).y / LENGTHS_PER_METER;
    waiting.list[word] = two_lengths(off, max(off, rounding));
}

fn two_lengths(off: f32, rounding: f32) -> u32 {
    return pack2x16float(min(LENGTHS_PER_METER * vec2f(off, rounding), vec2f(65000.0)));
}

// That word has two lengths, in this part of a meter. So small numbers have room for that, from
// a millionth of a meter to sixty of them.
const LENGTHS_PER_METER = 1024.0;

fn path_goes_on(path: u32) {
    waiting.list[(1u - waiting.half) * slice.count + next_number(NEXT_PATHS)] = path;
}

// The same for a path that is below the skin of something.
fn path_goes_below(path: u32) {
    waiting.list[(1u - waiting.half) * slice.count + below_number(next_number(NEXT_BELOW))] = path;
}

// Where such a path is in the list. No path is there twice, so both ends of it never meet.
fn below_number(number: u32) -> u32 {
    return slice.count - 1u - number;
}

// Tiles of 32 by 32 pixels are spread over the picture. In a tile, blocks of 8 by 8 follow
// each other, one for each group of threads.
fn pixel_of(cell: u32) -> vec2u {
    let tiles = (view.size + 31u) / 32u;
    let tile = tile_at(cell / 1024u, tiles.x * tiles.y);
    let block = cell / 64u;
    return 32u * vec2u(tile % tiles.x, tile / tiles.x)
        + 8u * vec2u(block % 4u, block / 4u % 4u)
        + vec2u(cell % 8u, cell / 8u % 8u);
}

// Tiles that follow each other are `tile_step` apart, when they are read like a page. In two
// parts, because for the largest pictures the product does not fit into 32 bits.
fn tile_at(index: u32, count: u32) -> u32 {
    let high = (index >> 9u) * view.tile_step % count;
    let low = (index & 511u) * view.tile_step;
    return ((high << 9u) + low) % count;
}

// The line along which the camera sees a place in the picture. One unit of its direction
// is one meter straight ahead, which is what near, far and depth are measured in.
struct Sight {
    origin: vec3f,
    direction: vec3f,
}

// `spot` is where the line goes through the lens, seen from its middle. All lines for the same
// place meet again where things are sharp.
fn sight_through(place: vec2f, spot: vec2f) -> Sight {
    let share = place / vec2f(view.size);
    let window = mix(view.window_low, view.window_high, vec2f(share.x, 1.0 - share.y));
    var start = spot;
    var slope = window;
    if view.parallel == 1u {
        start += window;
        slope = vec2f(0.0);
    }
    slope -= spot * view.one_by_focus;
    return Sight(camera_to_world(vec4f(start, 0.0, 1.0)), camera_to_world(vec4f(slope, -1.0, 0.0)));
}

// What the middle of a pixel looks along, through the middle of the lens.
fn middle_ray(pixel: vec2u) -> Ray {
    let sight = sight_through(vec2f(pixel) + 0.5, vec2f(0.0));
    return Ray(sight.origin, view.near, sight.direction, view.far);
}

fn camera_to_world(v: vec4f) -> vec3f {
    return vec3f(dot(view.to_world[0], v), dot(view.to_world[1], v), dot(view.to_world[2], v));
}

fn is_object_left_out(object: u32) -> bool {
    return view.first_light_left_out > 0u && is_marked(0u, object);
}

fn is_light_left_out(light: u32) -> bool {
    return view.first_light_left_out > 0u && is_marked(view.first_light_left_out, light);
}

fn is_marked(first_word: u32, index: u32) -> bool {
    return extractBits(left_out[first_word + index / 32u], index % 32u, 1u) == 1u;
}

fn stops_of(path: Path) -> u32 {
    return path.stops & 0xffu;
}

// Which rays a path is one of, as in `roles.wgsl`.
fn rays_of(path: Path) -> u32 {
    return select(extractBits(path.guides, 24u, 7u), RAYS_CAMERA, path.stops == 0u);
}

fn ray_of(index: u32, path: Path) -> Ray {
    let reach = way_to_turn(index);
    if path.stops == 0u {
        return Ray(path.origin, view.near, path.direction, min(view.far, reach));
    }
    return Ray(path.origin, 0.0, path.direction, reach);
}

// How far a path gets before it turns in a cloud, if it meets nothing before.
fn way_to_turn(index: u32) -> f32 {
    if !HAS_INSIDES || view.max_turns == 0u {
        return FARTHEST;
    }
    return insides[index].reach;
}

// How far a ray gets.
fn reach_of(hit: Hit) -> f32 {
    return select(hit.distance, FARTHEST, hit.distance < 0.0);
}
