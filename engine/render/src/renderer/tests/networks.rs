//! What networks work out, against the same steps in Rust.

use glam::{DVec4, Vec4, Vec4Swizzles, dvec4, vec4};

use super::looks::{Look, Place, looks, showing, tiles};
use super::*;
use crate::{Binary, Network, ObjectId, OpenPbr, SceneError, Setting, Space, Step, Unary, Wire};

/// Numbers from 0 to 1 that repeat late.
fn chance(seed: u32) -> impl FnMut() -> f32 {
    let mut state = seed;
    move || {
        state = state.wrapping_mul(747_796_405).wrapping_add(2_891_336_453);
        let bits = (state >> ((state >> 28) + 4)) ^ state;
        (bits.wrapping_mul(277_803_737) >> 8) as f32 / (1 << 24) as f32
    }
}

/// Adds an object that lies as its shape does.
pub(super) fn add(scene: &mut Scene, (points, triangles): &Mesh, material: Material) -> ObjectId {
    let shape = Shape {
        points,
        triangles,
        normals: None,
        named: &[],
    };
    let object = Object {
        shape: scene.add_shape(&shape).unwrap(),
        material: scene.add_material(material).unwrap(),
        to_world: DAffine3::IDENTITY,
    };
    scene.add_object(object).unwrap()
}

const TILES: usize = 64;

/// Four numbers from -3 to 3 for each tile. The first tiles get those that need care.
fn inputs(seed: u32) -> Vec<Vec4> {
    let mut u = chance(seed);
    let any = |_| Vec4::from_array([(); 4].map(|()| 6.0 * u() - 3.0));
    let mut values: Vec<Vec4> = (0..TILES).map(any).collect();
    values[0] = Vec4::ZERO;
    values[1] = vec4(-2.0, -1.0, 1.0, 2.0);
    values[2] = vec4(0.0, 0.5, -0.5, 1.5);
    values[3] = Vec4::ONE;
    if seed.is_multiple_of(2) {
        for (value, number) in values[4..8].iter_mut().zip([0.0, 2.0, -1.0, 3.0]) {
            *value = Vec4::splat(number);
        }
    }
    values
}

/// A network, and what should come out of it.
type Case = (
    &'static str,
    fn(&mut Network, [Wire; 4]) -> Wire,
    fn([DVec4; 4]) -> DVec4,
);

/// Runs networks on the inputs a, b, c and d, which are different on each tile.
fn check(cases: &[Case]) {
    let renderer = renderer(RaySearch::Software);
    let mut scene = renderer.new_scene().unwrap();
    let names = ["a", "b", "c", "d"];
    let values = [1, 2, 3, 4].map(inputs);
    let named = std::array::from_fn::<_, 4, _>(|i| {
        let values = Values::Triangles(&values[i]);
        (names[i], NamedValues::Four(values))
    });
    let (points, triangles) = tiles(TILES);
    let shape = Shape {
        points: &points,
        triangles: &triangles,
        normals: None,
        named: &named,
    };
    let shape = scene.add_shape(&shape).unwrap();
    let mut places = Vec::new();
    for (_, make, _) in cases {
        let material = showing(|network| {
            let inputs = names.map(|name| {
                network.add(Step::Named {
                    name: name.into(),
                    otherwise: Vec4::ZERO,
                })
            });
            make(network, inputs)
        });
        let object = Object {
            shape,
            material: scene.add_material(material).unwrap(),
            to_world: DAffine3::IDENTITY,
        };
        let object = scene.add_object(object).unwrap();
        places.extend((0..TILES).map(|tile| Place::new(object, tile, vec2(0.3, 0.3))));
    }
    let looks = looks(&renderer, &mut scene, DVec3::ZERO, &places);
    let (rows, _) = looks.as_chunks::<TILES>();
    for ((name, _, right), row) in cases.iter().zip(rows) {
        for (tile, look) in row.iter().enumerate() {
            let inputs = std::array::from_fn(|i| values[i][tile].as_dvec4());
            let (right, ours) = (right(inputs), look.base().as_dvec4());
            // In single precision, the errors of large numbers are large.
            let allowed = 3e-6 * (1.0 + right.abs().max_element());
            assert!(
                (ours - right).abs().max_element() < allowed,
                "{name} of {inputs:?} is {ours}, not {right}"
            );
        }
    }
}

/// The card has no room for all of these numbers, and needs each of them twice.
#[test]
fn many_numbers() {
    fn numbers() -> impl Iterator<Item = f32> {
        (1..=40).map(|i| i as f32 / 40.0)
    }
    check(&[(
        "many numbers",
        |network, [a, b, ..]| {
            let numbers: Vec<Wire> = numbers().map(|n| network.add(Step::value(n))).collect();
            let mut result = a;
            for other in [a, b] {
                for &number in &numbers {
                    result = network.add(Step::Mix {
                        from: result,
                        to: other,
                        share: number,
                    });
                    result = network.add(Step::Binary(Binary::Subtract, result, number));
                }
            }
            result
        },
        |[a, b, ..]| {
            let mut result = a;
            for other in [a, b] {
                for number in numbers().map(f64::from) {
                    result = result.lerp(other, number) - number;
                }
            }
            result
        },
    )]);
}

/// A case for a step with one input, which works on each number.
macro_rules! each {
    ($step:ident, $right:expr) => {
        (
            stringify!($step),
            |network, [a, ..]| network.add(Step::Unary(Unary::$step, a)),
            |[a, ..]| a.map($right),
        )
    };
}

/// The same for two inputs.
macro_rules! each_pair {
    ($step:ident, $right:expr) => {
        (
            stringify!($step),
            |network, [a, b, ..]| network.add(Step::Binary(Binary::$step, a, b)),
            |[a, b, ..]| {
                let right: fn(f64, f64) -> f64 = $right;
                DVec4::from_array(std::array::from_fn(|i| right(a[i], b[i])))
            },
        )
    };
}

#[test]
fn steps_on_each_number() {
    check(&[
        each!(Absolute, f64::abs),
        each!(Sign, |a| if a == 0.0 { 0.0 } else { a.signum() }),
        each!(Floor, f64::floor),
        each!(Ceiling, f64::ceil),
        each!(Round, |a| (a + 0.5).floor()),
        each!(Fraction, |a| a - a.floor()),
        each!(SquareRoot, |a| a.max(0.0).sqrt()),
        each!(Exponential, f64::exp),
        each!(Logarithm, |a| if a > 0.0 { a.ln() } else { 0.0 }),
        each!(Sine, f64::sin),
        each!(Cosine, f64::cos),
        each!(ArcSine, |a| a.clamp(-1.0, 1.0).asin()),
        each!(ArcCosine, |a| a.clamp(-1.0, 1.0).acos()),
        each_pair!(Add, |a, b| a + b),
        each_pair!(Subtract, |a, b| a - b),
        each_pair!(Multiply, |a, b| a * b),
        each_pair!(Divide, |a, b| if b == 0.0 { 0.0 } else { a / b }),
        each_pair!(Minimum, f64::min),
        each_pair!(Maximum, f64::max),
        each_pair!(Modulo, |a, b| {
            if b == 0.0 { a } else { a - b * (a / b).floor() }
        }),
        each_pair!(Power, |a, b| {
            let has_answer = if a == 0.0 {
                b >= 0.0
            } else {
                a > 0.0 || b == b.floor()
            };
            if has_answer { a.powf(b) } else { 0.0 }
        }),
        each_pair!(ArcTangent, f64::atan2),
        // Close to a quarter of a turn, tangents are too large to compare.
        (
            "Tangent",
            |network, [a, ..]| {
                let less = network.add(Step::value(0.45));
                let a = network.add(Step::Binary(Binary::Multiply, a, less));
                network.add(Step::Unary(Unary::Tangent, a))
            },
            |[a, ..]| a.map(|a| (f64::from(0.45_f32) * a).tan()),
        ),
    ]);
}

#[test]
fn steps_that_mix_numbers() {
    check(&[
        (
            "length",
            |network, [a, ..]| network.add(Step::Unary(Unary::Length, a)),
            |[a, ..]| DVec4::splat(a.truncate().length()),
        ),
        (
            "normalize",
            |network, [a, ..]| network.add(Step::Unary(Unary::Normalize, a)),
            |[a, ..]| a.truncate().normalize_or_zero().extend(1.0),
        ),
        (
            "dot",
            |network, [a, b, ..]| network.add(Step::Binary(Binary::Dot, a, b)),
            |[a, b, ..]| DVec4::splat(a.truncate().dot(b.truncate())),
        ),
        (
            "cross",
            |network, [a, b, ..]| network.add(Step::Binary(Binary::Cross, a, b)),
            |[a, b, ..]| a.truncate().cross(b.truncate()).extend(1.0),
        ),
        (
            "mix",
            |network, [from, to, share, _]| network.add(Step::Mix { from, to, share }),
            |[a, b, c, _]| a + c * (b - a),
        ),
        (
            "choose",
            |network, [this, that, then, otherwise]| {
                network.add(Step::Choose {
                    this,
                    that,
                    then,
                    otherwise,
                })
            },
            |[a, b, c, d]| DVec4::select(a.cmpgt(b), c, d),
        ),
        (
            "choose between equals",
            |network, [a, b, c, _]| {
                network.add(Step::Choose {
                    this: a,
                    that: a,
                    then: b,
                    otherwise: c,
                })
            },
            |[_, _, c, _]| c,
        ),
        (
            "pick",
            |network, [_, b, ..]| network.add(Step::Pick(b, [2, 0, 3, 1])),
            |[_, b, ..]| dvec4(b.z, b.x, b.w, b.y),
        ),
        (
            "combine",
            |network, [a, b, c, d]| network.add(Step::Combine([d, c, b, a])),
            |[a, b, c, d]| dvec4(d.x, c.x, b.x, a.x),
        ),
        (
            "transform",
            |network, [_, _, c, _]| {
                let rows = [
                    vec4(0.5, -1.0, 2.0, 3.0),
                    vec4(0.0, 4.0, 0.0, -1.0),
                    vec4(1.0, 1.0, 1.0, 0.0),
                ];
                network.add(Step::Transform(c, rows))
            },
            |[_, _, c, _]| {
                let x = 0.5 * c.x - c.y + 2.0 * c.z + 3.0;
                dvec4(x, 4.0 * c.y - 1.0, c.x + c.y + c.z, c.w)
            },
        ),
        (
            "color to hue, saturation and value",
            |network, [a, ..]| network.add(Step::Unary(Unary::ToHsv, a)),
            |[c, ..]| {
                let (most, least) = (c.x.max(c.y).max(c.z), c.x.min(c.y).min(c.z));
                let range = most - least;
                if most <= 0.0 || range == 0.0 {
                    return dvec4(0.0, 0.0, most, c.w);
                }
                // How far around a wheel of six colors.
                let sixths = if most == c.x {
                    ((c.y - c.z) / range).rem_euclid(6.0)
                } else if most == c.y {
                    (c.z - c.x) / range + 2.0
                } else {
                    (c.x - c.y) / range + 4.0
                };
                dvec4(sixths / 6.0, range / most, most, c.w)
            },
        ),
        (
            "hue, saturation and value to color",
            |network, [a, ..]| network.add(Step::Unary(Unary::FromHsv, a)),
            |[c, ..]| {
                let place = 6.0 * (c.x - c.x.floor());
                let (v, f) = (c.z, place.fract());
                let (p, q, t) = (
                    v * (1.0 - c.y),
                    v * (1.0 - c.y * f),
                    v * (1.0 - c.y * (1.0 - f)),
                );
                let [r, g, b] = match place as u32 {
                    0 => [v, t, p],
                    1 => [q, v, p],
                    2 => [p, v, t],
                    3 => [p, q, v],
                    4 => [t, p, v],
                    _ => [v, p, q],
                };
                dvec4(r, g, b, c.w)
            },
        ),
    ]);
}

/// What `mx_fractal3d_noise_float` of MaterialX gives, asked once on the same card.
#[test]
fn noise_is_the_same_as_in_materialx() {
    let known = [
        (vec3(7.925989, -1.5237608, 4.838764), 1, 0.5247807),
        (vec3(195.899, -35.376083, 131.37395), 1, 0.2961526),
        (vec3(-271.97754, -250.90831, -294.48825), 1, -0.5763337),
        (vec3(-5.423259, -1.1002512, 4.061755), 2, 0.34431246),
        (vec3(113.71443, 230.13177, 24.305285), 3, 0.09301402),
        (vec3(-0.44589424, -7.007353, -4.444436), 4, 0.19077252),
        (vec3(44.595695, -24.119997, -76.56598), 6, 0.3837854),
        (vec3(1.5, 2.5, 3.5), 0, 0.0),
        // Without smaller waves on top there is nothing at whole numbers.
        (vec3(3.0, -7.0, 12.0), 1, 0.0),
    ];
    let renderer = renderer(RaySearch::Software);
    let mut scene = renderer.new_scene().unwrap();
    let mesh = tiles(1);
    let places = known.map(|(place, octaves, _)| {
        let material = showing(|network| {
            let place = network.add(Step::color(place));
            let lacunarity = network.add(Step::value(2.1));
            let diminish = network.add(Step::value(0.55));
            network.add(Step::Noise {
                place,
                octaves,
                lacunarity,
                diminish,
            })
        });
        Place::new(add(&mut scene, &mesh, material), 0, Vec2::ZERO)
    });
    let looks = looks(&renderer, &mut scene, DVec3::ZERO, &places);
    for (look, (place, octaves, right)) in looks.iter().zip(known) {
        let ours = look.base();
        assert!(
            ours.abs_diff_eq(Vec4::splat(right), 1e-6),
            "{place}, {octaves}: {ours}"
        );
    }
}

/// Long networks need the same places for one result after the other.
#[test]
fn long_networks_do_not_mix_up_their_results() {
    let mut u = chance(9);
    let values = inputs(5);
    let materials: Vec<(Material, Vec4)> = (0..40)
        .map(|_| {
            let mut network = Network::default();
            let mut results: Vec<(Wire, Vec4)> = Vec::new();
            for step in 0..150 {
                let pick = |u: &mut dyn FnMut() -> f32, results: &[(Wire, Vec4)]| {
                    // Not from farther back than there are places.
                    let back = (u() * results.len().min(12) as f32) as usize;
                    results[results.len() - 1 - back]
                };
                results.push(if step < 12 || u() < 0.1 {
                    let value = values[step % TILES];
                    (network.add(Step::Value(value)), value)
                } else {
                    let ((a, x), (b, y)) = (pick(&mut u, &results), pick(&mut u, &results));
                    match (4.0 * u()) as u32 {
                        0 => {
                            let (c, z) = pick(&mut u, &results);
                            let share = network.add(Step::Unary(Unary::Fraction, c));
                            let step = Step::Mix {
                                from: a,
                                to: b,
                                share,
                            };
                            let z = z - z.floor();
                            (network.add(step), x * (1.0 - z) + y * z)
                        }
                        1 => (network.add(Step::Binary(Binary::Minimum, a, b)), x.min(y)),
                        2 => (network.add(Step::Binary(Binary::Maximum, a, b)), x.max(y)),
                        _ => (network.add(Step::Pick(a, [1, 2, 3, 0])), x.yzwx()),
                    }
                });
            }
            let (wire, right) = results[results.len() - 1];
            let fourth = network.add(Step::Pick(wire, [3; 4]));
            network.set(Setting::BaseColor, wire);
            network.set(Setting::BaseWeight, fourth);
            let material = Material {
                network,
                ..Default::default()
            };
            (material, right)
        })
        .collect();
    let renderer = renderer(RaySearch::Software);
    let mut scene = renderer.new_scene().unwrap();
    let mesh = tiles(1);
    let places: Vec<Place> = materials
        .iter()
        .map(|(material, _)| {
            let object = add(&mut scene, &mesh, material.clone());
            Place::new(object, 0, Vec2::ZERO)
        })
        .collect();
    let looks = looks(&renderer, &mut scene, DVec3::ZERO, &places);
    for (look, (_, right)) in looks.iter().zip(&materials) {
        assert!(
            look.base().abs_diff_eq(*right, 1e-4),
            "{look:?}, not {right}"
        );
    }
}

#[test]
fn networks_with_mistakes_are_refused() {
    let renderer = renderer(RaySearch::Software);
    let mut scene = renderer.new_scene().unwrap();
    let mut refusal = |make: &dyn Fn(&mut Network)| {
        let mut material = Material::default();
        make(&mut material.network);
        match scene.add_material(material) {
            Ok(_) => None,
            Err(Error::Scene(why)) => Some(why),
            Err(error) => panic!("{error}"),
        }
    };
    // This is the first step, which does not exist yet when it is used.
    let first = Network::default().add(Step::value(1.0));
    let itself = |network: &mut Network| _ = network.add(Step::Unary(Unary::Sine, first));
    assert_eq!(refusal(&itself), Some(SceneError::NoSuchStep));
    let nothing = |network: &mut Network| network.set(Setting::BaseColor, first);
    assert_eq!(refusal(&nothing), Some(SceneError::NoSuchStep));

    let no_number = |network: &mut Network| _ = network.add(Step::value(f32::NAN));
    let what = "the numbers of the network".into();
    assert_eq!(refusal(&no_number), Some(SceneError::NotFinite { what }));
    let fifth = |network: &mut Network| {
        let value = network.add(Step::value(1.0));
        network.add(Step::Pick(value, [0, 1, 2, 4]));
    };
    let out_of_range = |why| matches!(why, Some(SceneError::OutOfRange { .. }));
    assert!(out_of_range(refusal(&fifth)));
    let endless = |network: &mut Network| {
        let one = network.add(Step::value(1.0));
        network.add(Step::Noise {
            place: one,
            octaves: 17,
            lacunarity: one,
            diminish: one,
        });
    };
    assert!(out_of_range(refusal(&endless)));

    fn sum(network: &mut Network, wires: &[Wire]) -> Wire {
        let wires = wires.iter().copied();
        let sum = wires.reduce(|a, b| network.add(Step::Binary(Binary::Add, a, b)));
        sum.unwrap()
    }
    let sines = |network: &mut Network, count: usize| -> Vec<Wire> {
        let one = network.add(Step::value(1.0));
        let sine = Step::Unary(Unary::Sine, one);
        (0..count).map(|_| network.add(sine.clone())).collect()
    };
    // Each is only needed once. So the others do not wait, although all of them come first.
    let once = |network: &mut Network| {
        let sines = sines(network, 100);
        let sum = sum(network, &sines);
        network.set(Setting::BaseColor, sum);
    };
    assert_eq!(refusal(&once), None);
    // Here all of them have to wait for their sum.
    let shares = |count: usize| {
        move |network: &mut Network| {
            let sines = sines(network, count);
            let whole = sum(network, &sines);
            let share = |&sine| network.add(Step::Binary(Binary::Divide, sine, whole));
            let shares: Vec<Wire> = sines.iter().map(share).collect();
            let sum = sum(network, &shares);
            network.set(Setting::BaseColor, sum);
        }
    };
    assert_eq!(refusal(&shares(15)), None);
    assert_eq!(refusal(&shares(16)), Some(SceneError::NetworkTooLarge));
    // Here they have to wait while two numbers are added. Those can be made again, but not one
    // instead of the other.
    let meanwhile = |count: usize| {
        move |network: &mut Network| {
            let sines = sines(network, count);
            let numbers = [1.0, 2.0].map(|number| network.add(Step::value(number)));
            let sums = [&sines[..], &numbers, &sines].map(|wires| sum(network, wires));
            let settings = [
                Setting::BaseColor,
                Setting::SpecularColor,
                Setting::CoatColor,
            ];
            for (setting, sum) in settings.into_iter().zip(sums) {
                network.set(setting, sum);
            }
        }
    };
    assert_eq!(refusal(&meanwhile(14)), None);
    assert_eq!(refusal(&meanwhile(15)), Some(SceneError::NetworkTooLarge));
    // Nobody asks for these numbers, so they take no room.
    let unused = |network: &mut Network| {
        (0..1000).for_each(|_| _ = network.add(Step::value(1.0)));
    };
    assert_eq!(refusal(&unused), None);
    let long = |network: &mut Network| {
        let mut wire = network.add(Step::value(1.0));
        for _ in 0..512 {
            wire = network.add(Step::Unary(Unary::Sine, wire));
        }
        network.set(Setting::BaseColor, wire);
    };
    assert_eq!(refusal(&long), Some(SceneError::NetworkTooLarge));
}

/// Three corners with their own normals and tangents, on an object that is turned,
/// stretched, mirrored and far away.
#[test]
fn places_and_normals_follow_the_object() {
    let points = [
        vec3(0.0, 0.0, 0.0),
        vec3(0.0, 0.0, 1.0),
        vec3(1.0, 0.0, 0.0),
    ];
    let normals = [
        vec3(0.2, 1.0, -0.4),
        vec3(-0.3, 1.0, 0.1),
        vec3(0.1, 1.0, 0.3),
    ];
    let tangents = [
        vec4(1.0, -0.2, 0.0, -1.0),
        vec4(0.9, 0.2, 0.1, -1.0),
        vec4(1.1, 0.0, -0.2, -1.0),
    ];
    let shape = Shape {
        points: &points,
        triangles: &[[0, 1, 2]],
        normals: Some(Values::Points(&normals)),
        named: &[("tangents", NamedValues::Four(Values::Points(&tangents)))],
    };
    let eye = dvec3(3000.0, -200.0, 1000.0);
    let to_world = DAffine3::from_translation(eye + dvec3(1.0, -2.0, 3.0))
        * DAffine3::from_rotation_z(0.4)
        * DAffine3::from_rotation_x(0.3)
        * DAffine3::from_scale(dvec3(-1.5, 0.5, 2.0));
    let relative = vec3(0.3, -0.5, 0.8);
    let renderer = renderer(RaySearch::Software);
    let mut scene = renderer.new_scene().unwrap();
    let shape = scene.add_shape(&shape).unwrap();
    fn tangents_of(network: &mut Network) -> Wire {
        network.add(Step::Named {
            name: "tangents".into(),
            otherwise: Vec4::ZERO,
        })
    }
    let steps: [fn(&mut Network) -> Wire; 7] = [
        |network| network.add(Step::Position(Space::Shape)),
        |network| network.add(Step::Position(Space::World)),
        |network| network.add(Step::Normal(Space::Shape)),
        |network| network.add(Step::Normal(Space::World)),
        |network| {
            let normal = network.add(Step::color(vec3(0.3, -0.5, 0.8)));
            let tangent = tangents_of(network);
            network.add(Step::Bend { normal, tangent })
        },
        // Pictures of normals that were made smaller can cancel out.
        |network| {
            let normal = network.add(Step::color(Vec3::ZERO));
            let tangent = tangents_of(network);
            network.add(Step::Bend { normal, tangent })
        },
        |network| {
            let tangent = tangents_of(network);
            network.add(Step::ToWorld(tangent))
        },
    ];
    let weights = [0.5, 0.2, 0.3];
    let blend = |values: [Vec3; 3]| -> DVec3 {
        let each = std::iter::zip(weights, values);
        each.map(|(weight, value)| f64::from(weight) * value.as_dvec3())
            .sum()
    };
    // Stands upright on the surface and points outside, also in a mirror.
    let to_world_normal = to_world.matrix3.inverse().transpose();
    let (point, normal) = (blend(points), blend(normals.map(Vec3::normalize)));
    let tangent = blend(tangents.map(Vec4::truncate));
    let bent = f64::from(relative.x) * tangent - f64::from(relative.y) * normal.cross(tangent)
        + f64::from(relative.z) * normal;
    let right = [
        point,
        to_world.transform_point3(point),
        normal.normalize(),
        (to_world_normal * normal).normalize(),
        (to_world_normal * bent).normalize(),
        (to_world_normal * normal).normalize(),
        to_world.matrix3 * tangent,
    ];
    let outside = (to_world_normal * DVec3::Y).normalize();
    let mut places = Vec::new();
    for step in steps {
        let object = Object {
            shape,
            material: scene.add_material(showing(step)).unwrap(),
            to_world,
        };
        let object = scene.add_object(object).unwrap();
        // The answer is the same from both sides.
        for direction in [outside, -outside] {
            places.push(Place {
                direction: direction.as_vec3(),
                ..Place::new(object, 0, vec2(weights[1], weights[2]))
            });
        }
    }
    let looks = looks(&renderer, &mut scene, eye, &places);
    for ((i, look), place) in looks.iter().enumerate().zip(&places) {
        let (ours, right) = (look.base().as_dvec4(), right[i / 2]);
        let allowed = 1e-5 * (1.0 + right.abs().max_element());
        assert!(
            ours.truncate().abs_diff_eq(right, allowed),
            "{i}: {ours}, not {right}"
        );
        assert_eq!(ours.w, 1.0);
        // Without a network for it, the normal is on the side the ray came from.
        let seen = -place.direction.dot(look.normal.truncate());
        assert!(seen > 0.5, "{seen}");
    }
}

/// Every setting that a network can have reaches its place, and nothing else changes.
#[test]
fn every_setting_has_its_place() {
    type Change = fn(&mut OpenPbr, Vec3);
    let settings: [(Setting, Change); 35] = [
        (Setting::BaseColor, |all, v| all.base_color = v),
        (Setting::BaseWeight, |all, v| all.base_weight = v.x),
        (Setting::SpecularColor, |all, v| all.specular_color = v),
        (Setting::SpecularWeight, |all, v| all.specular_weight = v.x),
        (Setting::CoatColor, |all, v| all.coat_color = v),
        (Setting::CoatWeight, |all, v| all.coat_weight = v.x),
        (Setting::FuzzColor, |all, v| all.fuzz_color = v),
        (Setting::FuzzWeight, |all, v| all.fuzz_weight = v.x),
        (Setting::TransmissionColor, |all, v| {
            all.transmission_color = v
        }),
        (Setting::TransmissionWeight, |all, v| {
            all.transmission_weight = v.x
        }),
        (Setting::TransmissionScatter, |all, v| {
            all.transmission_scatter = v
        }),
        (Setting::TransmissionDepth, |all, v| {
            all.transmission_depth = v.x
        }),
        (Setting::SubsurfaceColor, |all, v| all.subsurface_color = v),
        (Setting::SubsurfaceWeight, |all, v| {
            all.subsurface_weight = v.x
        }),
        (Setting::SubsurfaceRadiusScale, |all, v| {
            all.subsurface_radius_scale = v
        }),
        (Setting::SubsurfaceRadius, |all, v| {
            all.subsurface_radius = v.x
        }),
        (Setting::EmissionColor, |all, v| all.emission_color = v),
        (Setting::EmissionLuminance, |all, v| {
            all.emission_luminance = v.x
        }),
        (Setting::BaseDiffuseRoughness, |all, v| {
            all.base_diffuse_roughness = v.x
        }),
        (Setting::BaseMetalness, |all, v| all.base_metalness = v.x),
        (Setting::SpecularRoughness, |all, v| {
            all.specular_roughness = v.x
        }),
        (Setting::SpecularRoughnessAnisotropy, |all, v| {
            all.specular_roughness_anisotropy = v.x;
        }),
        (Setting::SpecularIor, |all, v| all.specular_ior = v.x),
        (Setting::CoatRoughness, |all, v| all.coat_roughness = v.x),
        (Setting::CoatRoughnessAnisotropy, |all, v| {
            all.coat_roughness_anisotropy = v.x
        }),
        (Setting::CoatIor, |all, v| all.coat_ior = v.x),
        (Setting::CoatDarkening, |all, v| all.coat_darkening = v.x),
        (Setting::FuzzRoughness, |all, v| all.fuzz_roughness = v.x),
        (Setting::SubsurfaceScatterAnisotropy, |all, v| {
            all.subsurface_scatter_anisotropy = v.x;
        }),
        (Setting::TransmissionScatterAnisotropy, |all, v| {
            all.transmission_scatter_anisotropy = v.x;
        }),
        (Setting::TransmissionDispersionScale, |all, v| {
            all.transmission_dispersion_scale = v.x;
        }),
        (Setting::TransmissionDispersionAbbeNumber, |all, v| {
            all.transmission_dispersion_abbe_number = v.x;
        }),
        (Setting::ThinFilmWeight, |all, v| all.thin_film_weight = v.x),
        (Setting::ThinFilmThickness, |all, v| {
            all.thin_film_thickness = v.x
        }),
        (Setting::ThinFilmIor, |all, v| all.thin_film_ior = v.x),
    ];
    let renderer = renderer(RaySearch::Software);
    let mesh = tiles(1);
    let mut scene = renderer.new_scene().unwrap();
    let value = vec3(0.25, 0.625, 0.375);
    let mut place_of = |setting| {
        let mut material = Material::default();
        let wire = material.network.add(Step::color(value));
        material.network.set(setting, wire);
        Place::new(add(&mut scene, &mesh, material), 0, Vec2::ZERO)
    };
    let mut places: Vec<Place> = settings.map(|(setting, _)| place_of(setting)).to_vec();
    places.extend([Setting::Normal, Setting::CoatNormal, Setting::Tangent].map(&mut place_of));
    places.extend(
        [
            Setting::HairAbsorption,
            Setting::HairTintR,
            Setting::HairTintTt,
            Setting::HairTintTrt,
            Setting::HairRoughnessR,
            Setting::HairRoughnessTt,
            Setting::HairRoughnessTrt,
            Setting::HairIor,
            Setting::HairCuticleAngle,
            Setting::ScatteringWeight,
            Setting::DiffuseReflection,
            Setting::DiffuseTransmission,
        ]
        .map(place_of),
    );
    let looks = looks(&renderer, &mut scene, DVec3::ZERO, &places);
    let (looks, [weight, reflected, transmitted]) = looks.split_last_chunk().unwrap();
    assert_eq!(weight.weight.x, value.x);
    assert_eq!(reflected.reflection.truncate(), value);
    assert_eq!(transmitted.transmission.truncate(), value);
    let (
        looks,
        [
            absorption,
            r,
            tt,
            trt,
            rough_r,
            rough_tt,
            rough_trt,
            ior,
            angle,
        ],
    ) = looks.split_last_chunk().unwrap();
    assert_eq!(absorption.absorption.truncate(), value);
    for (i, look) in [r, tt, trt].into_iter().enumerate() {
        assert_eq!(look.tints[i].truncate(), value);
    }
    for (i, look) in [rough_r, rough_tt, rough_trt].into_iter().enumerate() {
        assert_eq!(look.roughness[i], value.truncate());
    }
    assert_eq!(ior.ior, value.x);
    assert_eq!(angle.cuticle, value.x);
    let (settled, [normal, coat_normal, tangent]) = looks.split_last_chunk().unwrap();
    for ((setting, change), look) in settings.iter().zip(settled) {
        let mut right = OpenPbr::default();
        change(&mut right, value);
        assert_eq!(look.settings, right.numbers(), "{setting:?}");
    }
    let (up, there) = (Vec3::Y, value.normalize());
    let directions =
        |look: &Look| [look.normal, look.coat_normal, look.tangent].map(Vec4::truncate);
    for (look, right) in [
        (normal, [there, up, Vec3::ZERO]),
        (coat_normal, [up, there, Vec3::ZERO]),
        (tangent, [up, up, value]),
    ] {
        let near = |(ours, right): (Vec3, Vec3)| ours.abs_diff_eq(right, 1e-6);
        assert!(
            std::iter::zip(directions(look), right).all(near),
            "{look:?}"
        );
    }
}

/// Values with one, two and three numbers fill up to four, and a name that the shape does
/// not know gives the value for that.
#[test]
fn named_values_of_every_width() {
    let ones = [0.5, 0.25, 0.125];
    let twos = ones.map(|x| vec2(x, 2.0 * x));
    let threes = ones.map(|x| vec3(x, 2.0 * x, 3.0 * x));
    let fours = ones.map(|x| vec4(x, 2.0 * x, 3.0 * x, 4.0 * x));
    let named = [
        ("one", NamedValues::One(Values::Points(&ones))),
        ("two", NamedValues::Two(Values::Corners(&twos))),
        ("three", NamedValues::Three(Values::Points(&threes))),
        ("four", NamedValues::Four(Values::Corners(&fours))),
        ("all", NamedValues::Two(Values::Everywhere(vec2(7.0, 8.0)))),
    ];
    let (points, triangles) = tiles(1);
    let shape = Shape {
        points: &points,
        triangles: &triangles,
        normals: Some(Values::Everywhere(Vec3::Y)),
        named: &named,
    };
    let renderer = renderer(RaySearch::Software);
    let mut scene = renderer.new_scene().unwrap();
    let shape = scene.add_shape(&shape).unwrap();
    let mut places = Vec::new();
    for name in ["one", "two", "three", "four", "all", "nothing"] {
        let step = Step::Named {
            name: name.into(),
            otherwise: vec4(9.0, 8.0, 7.0, 6.0),
        };
        let object = Object {
            shape,
            material: scene
                .add_material(showing(|network| network.add(step)))
                .unwrap(),
            to_world: DAffine3::IDENTITY,
        };
        let object = scene.add_object(object).unwrap();
        places.push(Place::new(object, 0, vec2(0.25, 0.25)));
    }
    let x = 0.5 * 0.5 + 0.25 * 0.25 + 0.25 * 0.125;
    let right = [
        Vec4::splat(x),
        vec4(x, 2.0 * x, 0.0, 1.0),
        vec4(x, 2.0 * x, 3.0 * x, 1.0),
        vec4(x, 2.0 * x, 3.0 * x, 4.0 * x),
        vec4(7.0, 8.0, 0.0, 1.0),
        vec4(9.0, 8.0, 7.0, 6.0),
    ];
    let looks = looks(&renderer, &mut scene, DVec3::ZERO, &places);
    for (look, right) in looks.iter().zip(right) {
        assert!(
            look.base().abs_diff_eq(right, 1e-6),
            "{:?}, not {right}",
            look.base()
        );
    }
}
