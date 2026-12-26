//! Which rays meet an object, and what is in front of what.

use glam::{DAffine3, DQuat, DVec3, dvec3};

use super::*;

/// How many surfaces a walk goes through at most.
const STOPS: usize = 8;

#[derive(Debug, Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
#[repr(C)]
struct Walk {
    ray: Ray,
    rays: u32,
    padding: [u32; 3],
}

/// Goes through one surface after the other until there is none, and writes down whose they are.
const WALK: &str = "
const GOES_ON = true;
const HAS_ROLES = true;
const TOUCHES = false;
struct Question { ray: Ray, rays: u32, padding: array<u32, 3> }
alias Answer = array<u32, 8>;

fn answer(question: Question) -> Answer {
    var objects: Answer;
    var place = NO_PLACE;
    var is_over = false;
    for (var i = 0u; i < 8u; i++) {
        objects[i] = 1000u;
        if !is_over {
            let hit = next_hit(question.ray, question.rays, &place);
            is_over = hit.distance < 0.0;
            objects[i] = select(hit.object, 1000u, is_over) + 2000u * hit.gave_up;
        }
    }
    return objects;
}
";

/// After the last surface.
const NOTHING: u32 = 1000;

impl World {
    /// If nothing is `ordered`, the walks do not look for what is in front in the same place.
    fn walk(&mut self, walks: &[Walk], ordered: bool) -> Vec<[u32; STOPS]> {
        self.ask_with(&format!("const ORDERED = {ordered};{WALK}"), walks)
    }
}

/// A role as `roles.wgsl` reads it.
fn role(seen_by: u32, rank: u32) -> u32 {
    seen_by | rank << 8
}

fn walk(ray: Ray, rays: u32) -> Walk {
    Walk {
        ray,
        rays,
        padding: [0; 3],
    }
}

/// Where objects end up in the list that the walk should write.
fn stops(objects: impl IntoIterator<Item = u32>) -> [u32; STOPS] {
    let mut all = [NOTHING; STOPS];
    for (stop, object) in all.iter_mut().zip(objects) {
        *stop = object;
    }
    all
}

/// Five cards behind each other, each for one kind of ray, and rays of all kinds at once.
#[test]
fn rays_only_meet_what_sees_them() {
    for search in searches() {
        let mut world = World::new(search, &[card()]);
        let cards: Vec<_> = (0..5)
            .map(|kind| (0, at(0.0, 0.0, -1.0 - kind as f32), role(1 << kind, 0)))
            .collect();
        world.place_with_roles(&cards);
        let ahead = ray(vec3(0.1, 0.2, 0.0), -Vec3::Z);
        let walks: Vec<Walk> = (0..32).map(|rays| walk(ahead, rays)).collect();
        for ordered in [false, true] {
            for (asked, met) in walks.iter().zip(world.walk(&walks, ordered)) {
                let right = stops((0..5).filter(|kind| asked.rays >> kind & 1 == 1));
                assert_eq!(met, right, "{search:?}, rays {:05b}", asked.rays);
            }
        }
    }
}

impl Dice {
    pub(super) fn double(&mut self) -> f64 {
        self.roll().into()
    }

    /// Evenly over the magnitudes between ten to the power of `low` and of `high`.
    fn size(&mut self, low: f64, high: f64) -> f64 {
        10f64.powf(low + (high - low) * self.double())
    }

    fn turn(&mut self) -> DQuat {
        let mut angle = || 6.3 * self.double();
        DQuat::from_euler(EulerRot::XYZ, angle(), angle(), angle())
    }
}

/// Cards in one plane, and a way to look at a place that all of them cover.
pub(super) struct Stack {
    pub middle: DVec3,
    pub plane: DQuat,
    /// How large the smallest one is.
    size: f64,
    pub cards: Vec<Affine3A>,
}

impl Stack {
    /// They are as different as they can be: small and large ones, stretched, turned and shifted
    /// in their plane, so that each is rounded in its own way.
    pub fn random(dice: &mut Dice, count: usize) -> Self {
        let far = dice.size(-1.0, 2.0);
        let middle = far * dvec3(dice.double(), dice.double(), dice.double());
        let plane = dice.turn();
        let size = dice.size(-1.0, 1.0);
        let card = |_| {
            let larger = size * dice.size(0.2, 1.5);
            let shift = 0.5 * (larger - 1.2 * size) * dvec3(dice.double(), dice.double(), 0.0);
            let around = DQuat::from_rotation_z(6.3 * dice.double());
            let stretch = larger * dvec3(1.5 + dice.double(), 1.5 + dice.double(), 1.0);
            DAffine3::from_scale_rotation_translation(
                stretch,
                plane * around,
                middle + plane * shift,
            )
            .as_affine3a()
        };
        Self {
            middle,
            plane,
            size,
            cards: (0..count).map(card).collect(),
        }
    }

    /// A ray from one side or the other to somewhere near the middle.
    pub fn ray(&self, dice: &mut Dice) -> Ray {
        let near = 0.3 * self.size * dvec3(dice.double() - 0.5, dice.double() - 0.5, 0.0);
        let target = self.middle + self.plane * near;
        // From upright to rather flat.
        let climb = dice.size(-1.5, 0.0) * if dice.double() < 0.5 { 1.0 } else { -1.0 };
        let around = DQuat::from_rotation_z(6.3 * dice.double());
        let away = around * dvec3((1.0 - climb * climb).sqrt(), 0.0, climb);
        let origin = (target + self.plane * away * dice.size(-1.0, 1.5)).as_vec3();
        let direction = (target - origin.as_dvec3()).normalize();
        ray(origin, (direction * dice.size(-1.0, 1.0)).as_vec3())
    }
}

/// Which rays see the stacks of a world. So there can be several that do not disturb each other.
pub(super) const KINDS: usize = 5;

/// The same as [`card`], but in small pieces. So there is a tree of boxes in it that are as flat.
pub(super) fn tiles() -> (Vec<Vec3>, Vec<[u32; 3]>) {
    const SIDE: u32 = 16;
    let place = |i: u32| i as f32 / SIDE as f32 - 0.5;
    let row = |y: u32| (0..=SIDE).map(move |x| vec3(place(x), place(y), 0.0));
    let cell = |i: u32| {
        let low = i / SIDE * (SIDE + 1) + i % SIDE;
        let high = low + SIDE + 1;
        [[low, low + 1, high + 1], [low, high + 1, high]]
    };
    let points = (0..=SIDE).flat_map(row).collect();
    (points, (0..SIDE * SIDE).flat_map(cell).collect())
}

/// A ray goes through all things in the same place once, the greatest order first, from wherever
/// it comes and however the things were placed.
#[test]
fn the_order_says_what_is_in_front() {
    const HIGH: usize = 5;
    let mut dice = Dice(3);
    for round in 0..12 {
        let mut world = World::new(RaySearch::Software, &[card(), tiles()]);
        let stacks: Vec<Stack> = (0..KINDS).map(|_| Stack::random(&mut dice, HIGH)).collect();
        // Card by card, so that those of a stack are not beside each other in the list.
        let mut ranks = [[0; HIGH]; KINDS];
        let mut cards = Vec::new();
        for i in 0..HIGH {
            for (kind, stack) in stacks.iter().enumerate() {
                // Every row in a different order, and it does not matter how far apart they are.
                let place = (i * [1, 2, 3, 4, 1][kind] + round) % HIGH;
                ranks[kind][place] = cards.len() as u32;
                let rank = place as u32 * [1, 1000][round % 2];
                cards.push(((i + kind) % 2, stack.cards[i], role(1 << kind, rank)));
            }
        }
        world.place_with_roles(&cards);
        let walks: Vec<(usize, Walk)> = (0..KINDS * 64)
            .map(|i| {
                let kind = i % KINDS;
                (kind, walk(stacks[kind].ray(&mut dice), 1 << kind))
            })
            .collect();
        let asked: Vec<Walk> = walks.iter().map(|(_, walk)| *walk).collect();
        for ((kind, walk), met) in walks.iter().zip(world.walk(&asked, true)) {
            assert_eq!(met, stops(ranks[*kind]), "round {round}: {walk:?}");
        }
    }
}

/// If all have the same order, nobody knows which one comes first. But all of them come, and only
/// once.
#[test]
fn nothing_gets_lost_in_a_stack() {
    const HIGH: usize = 6;
    let mut dice = Dice(5);
    for round in 0..8 {
        let mut world = World::new(RaySearch::Software, &[card(), tiles()]);
        let mut cards = Vec::new();
        let mut stacks: Vec<Stack> = (0..KINDS).map(|_| Stack::random(&mut dice, HIGH)).collect();
        // Some are the same to the last bit.
        for stack in &mut stacks {
            stack.cards[2] = stack.cards[0];
            stack.cards[4] = stack.cards[0];
        }
        for i in 0..HIGH {
            for (kind, stack) in stacks.iter().enumerate() {
                cards.push((i / 2 % 2, stack.cards[i], role(1 << kind, 0)));
            }
        }
        world.place_with_roles(&cards);
        let walks: Vec<Walk> = (0..KINDS * 64)
            .map(|i| walk(stacks[i % KINDS].ray(&mut dice), 1 << (i % KINDS)))
            .collect();
        let met = [false, true].map(|ordered| world.walk(&walks, ordered));
        for (i, mut met) in met.concat().into_iter().enumerate() {
            let i = i % walks.len();
            met.sort();
            let right = stops((0..HIGH).map(|card| (card * KINDS + i % KINDS) as u32));
            assert_eq!(met, right, "round {round}: {:?}", walks[i]);
        }
    }
}

/// An order says nothing about things that are one behind the other, however thin the gap is.
#[test]
fn an_order_does_not_reach_through_a_gap() {
    let mut dice = Dice(9);
    let mut world = World::new(RaySearch::Software, &[card()]);
    for gap in [1e-4, 0.01, 1.0] {
        let plane = Affine3A::from_quat(dice.turn().as_quat());
        let (above, below) = (at(0.0, 0.0, 0.5 * gap), at(0.0, 0.0, -0.5 * gap));
        let large = Affine3A::from_scale(Vec3::splat(3.0));
        world.place_with_roles(&[
            (0, plane * above * large, role(31, 2)),
            (0, plane * below * large, role(31, 1)),
        ]);
        let walks: Vec<Walk> = (0..256)
            .map(|i| {
                let side = if i % 2 == 0 { 1.0 } else { -1.0 };
                let target = vec3(dice.roll() - 0.5, dice.roll() - 0.5, 0.0);
                let away = vec3(dice.roll() - 0.5, dice.roll() - 0.5, side * 0.5);
                let origin = plane.transform_point3(target + 2.0 * away);
                walk(ray(origin, -plane.transform_vector3(away)), 1)
            })
            .collect();
        for (i, met) in world.walk(&walks, true).into_iter().enumerate() {
            let right = if i % 2 == 0 { [0, 1] } else { [1, 0] };
            assert_eq!(met, stops(right), "{gap} m: {:?}", walks[i]);
        }
    }
}
