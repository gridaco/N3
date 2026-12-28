// What is in front of what, for a ray that goes through one surface after the other.
//
// If a scene is `ORDERED`, some of its surfaces are in front of others in the same place. And
// things that let light through touch others: a glass stands on a table, and a drink fills it up to
// its walls. Light has to leave the glass before it meets the table. So a program that knows what
// `TOUCHES` puts these in the right order, too. Parts of one thing that touch, like bricks in a wall,
// are no different.
//
// Rounding keeps surfaces in the same place apart. So each of them can be anywhere in a stretch of
// the ray, around the distance that was computed. If the stretch of one ends before that of another
// begins, it is certainly in front of it. Of all that nothing is certainly in front of, the one with
// the smallest order comes next. So a ray goes through everything, also where many surfaces lie so
// close to each other that every order contradicts some distance.
//
// It goes through everything once, with an exception. The order can say that A is in front of B, and
// that C is in front of A, while B is certainly in front of C. Then nothing is the first of them. A
// ray goes through A, B and C, and then through A once more, for it only knows what the last surface
// was, and how far it is.
//
// All this takes time. If a program knows of neither, only what a ray meets at exactly the same
// distance is in the same place, and nobody knows what comes first. But the ray goes through all of
// it.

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
    // For what the ray goes through: when it came here, nothing was left that ends before this.
    until: f32,
}

const NO_PLACE = Place(-1.0, 0u, 0u, 0.0, 1.0, 0.0);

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
    let farthest = max(
        distance(corners[0], origin),
        max(distance(corners[1], origin), distance(corners[2], origin)),
    );
    let upright = cross(corners[1] - corners[0], corners[2] - corners[0]);
    return place_by(ray, along, role, object, origin, direction, farthest, upright);
}

fn place_by(ray: Ray, along: f32, role: u32, object: u32,
            origin: vec3f, direction: vec3f, farthest: f32, upright: vec3f) -> Place {
    let speed = length(direction);
    let numbers = length(ray.origin) / length(ray.direction) + (length(origin) + farthest) / speed;
    let slope = dot(upright, direction) / max(length(upright) * speed, 1e-30);
    return Place(along, object, order_of(role, slope), SAME_PLACE * numbers, slope, 0.0);
}

// Where on the ray a surface can be: from the first to the second distance. The flatter a ray meets
// it, the more it changes the distance when rounding moves the surface up or down.
fn stretch_of(ray: Ray, place: Place) -> vec2f {
    let unsure = half_of_stretch(ray, place);
    return vec2f(place.distance - unsure, place.distance + unsure);
}

fn half_of_stretch(ray: Ray, place: Place) -> f32 {
    let upright = 0.5 * place.rounding;
    return min(upright / max(abs(place.slope), 1e-30), 0.5 * widest_gap(ray, place.distance));
}

// Two parts of one object can have a wall in common as well: the ray leaves one there, and enters the
// other at the same angle.
fn is_shared_wall(ray: Ray, a: Place, b: Place) -> bool {
    return abs(a.slope + b.slope) < SAME_ANGLE && is_next_part(ray, a, b);
}

// Whether a ray leaves one part of an object and enters another in the same place. A thin body has two
// such walls, too, but the ray enters it first, and only their distance tells one from the other.
// Within one shape, rounding moves surfaces much less than things that were placed on their own.
fn is_next_part(ray: Ray, a: Place, b: Place) -> bool {
    if !TOUCHES || a.object != b.object || a.order == b.order {
        return false;
    }
    let unsure = half_of_stretch(ray, a) + half_of_stretch(ray, b);
    return abs(a.distance - b.distance) <= SAME_WALL * unsure;
}

// Which of two surfaces comes first, if nobody knows which is in front.
fn comes_before(ray: Ray, a: Place, b: Place) -> bool {
    if a.object != b.object || is_shared_wall(ray, a, b) {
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
// In one shape it is this part of that. Measured with 1.6 million pairs of triangles in one plane: up
// to 0.18e-6 of the numbers, and 999 of 1,000 less than 0.09e-6.
const SAME_WALL = 0.125;
// The slopes of a wall from both sides add up to no more than this.
const SAME_ANGLE = 1e-3;
// Where a ray is so flat that rounding makes a greater difference, nobody can tell any more what
// is in front.
const WIDEST_GAP = 1.0 / 512.0;
// The wider the gap, the more a ray has to look at behind the first thing that it meets. Without
// orders, nothing that anybody sees depends on rays that are so flat.
const WIDEST_TOUCH = 1.0 / 8192.0;
// If a program knows nothing of places, a ray could end at the distance of what it met. But rounding
// must not hide the box of something else that is exactly there.
const GAP_OF_BOXES = 1.0 / 1024.0;
