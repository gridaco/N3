// What is in front of what, for a ray that goes through one surface after the other.
//
// If a scene is `ORDERED`, some of its surfaces are in front of others in the same place. And
// things that let light through touch others: a glass stands on a table, and a drink fills it up to
// its walls. Light has to leave the glass before it meets the table. So a program that knows what
// `TOUCHES` puts these in the right order, too.
//
// Rounding keeps surfaces in the same place apart, and to find out what belongs together takes time.
// If a program knows of neither, only what a ray meets at exactly the same distance is in the same
// place, and nobody knows what comes first. But the ray goes through all of it.

// Whether this program knows what else is in the same place.
override KNOWS_PLACES = ORDERED || TOUCHES;

// Where a ray meets a surface, and all that decides what is in front of what.
struct Place {
    // In units of the ray's direction. Negative: there is no surface.
    distance: f32,
    object: u32,
    // Of surfaces in the same place, the one with the smallest order is in front. It is the rank of
    // the object, and in the last two bits what light does there.
    order: u32,
    // How far rounding may have moved the surface up or down. In the same unit as the distance.
    rounding: f32,
    // How much the ray gets away from the surface on its way: 1 for one that goes straight out of
    // the object, -1 for one that goes straight in, and 0 for one that goes along the surface.
    slope: f32,
}

const NO_PLACE = Place(-1.0, 0u, 0u, 0.0, 1.0);

// What light does at a surface. Two bodies that touch have their outsides there, and an endlessly
// thin gap between them. So light first LEAVES a body, then it PASSES sheets, then something STOPS
// it, or it ENTERS another body.
const LEAVES = 0u;
const PASSES = 1u;
const STOPS = 2u;
const ENTERS = 3u;

fn order_of(role: u32, slope: f32) -> u32 {
    var deed = STOPS;
    switch way_through(role) {
        case BODY: {
            deed = select(ENTERS, LEAVES, slope > 0.0);
        }
        case SHEET: {
            deed = PASSES;
        }
        default: {}
    }
    return (rank_of(role) << 2u) | select(0u, deed, TOUCHES);
}

fn deed_of(order: u32) -> u32 {
    return order & 3u;
}

fn rank_in(order: u32) -> u32 {
    return order >> 2u;
}

// Where the ray met a triangle of an object. `origin` and `direction` are the ray's in the shape's
// own space, and the corners are there as well.
fn place_on(
    ray: Ray,
    along: f32,
    role: u32,
    object: u32,
    origin: vec3f,
    direction: vec3f,
    corners: array<vec3f, 3>,
) -> Place {
    // The search computes with the ray's start in the world and in the shape's own space, and
    // with the corners as they are seen from there. How large these numbers are says how much
    // rounding changes the result.
    let speed = length(direction);
    let farthest = max(
        distance(corners[0], origin),
        max(distance(corners[1], origin), distance(corners[2], origin)),
    );
    let numbers = length(ray.origin) / length(ray.direction) + (length(origin) + farthest) / speed;
    let upright = cross(corners[1] - corners[0], corners[2] - corners[0]);
    let slope = dot(upright, direction) / max(length(upright) * speed, 1e-30);
    return Place(along, object, order_of(role, slope), SAME_PLACE * numbers, slope);
}

fn is_in_front(ray: Ray, a: Place, b: Place) -> bool {
    if a.object != b.object && is_same_place(ray, a, b) {
        if a.order != b.order {
            return a.order < b.order;
        }
        let deed = deed_of(a.order);
        if TOUCHES && (deed == LEAVES || deed == ENTERS) {
            // Bodies that are in each other can have a wall in common. Nobody knows which one is
            // around the other, but it has to be the same on the way in and on the way out.
            return (a.object < b.object) == (deed == LEAVES);
        }
    }
    return is_closer(Met(a.distance, a.object), Met(b.distance, b.object));
}

// Whether only rounding keeps them apart. The flatter a ray meets a surface, the more it changes
// the distance when that moves up or down.
fn is_same_place(ray: Ray, a: Place, b: Place) -> bool {
    let apart = abs(a.distance - b.distance);
    let is_close = apart <= widest_gap(ray, max(a.distance, b.distance));
    return is_close && apart * max(abs(a.slope), abs(b.slope)) <= max(a.rounding, b.rounding);
}

// How far along the ray another surface in the same place can be at most.
fn widest_gap(ray: Ray, along: f32) -> f32 {
    if !KNOWS_PLACES {
        return GAP_OF_BOXES * along;
    }
    let share = select(WIDEST_TOUCH, WIDEST_GAP, ORDERED);
    return share * (length(ray.origin) / length(ray.direction) + along);
}

// Two surfaces that should be in the same place are no further apart than this share of the
// numbers that they were computed from. Measured with 111,000 pairs of cards of all sizes, seen
// from everywhere: rounding kept them apart by up to 0.8e-6 of these numbers, and 999 of 1,000 by
// less than 0.45e-6.
const SAME_PLACE = 2e-6;
// Where a ray is so flat that rounding makes a greater difference, nobody can tell any more what
// is in front.
const WIDEST_GAP = 1.0 / 512.0;
// The wider the gap, the more a ray has to look at behind the first thing that it meets. Without
// orders, nothing that anybody sees depends on rays that are so flat.
const WIDEST_TOUCH = 1.0 / 8192.0;
// If a program knows nothing of places, a ray could end at the distance of what it met. But rounding
// must not hide the box of something else that is exactly there.
const GAP_OF_BOXES = 1.0 / 1024.0;
