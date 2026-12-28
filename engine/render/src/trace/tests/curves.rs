//! Round wires with answers from a cross section, independent of any tessellation.

use super::*;
use crate::Curves;

fn wires(points: &[Vec3], radii: &[f32], counts: &[u32]) -> World {
    let mut world = World::new(RaySearch::Software, &[]);
    let curves = Curves {
        points,
        radii,
        counts,
        named: &[],
    };
    let stored = world.geometry.add_curves(&world.gpu, &curves).unwrap();
    world
        .tracer
        .set_curves(&world.gpu, 0, &stored, &curves)
        .unwrap();
    world.place(&[(0, Affine3A::IDENTITY)]);
    world
}

#[test]
fn curves_have_a_position_a_diameter_and_round_ends() {
    let mut world = wires(&[-Vec3::Y, Vec3::Y], &[0.25; 2], &[2]);
    let front = |x, y| ray(vec3(x, y, 2.0), -Vec3::Z);
    let answers = world.ask(&[
        front(0.0, 0.0),
        front(0.15, 0.0),
        front(0.249, 0.0),
        front(0.251, 0.0),
        front(0.0, 1.15),
        front(0.0, 1.251),
        ray(2.0 * Vec3::Y, -Vec3::Y),
        ray(Vec3::ZERO, Vec3::Z),
    ]);
    expect_hit(answers[0], 0, 1.75);
    // A 3:4:5 triangle at the side and at the end.
    expect_hit(answers[1], 0, 1.8);
    expect_hit(
        answers[2],
        0,
        2.0 - (0.25_f32.powi(2) - 0.249_f32.powi(2)).sqrt(),
    );
    expect_nothing(answers[3]);
    expect_hit(answers[4], 0, 1.8);
    expect_nothing(answers[5]);
    expect_hit(answers[6], 0, 0.75);
    expect_hit(answers[7], 0, 0.25);

    // Mirroring and stretching a placed strand turns its circular section
    // into an ellipse. Hit distances must stay in world units.
    world.place(&[(0, Affine3A::from_scale(vec3(-2., 1., 0.5)))]);
    let placed = world.ask(&[front(0., 0.), front(0.3, 0.), front(0.501, 0.)]);
    expect_hit(placed[0], 0, 1.875);
    expect_hit(placed[1], 0, 1.9);
    expect_nothing(placed[2]);
}

#[test]
fn curves_taper_and_do_not_join_their_neighbors() {
    let mut world = wires(
        &[Vec3::ZERO, Vec3::Y, vec3(2., 1., 0.), 2. * Vec3::X],
        &[0.2, 0., 0.05, 0.05],
        &[2, 2],
    );
    // The envelope touches the swept ball where the normal's y component is 0.2.
    let middle = 0.1 / (1.0_f32 - 0.2 * 0.2).sqrt();
    let front = |x, y| ray(vec3(x, y, 3.0), -Vec3::Z);
    let answers = world.ask(&[
        front(0., 0.5),
        front(0.095, 0.5),
        front(0.095, 0.6),
        front(0.0, 0.999),
        front(1., 1.),
        front(2., 0.5),
    ]);
    expect_hit(answers[0], 0, 3. - middle);
    expect_hit(answers[1], 0, 3. - (middle * middle - 0.095 * 0.095).sqrt());
    expect_nothing(answers[2]);
    expect_hit(answers[3], 0, 3. - 0.002 * middle);
    expect_nothing(answers[4]);
    expect_hit(answers[5], 0, 2.95);
    // Reflection and nonuniform scale act on the radii too.
    world.place(&[(0, Affine3A::from_scale(vec3(-2., 1., 0.5)))]);
    let scaled = world.ask(&[front(-4., 0.5), front(-4.101, 0.5)]);
    expect_hit(scaled[0], 0, 2.975);
    expect_nothing(scaled[1]);
}

#[test]
fn curves_keep_the_width_of_a_hair_at_a_distance() {
    let mut world = wires(&[-Vec3::Y, Vec3::Y], &[0.0002; 2], &[2]);
    let front = |x| ray(vec3(x, 0.0, 10.0), -Vec3::Z);
    let answers = world.ask(&[front(0.), front(0.00015), front(0.00021)]);
    expect_hit(answers[0], 0, 9.9998);
    expect_hit(
        answers[1],
        0,
        10. - (0.0002_f32.powi(2) - 0.00015_f32.powi(2)).sqrt(),
    );
    expect_nothing(answers[2]);
}

/// More than a local tree's 65,536 spans, scrambled in storage, with mesh
/// points before them. The address in a leaf must be an absolute point index.
#[test]
fn curves_in_different_blocks_keep_their_addresses() {
    let mut world = World::new(RaySearch::Software, &[card()]);
    const COUNT: usize = 65537;
    let mut points = Vec::with_capacity(2 * COUNT);
    let mut radii = Vec::with_capacity(2 * COUNT);
    let middle = |j: usize| vec3((j % 257) as f32, (j / 257) as f32, 0.);
    let radius = |j: usize| 0.03125 * (1 + j % 5) as f32;
    for i in 0..COUNT {
        let j = i * 317 % COUNT;
        let center = middle(j);
        points.extend([center - Vec3::Y * 0.25, center + Vec3::Y * 0.25]);
        radii.extend([radius(j); 2]);
    }
    let curves = Curves {
        points: &points,
        radii: &radii,
        counts: &vec![2; COUNT],
        named: &[],
    };
    let stored = world.geometry.add_curves(&world.gpu, &curves).unwrap();
    world
        .tracer
        .set_curves(&world.gpu, 1, &stored, &curves)
        .unwrap();
    world.place(&[
        (0, Affine3A::from_translation(-Vec3::X * 10.)),
        (1, Affine3A::IDENTITY),
    ]);
    let ids: Vec<_> = (0..COUNT).step_by(59).chain([COUNT - 1]).collect();
    let rays: Vec<_> = ids
        .iter()
        .flat_map(|&j| {
            let above = middle(j) + Vec3::Z;
            [ray(above, -Vec3::Z), ray(above + Vec3::X * 0.25, -Vec3::Z)]
        })
        .collect();
    for (&j, answers) in ids.iter().zip(world.ask(&rays).chunks(2)) {
        expect_hit(answers[0], 1, 1. - radius(j));
        expect_nothing(answers[1]);
    }
}
