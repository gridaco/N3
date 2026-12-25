// Which lights does a ray cross? On its way through the tree of all lights, it leaves out every
// branch whose box it misses.

struct Crossing {
    distance: f32,
    // The light's row in the table, or NO_LIGHT.
    row: u32,
    // The node of the tree after that light.
    after: u32,
}

const NO_LIGHT = 0xffffffffu;

// Lamps often lie in the surface of a ceiling. Rounding must not put them behind it, so a ray
// that gets this far has reached its lamp. The same share as in pbrt.
const ALMOST_THERE = 0.9999;

// The next light in the tree, from this node on, that a ray crosses if it gets as far as `reach`.
// It has nothing to do with which one is closer.
fn next_crossing(ray: Ray, reach: f32, start: u32) -> Crossing {
    // What is infinitely far away is only seen where nothing is in the way.
    let end = select(surroundings.first_far, surroundings.light_nodes, reach == FARTHEST);
    let farthest = min(reach, 0.5 * FARTHEST) / ALMOST_THERE;
    let inverse = safe_inverse(ray.direction);
    var node = start;
    while node < end && may_do(1u, WORK_PER_LIGHT) {
        let branch = light_tree[node];
        let is_far = node >= surroundings.first_far;
        if !is_far && distance_to_box(branch.low, branch.high, ray.origin, inverse, 0.0, farthest) == MISSED {
            node = branch.after;
            continue;
        }
        node++;
        if node == branch.after {
            let distance = cross_light(surroundings.lights[branch.light_row], ray);
            if distance >= 0.0 && ALMOST_THERE * distance < reach {
                return Crossing(distance, branch.light_row, node);
            }
        }
    }
    return Crossing(FARTHEST, NO_LIGHT, end);
}

// The closest light on a line of sight. To the camera, lights are solid. A sun is behind
// everything else, and a dome is not a thing that somebody could point at. Of several suns, it is
// the first one in the table.
fn light_in_sight(ray: Ray, reach: f32) -> Crossing {
    var closest = Crossing(FARTHEST, NO_LIGHT, 0u);
    var next = next_crossing(ray, reach, 0u);
    while next.row != NO_LIGHT {
        let light = surroundings.lights[next.row];
        let is_first = next.distance == closest.distance && next.row < closest.row;
        let is_closer = next.distance < closest.distance || is_first;
        if light.seen_by_camera == 1u && light.form != DOME && is_closer {
            closest = next;
        }
        next = next_crossing(ray, min(reach, closest.distance), next.after);
    }
    return closest;
}

// What the camera sees where nothing is in the way. Whatever is infinitely far away adds up.
fn sky_in_sight(ray: Ray) -> vec3f {
    var sum = surroundings.backdrop;
    var next = next_crossing(ray, FARTHEST, surroundings.first_far);
    while next.row != NO_LIGHT {
        let light = surroundings.lights[next.row];
        if light.seen_by_camera == 1u {
            sum += radiance_against(light, ray.direction);
        }
        next = next_crossing(ray, FARTHEST, next.after);
    }
    return sum;
}
