// What is in front of what, for a ray that goes through one surface after the other.
//
// If a scene is `ORDERED`, some of its surfaces are in front of others in the same place. Rounding
// keeps those apart, and to find out what belongs together takes time. If not, only what a ray
// meets at exactly the same distance is in the same place, and nobody knows what comes first. But
// the ray goes through all of it.

// Of surfaces in the same place, the one with the smallest rank is in front.
fn rank_of(role: u32) -> u32 {
    return role >> 6u;
}

// Where a ray meets a surface, and all that decides what is in front of what.
struct Place {
    // In units of the ray's direction. Negative: there is no surface.
    distance: f32,
    rank: u32,
    object: u32,
    // How far rounding may have moved the surface up or down, in the same unit.
    rounding: f32,
    // How much the ray moves up or down on its way: 1 for one that is upright on the surface, and
    // 0 for one that goes along it.
    climb: f32,
}

const NO_PLACE = Place(-1.0, 0u, 0u, 0.0, 1.0);

// Where the ray met a triangle of an object. `origin` and `inverse` are the ray's in the shape's
// own space, as the search needs them for the boxes, and the corners are there as well.
fn place_on(
    ray: Ray,
    along: f32,
    role: u32,
    object: u32,
    origin: vec3f,
    inverse: vec3f,
    corners: array<vec3f, 3>,
) -> Place {
    var place = Place(along, rank_of(role), object, 0.0, 1.0);
    if !ORDERED {
        return place;
    }
    // The search computes with the ray's start in the world and in the shape's own space, and
    // with the corners as they are seen from there. How large these numbers are says how much
    // rounding changes the result.
    let direction = 1.0 / inverse;
    let speed = length(direction);
    let farthest = max(
        distance(corners[0], origin),
        max(distance(corners[1], origin), distance(corners[2], origin)),
    );
    let numbers = length(ray.origin) / length(ray.direction) + (length(origin) + farthest) / speed;
    place.rounding = SAME_PLACE * numbers;
    let upright = cross(corners[1] - corners[0], corners[2] - corners[0]);
    let climb = abs(dot(upright, direction)) / max(length(upright) * speed, 1e-30);
    // Half the widest gap is enough for anything that is in the same place.
    place.climb = max(climb, 2.0 * place.rounding / max(widest_gap(ray, place), 1e-30));
    return place;
}

// Whether a ray that has gone through `last` meets this one before `first`, the first of those
// that were found up to now.
fn comes_next(place: Place, last: Place, first: Place) -> bool {
    // What starts on one of several surfaces in the same place has left all of them.
    if place.distance * place.climb <= place.rounding {
        return false;
    }
    let is_new = last.distance < 0.0 || is_in_front(last, place);
    return is_new && (first.distance < 0.0 || is_in_front(place, first));
}

// Of equals, one is in front of the other nevertheless, so that a ray goes through both.
fn is_in_front(a: Place, b: Place) -> bool {
    if ORDERED && a.rank != b.rank && is_same_place(a, b) {
        return a.rank < b.rank;
    }
    return a.distance < b.distance || (a.distance == b.distance && a.object < b.object);
}

// Whether only rounding keeps them apart. The flatter a ray meets a surface, the more it changes
// the distance when that moves up or down.
fn is_same_place(a: Place, b: Place) -> bool {
    return abs(a.distance - b.distance) * max(a.climb, b.climb) <= max(a.rounding, b.rounding);
}

// How far along the ray another surface in the same place can be at most.
fn widest_gap(ray: Ray, place: Place) -> f32 {
    if !ORDERED {
        return GAP_OF_BOXES * place.distance;
    }
    return WIDEST_GAP * (length(ray.origin) / length(ray.direction) + place.distance);
}

// Two surfaces that should be in the same place are no further apart than this share of the
// numbers that they were computed from. Measured with 111,000 pairs of cards of all sizes, seen
// from everywhere: rounding kept them apart by up to 0.8e-6 of these numbers, and 999 of 1,000 by
// less than 0.45e-6.
const SAME_PLACE = 2e-6;
// Where a ray is so flat that rounding makes a greater difference, nobody can tell any more what
// is in front.
const WIDEST_GAP = 1.0 / 256.0;
// Without orders, a ray could end at the distance of what it met. But rounding must not hide the box
// of something else that is exactly there.
const GAP_OF_BOXES = 1.0 / 1024.0;
