//! The walk through the trees next to a search that tries every triangle, with the same arithmetic. So
//! whatever differs is the fault of a box or of the walk.

use glam::Vec3Swizzles;

use super::*;

type Mesh = (Vec<Vec3>, Vec<[u32; 3]>);
type Thing = (usize, Affine3A);

/// Matches `Hit` in `ray.wgsl`.
#[derive(Debug, Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
#[repr(C)]
struct Found {
    distance: f32,
    object: u32,
    triangle: u32,
    gave_up: u32,
    weights: Vec2,
}

/// Matches `Answer` in the shader below.
#[derive(Debug, Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
#[repr(C)]
struct Both {
    walked: Found,
    tried: Found,
}

/// These are the first shapes in a new list, so their triangles follow each other there. Which one an
/// object has is in the upper bits of its role, where nobody looks as long as nothing has an order.
fn both_ways(shapes: &[Mesh]) -> String {
    let mut end = 0;
    let parts = shapes.iter().map(|(_, triangles)| {
        let start = end;
        end += triangles.len();
        format!("vec2u({start}u, {end}u)")
    });
    let parts: Vec<String> = parts.collect();
    format!(
        "
const GOES_ON = false;
const HAS_ROLES = false;
const ORDERED = false;
const TOUCHES = false;
alias Question = Ray;
struct Answer {{ walked: Hit, tried: Hit }}

fn triangles_of(shape: u32) -> vec2u {{
    var parts = array<vec2u, {}>({});
    return parts[shape];
}}

fn answer(ray: Ray) -> Answer {{
    var tried = NOTHING_MET;
    for (var row = 0u; row < arrayLength(&placed_shapes); row++) {{
        let placed = placed_shapes[row];
        if placed.role == 0u {{
            // There is nothing in this row.
            continue;
        }}
        let direction = transform_by_rows(placed.to_shape, vec4f(ray.direction, 0.0));
        let origin = transform_by_rows(placed.to_shape, vec4f(ray.origin, 1.0));
        let shear = shear_to(direction);
        let part = triangles_of(placed.role >> 8u);
        for (var i = part.x; i < part.y; i++) {{
            let triangle = leaf_triangles[i];
            let met = meet_triangle(triangle.a - origin, triangle.b - origin, triangle.c - origin, shear);
            let is_first = tried.distance < 0.0 || met.x < tried.distance;
            if met.x >= ray.t_min && met.x < ray.t_max && is_first {{
                tried = Hit(met.x, placed.object, triangle.index, 0u, met.yz);
            }}
        }}
    }}
    return Answer(closest_hit(ray, RAYS_CAMERA), tried);
}}",
        parts.len(),
        parts.join(", ")
    )
}

/// Rays to places well inside of triangles, from anywhere and along an axis.
fn rays_to(things: &[Thing], shapes: &[Mesh], reach: f32, dice: &mut Dice) -> Vec<Ray> {
    let rays = (0..3000).map(|i| {
        let (shape, to_world) = things[(dice.roll() * things.len() as f32) as usize];
        let (points, triangles) = &shapes[shape];
        let triangle = triangles[(dice.roll() * triangles.len() as f32) as usize];
        let [a, b, c] = triangle.map(|corner| points[corner as usize]);
        let (u, v) = (0.1 + 0.4 * dice.roll(), 0.1 + 0.35 * dice.roll());
        let there = to_world.transform_point3(a + u * (b - a) + v * (c - a));
        let mut away = dice.point(reach);
        if i % 2 == 0 {
            away *= Vec3::AXES[i / 2 % 3];
        }
        ray(there + away, -away.normalize())
    });
    rays.collect()
}

/// Rays meet the same things, whether they walk or try everything.
fn check(what: &str, things: &[Thing], shapes: &[Mesh], rays: &[Ray]) {
    let with_role = |&(shape, to_world): &Thing| (shape, to_world, ORDINARY | (shape as u32) << 8);
    let mut world = World::new(RaySearch::Software, shapes);
    world.place_with_roles(&things.iter().map(with_role).collect::<Vec<_>>());
    let answers: Vec<Both> = world.ask_with(&both_ways(shapes), rays);
    let mut met = 0;
    for (ray, Both { walked, tried }) in rays.iter().zip(answers) {
        assert_eq!(walked.gave_up, 0, "{what}: {ray:?}");
        met += usize::from(tried.distance >= 0.0);
        let [walk, right] = [walked, tried].map(|found| {
            if found.distance < 0.0 {
                f32::MAX
            } else {
                found.distance
            }
        });
        // The compiler may put the same arithmetic in another order.
        let slack = 1e-5 * right + 1e-6 * ray.origin.length();
        if (walk - right).abs() <= slack {
            continue;
        }
        let nearer = if walk < right { walked } else { tried };
        let [u, v] = nearer.weights.to_array();
        let from_edge = u.min(v).min(1.0 - u - v);
        assert!(from_edge < 1e-3, "{what}: {ray:?} {walked:?} {tried:?}");
    }
    assert!(met > rays.len() / 2, "{what}: only {met} meet something");
}

fn turn(dice: &mut Dice) -> Mat3 {
    let [x, y, z] = [0; 3].map(|_| 6.3 * dice.roll());
    Mat3::from_quat(Quat::from_euler(EulerRot::XYZ, x, y, z))
}

/// Ten to a power between these two.
fn power(low: f32, high: f32, dice: &mut Dice) -> f32 {
    10_f32.powf(low + (high - low) * dice.roll())
}

/// A square of `across` times as many small ones.
fn tiles(across: u32) -> Mesh {
    let place = |line: u32| line as f32 / across as f32 - 0.5;
    let point = |i: u32| vec3(place(i % (across + 1)), 0.0, place(i / (across + 1)));
    let square = |i: u32| {
        let first = i + i / across;
        let below = first + across + 1;
        [[first, below, first + 1], [first + 1, below, below + 1]]
    };
    let points = (0..(across + 1).pow(2)).map(point);
    let triangles = (0..across.pow(2)).flat_map(square);
    (points.collect(), triangles.collect())
}

#[test]
fn the_walk_finds_what_trying_everything_finds() {
    let dice = &mut Dice(70);
    let crumbs = (0..60).map(|_| dice.point(1.0)).collect();
    let crumbs = (
        crumbs,
        (0..20).map(|i| [3 * i, 3 * i + 1, 3 * i + 2]).collect(),
    );
    let shapes = [card(), cube(), crumbs, tiles(8)];
    let mut place = |what: &str, reach: f32, middle: Vec3, sizes: &dyn Fn(&mut Dice) -> Vec3| {
        let things = (0..200).map(|i| {
            let turned = turn(dice) * Mat3::from_diagonal(sizes(dice)) * turn(dice);
            let place = middle + dice.point(reach);
            (
                i % shapes.len(),
                Affine3A::from_mat3_translation(turned, place),
            )
        });
        let things: Vec<Thing> = things.collect();
        let rays = rays_to(&things, &shapes, reach, dice);
        check(what, &things, &shapes, &rays);
    };
    place("very flat", 3.0, Vec3::ZERO, &|dice| {
        [0; 3].map(|_| power(-4.0, 0.0, dice)).into()
    });
    place("small and huge", 1e3, Vec3::ZERO, &|dice| {
        Vec3::splat(power(-1.0, 4.0, dice))
    });
    // A hundred kilometers away from where the card counts.
    let far = vec3(1e5, -7e4, 4e4);
    place("far away", 20.0, far, &|dice| {
        Vec3::splat(power(-0.5, 1.0, dice))
    });

    // Everything on a grid, and rays that run exactly in the sides of the boxes.
    let whole = |reach: f32, dice: &mut Dice| dice.point(reach).round();
    let things = (0..150).map(|i| {
        let quarters = Mat3::from_cols_array(
            &Mat3::from_rotation_y((i % 4) as f32 * std::f32::consts::FRAC_PI_2)
                .to_cols_array()
                .map(f32::round),
        );
        let sizes = Mat3::from_diagonal(Vec3::ONE + whole(1.0, dice).abs());
        (
            i % shapes.len(),
            Affine3A::from_mat3_translation(quarters * sizes, whole(6.0, dice)),
        )
    });
    let things: Vec<Thing> = things.collect();
    let rays = (0..3000).map(|i| {
        let mut origin = 0.5 * whole(14.0, dice);
        origin[(i + 1 + i / 3 % 2) % 3] += 0.13;
        let way = if dice.roll() < 0.5 { -1.0 } else { 1.0 };
        ray(origin, way * Vec3::AXES[i % 3])
    });
    check("on a grid", &things, &shapes, &rays.collect::<Vec<_>>());
}

/// Exactly where two tiles meet, a ray meets one of them. Boxes around tiles have no height, so it
/// leaves them where it comes in, and rounding decides whether it was in there at all.
#[test]
fn nothing_gets_through_the_seams_of_a_floor() {
    const ACROSS: u32 = 64;
    let dice = &mut Dice(5);
    let floor = Affine3A::from_scale_rotation_translation(
        vec3(7.0, 1.0, 5.0),
        Quat::from_rotation_y(0.3),
        vec3(0.1, -0.7, 0.3),
    );
    let rays = (0..30_000).map(|i| {
        let seam = 1.0 + (dice.roll() * (ACROSS - 1) as f32).floor();
        let mut there = vec3(seam / ACROSS as f32 - 0.5, 0.0, 0.98 * (dice.roll() - 0.5));
        if i % 2 == 0 {
            there = there.zyx();
        }
        let there = floor.transform_point3(there);
        let origin = there + vec3(1.0, 0.0, 1.0) * dice.point(9.0) + (0.1 + dice.roll()) * Vec3::Y;
        ray(origin, (there - origin).normalize())
    });
    let rays: Vec<Ray> = rays.collect();
    for search in searches() {
        let mut world = World::new(search, &[tiles(ACROSS)]);
        world.place(&[(0, floor)]);
        let answers = world.ask(&rays);
        let lost = answers.iter().filter(|answer| answer.distance < 0.0);
        assert_eq!(lost.count(), 0, "{search:?}");
    }
}
