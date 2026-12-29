// Which lights does a ray cross? On its way through the tree of all lights, it leaves out every
// branch whose box it misses.

struct Crossing {
    distance: f32,
    // The light's row in the table, or NO_LIGHT.
    row: u32,
    // The node of the tree after that light.
    after: u32,
    // Fraction of a small beam. One for an ordinary ray.
    covered: f32,
}

const NO_LIGHT = 0xffffffffu;

// The next light in the tree, from this node on, that a ray crosses if it gets as far as `reach`.
// It has nothing to do with which one is closer.
fn next_crossing(ray: Ray, reach: f32, start: u32) -> Crossing {
    return in_beam(ray, reach, start, 0.0);
}

// The part of a unit disc covered by one of radius r, distance d between
// the centers. When neither fits in the other, add the two circular
// segments. Use one calculation for all sizes of both lamp and aperture.
fn disc_covered(d: f32, r: f32) -> f32 {
    if d >= 1.0 + r {
        return 0.0;
    }
    if d <= abs(1.0 - r) {
        return min(1.0, r * r);
    }
    let x = (d * d + (1.0 - r) * (1.0 + r)) / (2.0 * d);
    let y = sqrt(max(0.0, 1.0 - x * x));
    let a = atan2(y, x);
    let b = atan2(y, d - x);
    return saturate((a + r * r * b - d * y) / PI);
}

// A small cone after a polished surface can overlap a light that its
// center misses. Only used in empty space, for lamps wholly in reach.
// Use the angle also when culling a whole branch.
fn in_beam(ray: Ray, reach: f32, start: u32, spread: f32) -> Crossing {
    // What is infinitely far away is only seen where nothing is in the way.
    let end = select(surroundings.first_far, surroundings.light_nodes_end, reach == FARTHEST);
    let farthest = min(reach, 0.5 * FARTHEST) / ALMOST_THERE;
    let inverse = safe_inverse(ray.direction);
    var node = start;
    while node < end && may_do(1u, WORK_PER_LIGHT) {
        let branch = light_tree[node];
        let is_far = node >= surroundings.first_far;
        var box = branch;
        if spread > 0.0 && !is_far {
            let far = length(branch.middle - ray.origin) + length(branch.half);
            box.half += vec3f(spread * far);
        }
        // What glows is met, not crossed.
        if (branch.what & GLOWS) != 0u
            || (!is_far && misses(box, ray.origin, inverse, farthest)) {
            node = branch.after;
            continue;
        }
        node++;
        if node == branch.after {
            let lamp = surroundings.lights[branch.what];
            var distance = cross_light(lamp, ray);
            var covered = 1.0;
            if spread > 0.0 && lamp.form == BALL {
                let toward = lamp.center - ray.origin;
                let ahead = dot(toward, ray.direction);
                let far = length(toward);
                let radius = far * spread;
                // On the tangent plane, to first order in the angles.
                // Big lights and rays from inside keep the exact test.
                if ahead > 0.0 && lamp.radius < 0.2 * far && radius > 0.0
                    && far + lamp.radius < min(reach, ray.t_max) && far - lamp.radius > ray.t_min {
                    let miss = length(toward - ahead * ray.direction);
                    covered = disc_covered(miss / radius, lamp.radius / radius);
                    distance = select(-1.0, far, covered > 0.0);
                }
            }
            if distance >= 0.0 && ALMOST_THERE * distance < reach {
                may_do(0u, WORK_PER_CROSSED_LIGHT);
                return Crossing(distance, branch.what, node, covered);
            }
        }
    }
    return Crossing(FARTHEST, NO_LIGHT, end, 1.0);
}

// Whether a ray does not get to the box around a branch.
fn misses(branch: LightNode, origin: vec3f, inverse: vec3f, farthest: f32) -> bool {
    let middle = (branch.middle - origin) * inverse;
    let half = branch.half * abs(inverse);
    let near = middle - half;
    // A little farther than computed, so that rounding never hides a box.
    let far = (middle + half) * 1.0000005;
    let enter = max(max(near.x, near.y), max(near.z, 0.0));
    let leave = min(min(far.x, far.y), min(far.z, farthest));
    return enter > leave;
}

// The closest light on a line of sight. To the camera, lights are solid. A sun is behind
// everything else, and a dome is not a thing that somebody could point at. Of several suns, it is
// the first one in the table.
fn light_in_sight(ray: Ray, reach: f32) -> Crossing {
    var closest = Crossing(FARTHEST, NO_LIGHT, 0u, 1.0);
    var next = next_crossing(ray, reach, surroundings.first_light_node);
    while next.row != NO_LIGHT {
        let light = surroundings.lights[next.row];
        let is_first = next.distance == closest.distance && next.row < closest.row;
        let is_closer = next.distance < closest.distance || is_first;
        if is_seen(light) && light.form != DOME && is_closer {
            closest = next;
        }
        next = next_crossing(ray, min(reach, closest.distance), next.after);
    }
    return closest;
}

// What the camera sees where nothing is in the way. Whatever is infinitely far away adds up.
// `is_nothing` can be true for it.
fn sky_in_sight(ray: Ray) -> vec3f {
    var sum = surroundings.backdrop;
    var next = next_crossing(ray, FARTHEST, surroundings.first_far);
    while next.row != NO_LIGHT {
        let light = surroundings.lights[next.row];
        if is_seen(light) {
            sum = select(sum, vec3f(0.0), is_nothing(sum)) + radiance_against(light, ray.direction);
        }
        next = next_crossing(ray, FARTHEST, next.after);
    }
    return sum;
}

// Whether the camera sees it.
fn is_seen(light: Light) -> bool {
    return light.seen_by_camera == 1u && !is_light_left_out(light.index);
}
