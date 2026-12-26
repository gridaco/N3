//! What follows changes finds the same as what is made anew.

use super::*;

/// Which role the search knows of an object with this number.
const ROLE: &str = "
const GOES_ON = false;
const HAS_ROLES = false;
const ORDERED = false;
const TOUCHES = false;
alias Question = u32;
alias Answer = u32;

fn answer(object: u32) -> u32 {
    return role_of(object);
}
";

type Thing = Option<(usize, Affine3A, u32)>;

/// Rays see the same in both worlds, and both know where to find each object.
fn compare(what: &str, dice: &mut Dice, things: &[Thing], one: &mut World, other: &mut World) {
    let rays = (0..2000).map(|_| {
        let origin = dice.point(16.0);
        ray(origin, (dice.point(12.0) - origin).normalize())
    });
    let rays: Vec<Ray> = rays.collect();
    let [seen, right] = [&mut *one, &mut *other].map(|world| world.ask(&rays));
    let met = right.iter().filter(|answer| answer.distance >= 0.0).count();
    assert!(met > 800, "{what}: only {met} rays meet something");
    for (seen, right) in seen.iter().zip(&right) {
        assert_eq!(seen, right, "{what}");
    }
    let there = (0..).zip(things).filter(|(_, thing)| thing.is_some());
    let numbers: Vec<u32> = there.map(|(number, _)| number).collect();
    let roles: Vec<u32> = one.ask_with(ROLE, &numbers);
    for (number, role) in numbers.into_iter().zip(roles) {
        let (.., known) = things[number as usize].expect("only those that are there");
        assert_eq!(role, known, "{what}: object {number}");
    }
}

#[test]
fn whatever_changes_rays_meet_what_is_there() {
    let mut dice = Dice(11);
    let mut crumbs = |count: u32| {
        let points: Vec<Vec3> = (0..3 * count).map(|_| dice.point(1.0)).collect();
        let triangles = (0..count).map(|i| [3 * i, 3 * i + 1, 3 * i + 2]).collect();
        (points, triangles)
    };
    // Few things have the last one, so it takes no new trees when it changes.
    const RARE: usize = 3;
    let mut shapes = [card(), cube(), crumbs(20), cube()];
    let mut others = [cube(), crumbs(50), crumbs(3), crumbs(9)];
    let mut dice = Dice(12);
    let mut role = 0;
    let mut thing = |dice: &mut Dice| {
        role += 1;
        let turn = Quat::from_euler(EulerRot::XYZ, dice.roll(), dice.roll(), dice.roll());
        let size = 0.3 + 0.5 * dice.roll();
        let to_world =
            Affine3A::from_scale_rotation_translation(Vec3::splat(size), turn, dice.point(12.0));
        Some(((dice.roll() * 3.0) as usize, to_world, ORDINARY | role << 8))
    };
    let slide = |thing: Thing, way: Vec3| {
        thing.map(|(shape, mut to_world, role)| {
            to_world.translation += Vec3A::from(way);
            (shape, to_world, role)
        })
    };
    for search in searches() {
        let mut things: Vec<Thing> = (0..1500).map(|_| thing(&mut dice)).collect();
        // One is so large that it hangs right below the roots of the trees.
        let large = Affine3A::from_scale(Vec3::splat(9.0));
        things[0] = Some((RARE, large, ORDINARY));
        let mut following = World::new(search, &shapes);
        following.follow(&things, None);
        for step in 0..16 {
            let what = format!("{search:?}, step {step}");
            let mut changed = Vec::new();
            if step % 4 != 3 {
                changed.push(0);
                things[0] = slide(things[0], dice.point(1.5));
            }
            // First only that one, then a few, then many.
            for _ in 0..[0, 5, 60, 0][step % 4] {
                let number = 1 + (dice.roll() * (things.len() - 1) as f32) as usize;
                changed.push(number as u32);
                things[number] = match (dice.roll() * 6.0) as u32 {
                    0 => None,
                    1 => thing(&mut dice),
                    2 => thing(&mut dice).map(|(_, to_world, role)| (RARE, to_world, role)),
                    _ => slide(things[number], dice.point(0.1)),
                };
            }
            if step % 5 == 4 {
                for _ in 0..3 {
                    changed.push(things.len() as u32);
                    things.push(thing(&mut dice));
                }
            }
            if step % 4 == 3 {
                // Nobody says which things have this shape. Some of them are gone at the same time.
                let which = [RARE, 0, RARE, 1][step / 4];
                let have_it = (1..things.len()).filter(|&number| {
                    let thing = things[number];
                    thing.is_some_and(|(shape, ..)| shape == which)
                });
                for number in have_it.take(3).collect::<Vec<_>>() {
                    changed.push(number as u32);
                    things[number] = None;
                }
                (shapes[which], others[which]) = (others[which].clone(), shapes[which].clone());
                following.set_shape(which as u32, &shapes[which]);
            }
            changed.sort_unstable();
            changed.dedup();
            following.follow(&things, Some(&changed));
            let mut fresh = World::new(search, &shapes);
            fresh.follow(&things, None);
            compare(&what, &mut dice, &things, &mut following, &mut fresh);
        }
    }
}
