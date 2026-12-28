//! Rays with known answers, for both ways of searching.

use bytemuck::{AnyBitPattern, NoUninit};
use glam::{EulerRot, Mat3, Quat, Vec2, Vec3A, vec2, vec3};

use super::*;
use crate::gpu::testing::{LONELY_WORK_SHADER, ask, searches, test_gpu};

mod changes;
mod curves;
mod everything;
mod roles;
mod touching;

/// Matches `Ray` in `ray.wgsl`.
#[derive(Debug, Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
#[repr(C)]
struct Ray {
    origin: Vec3,
    t_min: f32,
    direction: Vec3,
    t_max: f32,
}

/// Matches `Answer` in the shader below.
#[derive(Debug, Clone, Copy, PartialEq, bytemuck::Pod, bytemuck::Zeroable)]
#[repr(C)]
struct Answer {
    distance: f32,
    object: u32,
    triangle: u32,
    gave_up: u32,
    weights: Vec2,
    /// Whether the search for just anything in the way found something.
    blocked: u32,
    padding: u32,
}

const ANSWER: &str = "
const GOES_ON = false;
const HAS_ROLES = false;
const ORDERED = false;
const TOUCHES = false;
alias Question = Ray;
struct Answer { closest: Hit, blocked: u32, padding: u32 }

fn answer(ray: Ray) -> Answer {
    var closest = closest_hit(ray, RAYS_CAMERA);
    let any = any_hit(ray, RAYS_CAMERA);
    // Not one, but both of them.
    closest.gave_up += any.gave_up;
    return Answer(closest, u32(any.distance >= 0.0), 0u);
}
";

/// The role of things that everybody sees, and that have no order.
const ORDINARY: u32 = 31;

/// Shapes, and a tracer that knows them.
struct World {
    gpu: Gpu,
    search: Search,
    geometry: Geometry,
    tracer: Tracer,
}

impl World {
    fn new(search: RaySearch, shapes: &[(Vec<Vec3>, Vec<[u32; 3]>)]) -> Self {
        let gpu = test_gpu();
        let geometry = Geometry::new(&gpu);
        let search = Search::new(&gpu, search);
        let tracer = Tracer::new(&gpu, &search);
        let mut world = Self {
            gpu,
            search,
            geometry,
            tracer,
        };
        for (index, shape) in shapes.iter().enumerate() {
            world.set_shape(index as u32, shape);
        }
        world
    }

    fn set_shape(&mut self, index: u32, (points, triangles): &(Vec<Vec3>, Vec<[u32; 3]>)) {
        let shape = crate::Shape {
            points,
            triangles,
            normals: None,
            named: &[],
        };
        let stored = self.geometry.add(&self.gpu, &shape).unwrap();
        self.tracer
            .set_shape(&self.gpu, index, &stored, points, triangles)
            .unwrap();
    }

    fn place(&mut self, objects: &[(usize, Affine3A)]) {
        let ordinary = |&(shape, to_world)| (shape, to_world, ORDINARY);
        self.place_with_roles(&objects.iter().map(ordinary).collect::<Vec<_>>());
    }

    fn place_with_roles(&mut self, objects: &[(usize, Affine3A, u32)]) {
        let objects: Vec<_> = objects.iter().copied().map(Some).collect();
        self.follow(&objects, None);
    }

    /// Only these have changed, or anything.
    fn follow(&mut self, objects: &[Option<(usize, Affine3A, u32)>], changed: Option<&[u32]>) {
        let placements = Placements {
            end: objects.len() as u32,
            at: &|number| {
                let (shape, to_world, role) = objects[number as usize]?;
                Some(Placement {
                    shape: shape as u32,
                    to_world,
                    role,
                })
            },
        };
        self.tracer
            .place(&self.gpu, &self.geometry, &placements, changed)
            .unwrap();
    }

    fn ask(&mut self, rays: &[Ray]) -> Vec<Answer> {
        let answers = self.try_to_ask(rays);
        assert!(answers.iter().all(|answer| answer.gave_up == 0));
        answers
    }

    fn try_to_ask(&mut self, rays: &[Ray]) -> Vec<Answer> {
        self.ask_with(ANSWER, rays)
    }

    fn ask_with<Q: NoUninit, A: AnyBitPattern>(&mut self, answer: &str, questions: &[Q]) -> Vec<A> {
        let (enables, functions) = self.search.shader();
        let bound = self.tracer.bind_group(&self.gpu);
        let layout = self
            .gpu
            .device
            .create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                label: Some("points for ray search"),
                entries: &crate::gpu::storage_entries(0..1, true),
            });
        let points = self.gpu.bind_group(
            "points for ray search",
            &layout,
            &[self.geometry.points.buffer()],
        );
        ask(
            &self.gpu,
            &[
                enables,
                RAY_SHADER,
                WHOLE_SHADER,
                include_str!("../shaders/octahedron.wgsl"),
                "@group(1) @binding(0) var<storage, read> points: array<vec4f>;",
                LONELY_WORK_SHADER,
                functions,
                answer,
            ],
            [
                None,
                Some((&layout, &points)),
                Some((self.search.layout(), &bound)),
            ],
            |encoder| self.tracer.record_changes(encoder),
            questions,
        )
    }
}

/// One unit wide, facing +z, around the origin.
fn card() -> (Vec<Vec3>, Vec<[u32; 3]>) {
    let points = [(-0.5, -0.5), (0.5, -0.5), (0.5, 0.5), (-0.5, 0.5)];
    (
        points.map(|(x, y)| vec3(x, y, 0.0)).to_vec(),
        vec![[0, 1, 2], [0, 2, 3]],
    )
}

/// One unit wide, around the origin.
fn cube() -> (Vec<Vec3>, Vec<[u32; 3]>) {
    let points = (0..8)
        .map(|i| vec3((i & 1) as f32, (i >> 1 & 1) as f32, (i >> 2) as f32) - 0.5)
        .collect();
    let faces = [
        [0, 2, 3, 1],
        [4, 5, 7, 6],
        [0, 1, 5, 4],
        [2, 6, 7, 3],
        [0, 4, 6, 2],
        [1, 3, 7, 5],
    ];
    let triangles = faces
        .iter()
        .flat_map(|&[a, b, c, d]| [[a, b, c], [a, c, d]])
        .collect();
    (points, triangles)
}

fn at(x: f32, y: f32, z: f32) -> Affine3A {
    Affine3A::from_translation(vec3(x, y, z))
}

fn ray(origin: Vec3, direction: Vec3) -> Ray {
    Ray {
        origin,
        t_min: 0.0,
        direction,
        t_max: f32::MAX,
    }
}

#[track_caller]
fn expect_hit(answer: Answer, object: u32, distance: f32) {
    assert_eq!(answer.object, object, "wrong object: {answer:?}");
    assert!(
        (answer.distance - distance).abs() < 1e-5,
        "expected distance {distance}: {answer:?}"
    );
    assert_eq!(answer.blocked, 1, "met but not blocked: {answer:?}");
}

#[track_caller]
fn expect_nothing(answer: Answer) {
    assert!(answer.distance < 0.0 && answer.blocked == 0, "{answer:?}");
}

#[test]
fn nine_rays_with_known_answers() {
    for search in searches() {
        let mut world = World::new(search, &[card(), cube()]);
        let quarter_turn = Affine3A::from_rotation_y(45f32.to_radians());
        world.place(&[
            (
                0,
                at(0.0, 0.0, -2.0) * Affine3A::from_scale(vec3(2.0, 2.0, 1.0)),
            ),
            (1, at(3.0, 0.0, -2.0) * quarter_turn),
        ]);
        let ahead = -Vec3::Z;
        let answers = world.ask(&[
            // Straight at the card, a quarter to the right and an eighth up.
            ray(vec3(0.5, 0.25, 0.0), ahead),
            // Past everything.
            ray(vec3(1.5, 0.0, 0.0), ahead),
            // At the cube's edge, which the turn brought forward by half a diagonal.
            ray(vec3(3.0, 0.1, 0.0), ahead),
            // Starts behind the card.
            ray(vec3(0.5, 0.25, -3.0), ahead),
            // Ends before the card.
            Ray {
                t_max: 1.9,
                ..ray(vec3(0.5, 0.25, 0.0), ahead)
            },
            // Starts after the card.
            Ray {
                t_min: 2.1,
                ..ray(vec3(0.5, 0.25, 0.0), ahead)
            },
            // From inside the cube, out through its far edge.
            ray(vec3(3.0, 0.1, -2.0), ahead),
            // Through the card's plane but beside it, then sideways into the cube.
            ray(vec3(1.2, 0.1, -2.0), Vec3::X),
            // A direction twice as long halves the distance.
            ray(vec3(0.5, 0.25, 0.0), ahead * 2.0),
        ]);
        let half_diagonal = 0.5f32.sqrt();
        expect_hit(answers[0], 0, 2.0);
        // The card is two units wide here: (0.75, 0.625) of it lies in the first
        // triangle, whose weights are x - y and y.
        assert_eq!(answers[0].triangle, 0);
        assert!(answers[0].weights.distance(vec2(0.125, 0.625)) < 1e-5);
        expect_nothing(answers[1]);
        expect_hit(answers[2], 1, 2.0 - half_diagonal);
        expect_nothing(answers[3]);
        expect_nothing(answers[4]);
        expect_nothing(answers[5]);
        expect_hit(answers[6], 1, half_diagonal);
        expect_hit(answers[7], 1, 1.8 - half_diagonal);
        expect_hit(answers[8], 0, 1.0);
    }
}

/// Nobody knows what the card's hardware does with such rays, so they never get there.
#[test]
fn rays_that_lead_nowhere_are_not_searched() {
    let sound = ray(Vec3::Z, -Vec3::Z);
    let mut rays = vec![ray(Vec3::Z, Vec3::ZERO)];
    for wrong in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
        for axis in Vec3::AXES {
            rays.push(ray(wrong * axis, -Vec3::Z));
            rays.push(ray(Vec3::Z, wrong * axis));
        }
        let t_min = wrong;
        rays.push(Ray { t_min, ..sound });
        let t_max = wrong;
        rays.push(Ray { t_max, ..sound });
    }
    for search in searches() {
        let mut world = World::new(search, &[card()]);
        world.place(&[(0, Affine3A::IDENTITY)]);
        expect_hit(world.ask(&[sound])[0], 0, 1.0);
        for (ray, answer) in rays.iter().zip(world.try_to_ask(&rays)) {
            assert_eq!(answer.gave_up, 2, "{search:?} {ray:?}");
            expect_nothing(answer);
        }
    }
}

#[test]
fn moved_mirrored_and_nested_copies() {
    for search in searches() {
        let mut world = World::new(search, &[card(), cube()]);
        let down = |x: f32, z: f32| ray(vec3(x, 5.0, z), -Vec3::Y);
        // A mirrored cube, and a copy inside a copy: turned, stretched, then moved.
        let mirrored = at(-2.0, 0.0, 0.0) * Affine3A::from_scale(vec3(-1.0, 3.0, 1.0));
        let outer = at(2.0, 0.0, 0.0) * Affine3A::from_scale(vec3(1.0, 2.0, 1.0));
        let inner = at(0.0, 1.0, 0.0) * Affine3A::from_rotation_z(90f32.to_radians());
        world.place(&[(1, mirrored), (1, outer * inner)]);
        let answers = world.ask(&[down(-2.0, 0.1), down(2.0, 0.1), down(0.0, 0.1)]);
        expect_hit(answers[0], 0, 3.5);
        expect_hit(answers[1], 1, 2.0);
        expect_nothing(answers[2]);

        // The first object leaves: the other moves up in the count, and no trace stays.
        world.place(&[(1, outer * inner)]);
        let answers = world.ask(&[down(-2.0, 0.1), down(2.0, 0.1)]);
        expect_nothing(answers[0]);
        expect_hit(answers[1], 0, 2.0);

        // An empty scene answers too.
        world.place(&[]);
        expect_nothing(world.ask(&[down(2.0, 0.1)])[0]);
    }
}

#[test]
fn shapes_can_come_and_go() {
    for search in searches() {
        let mut world = World::new(search, &[card()]);
        world.place(&[(0, at(0.0, 0.0, -1.0))]);
        let ahead = ray(Vec3::ZERO, -Vec3::Z);
        expect_hit(world.ask(&[ahead])[0], 0, 1.0);

        world.set_shape(1, &cube());
        world.place(&[(0, at(0.0, 0.0, -2.0)), (1, at(0.0, 0.0, -1.0))]);
        expect_hit(world.ask(&[ahead])[0], 1, 0.5);

        // The first shape turns into another one, in the same place of the list.
        world.set_shape(0, &cube());
        world.place(&[(0, at(0.0, 0.0, -2.0))]);
        expect_hit(world.ask(&[ahead])[0], 0, 1.5);

        // A new one takes the room of a removed one, and leaves the others alone.
        world.tracer.remove_shape(1);
        world.set_shape(1, &card());
        world.place(&[(0, at(0.0, 0.0, -2.0)), (1, at(0.0, 0.0, -1.0))]);
        expect_hit(world.ask(&[ahead])[0], 1, 1.0);
        let behind = ray(vec3(0.0, 0.0, -1.1), -Vec3::Z);
        expect_hit(world.ask(&[behind])[0], 0, 0.4);
    }
}

/// A small random number generator, so the test asks the same questions every time.
struct Dice(u64);

impl Dice {
    fn roll(&mut self) -> f32 {
        self.0 = self
            .0
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        ((self.0 >> 40) as f32) / (1u64 << 24) as f32
    }

    fn point(&mut self, reach: f32) -> Vec3 {
        (vec3(self.roll(), self.roll(), self.roll()) * 2.0 - 1.0) * reach
    }
}

/// How far away the first thing is that a ray meets, with the numbers of the object and the triangle.
type Nearest = Option<(f64, u32, u32)>;

/// What the ray meets, tested one triangle after the other in double precision.
/// `None` when it passes so close to an edge that two right answers can differ.
fn reference(
    ray: &Ray,
    shapes: &[(Vec<Vec3>, Vec<[u32; 3]>)],
    objects: &[(usize, Affine3A)],
) -> Option<Nearest> {
    let origin = ray.origin.as_dvec3();
    let direction = ray.direction.as_dvec3();
    let mut best: Nearest = None;
    let mut unclear = false;
    for (object, (shape, to_world)) in objects.iter().enumerate() {
        let (points, triangles) = &shapes[*shape];
        for (index, triangle) in triangles.iter().enumerate() {
            let [a, b, c] = triangle.map(|corner| {
                to_world
                    .transform_point3(points[corner as usize])
                    .as_dvec3()
            });
            let (ab, ac) = (b - a, c - a);
            let p = direction.cross(ac);
            let determinant = ab.dot(p);
            let from_a = origin - a;
            let u = from_a.dot(p) / determinant;
            let q = from_a.cross(ab);
            let v = direction.dot(q) / determinant;
            let distance = ac.dot(q) / determinant;
            let inside = u.min(v).min(1.0 - u - v);
            if distance < 1e-4 || inside < -1e-4 {
                continue;
            }
            unclear |= inside < 1e-4;
            if best.is_none_or(|(nearest, ..)| distance < nearest) {
                best = Some((distance, object as u32, index as u32));
            }
        }
    }
    (!unclear).then_some(best)
}

#[test]
fn ten_thousand_random_rays() {
    let mut dice = Dice(7);
    // Triangles thrown in the air, and the two known shapes.
    let loose: Vec<Vec3> = (0..600).map(|_| dice.point(1.0)).collect();
    let loose_triangles = (0..200).map(|i| [3 * i, 3 * i + 1, 3 * i + 2]).collect();
    let shapes = [card(), cube(), (loose, loose_triangles)];
    let objects: Vec<(usize, Affine3A)> = (0..120)
        .map(|i| {
            let turn = Quat::from_euler(
                EulerRot::XYZ,
                dice.roll() * 6.0,
                dice.roll() * 6.0,
                dice.roll() * 6.0,
            );
            let size = dice.point(0.8) + dice.point(0.1).signum() * 0.3;
            let turned = Mat3::from_quat(turn) * Mat3::from_diagonal(size);
            (
                i % 3,
                Affine3A::from_mat3_translation(turned, dice.point(5.0)),
            )
        })
        .collect();
    let rays: Vec<Ray> = (0..10_000)
        .map(|_| {
            let origin = dice.point(7.0);
            ray(origin, (dice.point(4.0) - origin).normalize())
        })
        .collect();
    let truth: Vec<_> = rays
        .iter()
        .map(|ray| reference(ray, &shapes, &objects))
        .collect();
    let clear = truth.iter().flatten().count();
    let met = truth.iter().flatten().flatten().count();
    assert!(clear > 9_900, "only {clear} rays have a clear answer");
    assert!(met > 3_000, "only {met} rays meet anything");

    for search in searches() {
        let mut world = World::new(search, &shapes);
        world.place(&objects);
        compare(&rays, &truth, &world.ask(&rays));
    }
}

/// Checks answers against [`reference`].
#[track_caller]
fn compare(rays: &[Ray], truth: &[Option<Nearest>], answers: &[Answer]) {
    for (ray, (truth, answer)) in rays.iter().zip(truth.iter().zip(answers)) {
        let Some(truth) = truth else { continue };
        assert_eq!(truth.is_some(), answer.blocked == 1, "{ray:?}");
        match truth {
            None => assert!(answer.distance < 0.0, "{ray:?} {answer:?}"),
            Some((distance, object, triangle)) => {
                let off = (f64::from(answer.distance) - distance).abs();
                assert!(off < 1e-4 * distance.max(1.0), "{answer:?} {truth:?}");
                assert_eq!((answer.object, answer.triangle), (*object, *triangle));
            }
        }
    }
}

/// A sheet that is rolled up more and more, then crumpled, and then one with fewer triangles.
#[test]
fn shapes_can_bend() {
    const SIDE: u32 = 24;
    let place = |number: u32| {
        let [x, y] = [number % (SIDE + 1), number / (SIDE + 1)];
        [x, y].map(|place| place as f32 / SIDE as f32 - 0.5)
    };
    let sheet = |turn: f32, side: u32| {
        let points = (0..(SIDE + 1) * (SIDE + 1)).map(|number| {
            let [x, y] = place(number);
            let (sin, cos) = (turn * x).sin_cos();
            vec3(sin / turn, y, (1.0 - cos) / turn)
        });
        let triangles = (0..side * side).flat_map(|number| {
            let [x, y] = [number % side, number / side];
            let [a, d] = [y, y + 1].map(|y| y * (SIDE + 1) + x);
            [[a, a + 1, d + 1], [a, d + 1, d]]
        });
        (points.collect::<Vec<Vec3>>(), triangles.collect())
    };
    let mut dice = Dice(3);
    let mut crumpled = sheet(1.0, SIDE);
    (crumpled.0).fill_with(|| dice.point(0.5));
    let rolled = [0.01, 0.5, 1.0, 2.5, 5.0, -5.0, 0.01].map(|turn| sheet(turn, SIDE));
    let shapes = (rolled.into_iter()).chain([crumpled, sheet(1.0, SIDE), sheet(1.0, 9)]);
    let objects = [(0, at(0.0, 0.0, 0.0)), (0, at(0.4, 0.3, 0.2))];
    for search in searches() {
        let mut world = World::new(search, &[cube()]);
        for shape in shapes.clone() {
            world.set_shape(0, &shape);
            world.place(&objects);
            let rays: Vec<Ray> = (0..300)
                .map(|_| {
                    let origin = dice.point(1.5);
                    ray(origin, (dice.point(0.5) - origin).normalize())
                })
                .collect();
            let shape = [shape];
            let truth = rays.iter().map(|ray| reference(ray, &shape, &objects));
            let truth: Vec<_> = truth.collect();
            let met = truth.iter().flatten().flatten().count();
            assert!(met > 40, "only {met} rays meet anything");
            compare(&rays, &truth, &world.ask(&rays));
        }
    }
}
