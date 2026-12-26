//! What touches what: surfaces in the same place that light leaves, goes through or enters.

use bytemuck::Zeroable;
use glam::{DAffine3, DQuat, DVec3, dvec3};

use super::roles::{KINDS, Stack, tiles};
use super::*;

/// The number after the last surface.
const NOTHING: u32 = 1000;

/// How light gets to the other side, as in `roles.wgsl`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u32)]
enum Way {
    Closed,
    Body,
    Sheet,
}

/// A surface in the plane of a stack. The outside of its object is above it, or below.
#[derive(Debug, Clone, Copy)]
struct Thing {
    way: Way,
    is_above: bool,
    object: u32,
    /// Those with a smaller number are in front, from both sides.
    order: u32,
}

/// What a ray does there, in the order in which it has to happen.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Deed {
    Leaves,
    Passes,
    Stops,
    Enters,
}

impl Thing {
    fn deed(&self, goes_up: bool) -> Deed {
        match self.way {
            Way::Closed => Deed::Stops,
            Way::Sheet => Deed::Passes,
            Way::Body if self.is_above == goes_up => Deed::Leaves,
            Way::Body => Deed::Enters,
        }
    }

    /// Bodies with a wall in common are in each other, and those that light enters first, it
    /// leaves last.
    fn rank(&self, goes_up: bool) -> (u32, Deed, i64) {
        let deed = self.deed(goes_up);
        let number = i64::from(self.object);
        (
            self.order,
            deed,
            if deed == Deed::Enters {
                -number
            } else {
                number
            },
        )
    }

    /// Whether a ray that starts here can still meet the other one. If one was put in front of the
    /// other, it cannot.
    fn can_reach(&self, other: &Thing, goes_up: bool) -> bool {
        if self.order != other.order {
            return false;
        }
        let is_next = other.rank(goes_up) > self.rank(goes_up);
        match (self.deed(goes_up), other.deed(goes_up)) {
            // It lies on the thing that the ray starts on.
            (Deed::Stops, Deed::Passes) => true,
            // Only the outside of a thing can have something lying on it.
            (Deed::Passes, Deed::Stops) => other.is_above != goes_up,
            _ => is_next,
        }
    }
}

/// Things in one place, each placed in another way.
struct Pile {
    stack: Stack,
    things: Vec<(Thing, Affine3A)>,
}

impl Pile {
    fn upright(&self) -> DVec3 {
        self.stack.plane * DVec3::Z
    }

    fn goes_up(&self, ray: &Ray) -> bool {
        ray.direction.as_dvec3().dot(self.upright()) > 0.0
    }
}

/// Piles for the rays of all kinds, and the world they are in.
fn piles(dice: &mut Dice, round: usize) -> (World, Vec<Pile>) {
    const PILES: [&[(Way, bool)]; KINDS] = [
        // A glass on a table.
        &[(Way::Body, false), (Way::Closed, true)],
        // The same, but the table is a single sheet that shows its back.
        &[(Way::Closed, false), (Way::Body, false)],
        // A drink in a glass.
        &[(Way::Body, true), (Way::Body, false)],
        // A pane on a table, with a glass on it.
        &[(Way::Sheet, false), (Way::Body, false), (Way::Closed, true)],
        // Bodies in each other, and another two on the other side.
        &[
            (Way::Body, true),
            (Way::Body, false),
            (Way::Body, true),
            (Way::Body, false),
        ],
    ];
    let mut world = World::new(RaySearch::Software, &[card(), tiles()]);
    let mut piles: Vec<Pile> = PILES
        .iter()
        .map(|things| Pile {
            stack: Stack::random(dice, things.len()),
            things: Vec::new(),
        })
        .collect();
    let mut placed = Vec::new();
    for i in 0..4 {
        for (kind, things) in PILES.iter().enumerate() {
            // Every round begins with another one.
            let Some(&(way, is_above)) = things.get((i + round) % 4) else {
                continue;
            };
            // Half a turn, or as good as none.
            let turn = if is_above { 1.0 } else { -1.0 };
            let mirrored = [1.0, -1.0][(i + round / 4) % 2];
            let to_world = piles[kind].stack.cards[(i + round) % 4]
                * Affine3A::from_scale(vec3(mirrored, turn, turn));
            let thing = Thing {
                way,
                is_above,
                object: placed.len() as u32,
                order: if has_orders(round) {
                    (3.0 * dice.double()) as u32
                } else {
                    0
                },
            };
            piles[kind].things.push((thing, to_world));
            let role = 1 << kind | (way as u32) << 6 | thing.order << 8;
            placed.push(((i + kind) % 2, to_world, role));
        }
    }
    world.place_with_roles(&placed);
    (world, piles)
}

fn has_orders(round: usize) -> bool {
    round >= 8
}

/// Follows a ray through everything, and writes down what it meets, as `noted` says.
const WALK: &str = "
const HAS_ROLES = true;
const TOUCHES = true;
struct Question { ray: Ray, outside: vec3f, rounding: f32, object: u32, rays: u32, padding: vec2u }
alias Answer = array<u32, 4>;

fn answer(question: Question) -> Answer {
    var objects = Answer(1000u, 1000u, 1000u, 1000u);
    let ray = question.ray;
    var walk = begin_walk(ray, question.rays, Start(question.object, question.outside, question.rounding, question.rounding));
    for (var i = 0u; i < 4u; i++) {
        while !walk.is_done || looks_again(&walk, ray) {
            if !walk_on(&walk, false) {
                return Answer(2000u, 2000u, 2000u, 2000u);
            }
        }
        if walk.best.distance < 0.0 {
            break;
        }
        objects[i] = noted(walk.best);
        if !GOES_ON {
            break;
        }
        begin_again(&walk, ray, question.rays, place_of(walk));
    }
    return objects;
}
";

fn walk(goes_on: bool, ordered: bool, noted: &str) -> String {
    let consts = format!("const GOES_ON = {goes_on}; const ORDERED = {ordered};");
    format!("{consts} fn noted(hit: Hit) -> u32 {{ return {noted}; }} {WALK}")
}

#[derive(Debug, Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
#[repr(C)]
struct Question {
    ray: Ray,
    outside: Vec3,
    rounding: f32,
    object: u32,
    rays: u32,
    padding: [u32; 2],
}

/// What a ray meets, one after the other.
fn met(things: impl IntoIterator<Item = Thing>) -> [u32; 4] {
    let mut all = [NOTHING; 4];
    for (one, thing) in all.iter_mut().zip(things) {
        *one = thing.object;
    }
    all
}

/// Light leaves one thing before it comes to the next, whatever rounding says about the distance,
/// and in whatever order the things are in the scene.
#[test]
fn light_leaves_one_thing_before_it_meets_the_next() {
    let mut dice = Dice(11);
    for round in 0..16 {
        let (mut world, piles) = piles(&mut dice, round);
        let questions: Vec<Question> = (0..KINDS * 64)
            .map(|i| Question {
                ray: piles[i % KINDS].stack.ray(&mut dice),
                outside: Vec3::ZERO,
                rounding: 0.0,
                object: u32::MAX,
                rays: 1 << (i % KINDS),
                ..Zeroable::zeroed()
            })
            .collect();
        for goes_on in [false, true] {
            let ordered = has_orders(round);
            let walk = walk(goes_on, ordered, "hit.object");
            let answers: Vec<[u32; 4]> = world.ask_with(&walk, &questions);
            for (i, answer) in answers.iter().enumerate() {
                let pile = &piles[i % KINDS];
                let goes_up = pile.goes_up(&questions[i].ray);
                let mut things: Vec<Thing> = pile.things.iter().map(|(thing, _)| *thing).collect();
                things.sort_by_key(|thing| thing.rank(goes_up));
                let count = if goes_on { 4 } else { 1 };
                let right = met(things.into_iter().take(count));
                assert_eq!(
                    *answer,
                    right,
                    "round {round}, pile {}: {:?}",
                    i % KINDS,
                    questions[i]
                );
            }
        }
    }
}

/// How far off a surface rays start, as `clearance` in `surface.wgsl` says.
fn clearance(to_world: &Affine3A, corner: Vec3) -> f32 {
    let size = corner.abs();
    let parts = to_world.matrix3.x_axis.abs() * size.x
        + to_world.matrix3.y_axis.abs() * size.y
        + to_world.matrix3.z_axis.abs() * size.z
        + to_world.translation.abs();
    (16.0 * f32::EPSILON * parts.max_element()).max(1e-6)
}

/// A ray that starts on something meets what touches it, but nothing that it has left already.
#[test]
fn rays_meet_what_touches_the_thing_they_start_on() {
    let mut dice = Dice(12);
    for round in 0..16 {
        let (mut world, piles) = piles(&mut dice, round);
        let mut questions = Vec::new();
        let mut starts = Vec::new();
        for i in 0..KINDS * 128 {
            let pile = &piles[i % KINDS];
            let (thing, to_world) = pile.things[(i / KINDS) % pile.things.len()];
            let seen = pile.stack.ray(&mut dice);
            let (origin, direction) = (seen.origin.as_dvec3(), seen.direction.as_dvec3());
            let way =
                (pile.stack.middle - origin).dot(pile.upright()) / direction.dot(pile.upright());
            let place = to_world
                .inverse()
                .transform_point3((origin + way * direction).as_vec3());
            // Off the surface on the side that the ray goes to.
            let position = to_world.transform_point3(vec3(place.x, place.y, 0.0));
            let outside = to_world.matrix3.inverse().transpose() * Vec3::Z;
            let outside = outside.normalize();
            let clear = clearance(&to_world, vec3(0.5, 0.5, 0.0));
            let direction = seen.direction.normalize();
            let off = outside.dot(direction).signum() * clear * outside;
            questions.push(Question {
                ray: ray(position + off, direction),
                outside,
                rounding: clear,
                object: thing.object,
                rays: 1 << (i % KINDS),
                ..Zeroable::zeroed()
            });
            starts.push(thing);
        }
        for goes_on in [false, true] {
            let ordered = has_orders(round);
            let walk = walk(goes_on, ordered, "hit.object");
            let answers: Vec<[u32; 4]> = world.ask_with(&walk, &questions);
            for (i, answer) in answers.iter().enumerate() {
                let pile = &piles[i % KINDS];
                let goes_up = pile.goes_up(&questions[i].ray);
                let others = pile.things.iter().map(|(thing, _)| *thing);
                let mut things: Vec<Thing> = others
                    .filter(|other| other.object != starts[i].object)
                    .filter(|other| starts[i].can_reach(other, goes_up))
                    .collect();
                things.sort_by_key(|thing| thing.rank(goes_up));
                let count = if goes_on { 4 } else { 1 };
                let right = met(things.into_iter().take(count));
                assert_eq!(
                    *answer,
                    right,
                    "round {round}, pile {}, from {:?}: {:?}",
                    i % KINDS,
                    starts[i],
                    questions[i]
                );
            }
        }
    }
}

/// Flat boxes in one shape, one on the other. A box is between two heights above a plane.
struct Slabs {
    points: Vec<Vec3>,
    triangles: Vec<[u32; 3]>,
    /// From the plane to the shape.
    plane: DAffine3,
    size: f64,
    /// All walls from below to above: how high they are, and which side of the mesh.
    walls: Vec<(f64, u32)>,
}

impl Slabs {
    /// The boxes are as different as they can be, so that walls in the same place are not rounded
    /// alike.
    fn new(dice: &mut Dice, heights: &[[f64; 2]], size: f64, away: DVec3) -> Self {
        let plane = DAffine3::from_rotation_translation(dice.turn(), away);
        let mut slabs = Self {
            points: Vec::new(),
            triangles: Vec::new(),
            plane,
            size,
            walls: Vec::new(),
        };
        for (i, &[low, high]) in (0..).zip(heights) {
            let around = DQuat::from_rotation_z(6.3 * dice.double());
            let wide = size * dvec3(3.0 + dice.double(), 3.0 + dice.double(), 0.0);
            let first = slabs.points.len() as u32;
            // Its first two sides are the one below and the one above.
            let (points, triangles) = cube();
            slabs.points.extend(points.into_iter().map(|point| {
                let up = if point.z < 0.0 { low } else { high };
                let place = around * (wide * point.as_dvec3()) + up * DVec3::Z;
                plane.transform_point3(place).as_vec3()
            }));
            let moved = |corners: [u32; 3]| corners.map(|corner| first + corner);
            slabs.triangles.extend(triangles.into_iter().map(moved));
            slabs.walls.extend([(low, 6 * i), (high, 6 * i + 1)]);
        }
        slabs
    }

    /// The place of the wall next to a point, as far as the mesh knows.
    fn on_wall(&self, side: u32, near: DVec3) -> DVec3 {
        let corners = self.triangles[2 * side as usize];
        let [a, b, c] = corners.map(|corner| self.points[corner as usize].as_dvec3());
        let upright = (b - a).cross(c - a).normalize();
        near + upright.dot(a - near) * upright
    }
}

/// Boxes in one mesh can touch like things of their own, and then light goes out of one and into the
/// other. The two sides of a thin plate look nearly the same, but light goes in there first.
#[test]
fn light_goes_from_one_part_of_a_thing_into_the_next() {
    const RAYS: usize = 256;
    let mut dice = Dice(31);
    let mut lost = [0; 3];
    for round in 0..16 {
        let mut slabs = Vec::new();
        let mut placed = Vec::new();
        for kind in 0..KINDS {
            let size = dice.size(-1.0, 1.0);
            let far = size * dice.size(-1.0, 1.0);
            let away = far * dvec3(dice.double(), dice.double(), dice.double());
            let scale = dvec3(1.0, 1.0 + dice.double(), 1.0 + dice.double()) * dice.size(-1.0, 1.0);
            let moved = 10.0 * dice.size(-2.0, 0.0) * dvec3(dice.double(), dice.double(), 1.0);
            let to_world = DAffine3::from_scale_rotation_translation(scale, dice.turn(), moved);
            let height = |dice: &mut Dice| size * dice.size(-3.0, -1.3);
            let heights = if kind % 2 == 0 {
                vec![[-height(&mut dice), 0.0], [0.0, height(&mut dice)]]
            } else {
                // Little more than what rounding can do to it.
                let numbers = far + 12.0 * size + moved.length() / scale.min_element();
                vec![[0.0, 2e-6 * numbers * dice.size(0.0, 2.0)]]
            };
            slabs.push(Slabs::new(&mut dice, &heights, size, away));
            let way = Way::Body as u32;
            placed.push((kind, to_world.as_affine3a(), 1 << kind | way << 6));
        }
        let shapes: Vec<_> = slabs
            .iter()
            .map(|slabs| (slabs.points.clone(), slabs.triangles.clone()))
            .collect();
        let mut world = World::new(RaySearch::Software, &shapes);
        world.place_with_roles(&placed);
        let mut questions = Vec::new();
        let mut right = Vec::new();
        for i in 0..KINDS * RAYS {
            let kind = i % KINDS;
            let (slabs, to_world) = (&slabs[kind], placed[kind].1);
            let to_plane = to_world.as_daffine3() * slabs.plane;
            let climb = dice.size(-1.0, 0.0) * if dice.double() < 0.5 { 1.0 } else { -1.0 };
            let around = DQuat::from_rotation_z(6.3 * dice.double());
            let ahead = around * dvec3((1.0 - climb * climb).sqrt(), 0.0, climb);
            let direction = to_plane.transform_vector3(ahead).normalize();
            let place = slabs.size * dvec3(dice.double() - 0.5, dice.double() - 0.5, 0.0);
            let mut walls = slabs.walls.clone();
            if climb < 0.0 {
                walls.reverse();
            }
            let mut question = Question {
                object: u32::MAX,
                rays: 1 << kind,
                ..Zeroable::zeroed()
            };
            // Some come from outside. The others start on one of the walls, and have that behind them.
            let start = i / KINDS % (walls.len() + 1);
            if let Some(&(height, side)) = start.checked_sub(1).and_then(|start| walls.get(start)) {
                let place = slabs.plane.transform_point3(place + height * DVec3::Z);
                let place = slabs.on_wall(side, place).as_vec3();
                let outside = to_plane.matrix3.inverse().transpose() * DVec3::Z;
                let outside = outside.normalize() * [-1.0, 1.0][side as usize % 2];
                let off = clearance(&to_world, place);
                let away = off * outside.dot(direction).signum() as f32 * outside.as_vec3();
                question.ray = ray(to_world.transform_point3(place) + away, direction.as_vec3());
                // A path does not remember this exactly.
                let shaken = 5e-4 * (dice.turn() * DVec3::X);
                question.outside = (outside + shaken).normalize().as_vec3();
                question.rounding = off;
                question.object = kind as u32;
                walls.drain(..start);
            } else {
                let origin = place - slabs.size * dice.size(0.0, 1.0) * ahead;
                let speed = dice.size(-1.0, 1.0);
                let origin = to_plane.transform_point3(origin).as_vec3();
                question.ray = ray(origin, (speed * direction).as_vec3());
            }
            questions.push(question);
            right.push(walls);
        }
        for goes_on in [false, true] {
            let walk = walk(goes_on, false, "hit.triangle / 2u");
            let answers: Vec<[u32; 4]> = world.ask_with(&walk, &questions);
            let count = if goes_on { 4 } else { 1 };
            for (i, (answer, walls)) in answers.iter().zip(&right).enumerate() {
                let mut all = [NOTHING; 4];
                for (one, (_, side)) in all.iter_mut().zip(walls.iter().take(count)) {
                    *one = *side;
                }
                let kind = if questions[i].object != u32::MAX {
                    2
                } else {
                    i % KINDS % 2
                };
                if *answer != all {
                    lost[kind] += 1;
                    if lost[kind] < 6 {
                        println!(
                            "{round} {i} {goes_on} {:?}: {answer:?}, not {all:?}, {:?}",
                            questions[i],
                            slabs[i % KINDS].walls
                        );
                    }
                }
            }
        }
    }
    assert_eq!(lost, [0; 3]);
}
