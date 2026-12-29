//! Light below the skin of things.

use super::floor::{FloorPicture, Off, floor};
use super::lights::unseen;
use super::materials::{add, made_of};
use super::roles::seen_by;
use super::*;
use crate::scene::known::KnownDome;
use crate::{LightForm, OpenPbr, Rays};

/// Skin without any shine. `ways` says how far light of each color gets in it until it turns or is
/// lost, on average.
fn skin(color: Vec3, ways: Vec3) -> OpenPbr {
    OpenPbr {
        subsurface_weight: 1.0,
        subsurface_color: color,
        subsurface_radius: ways.max_element(),
        subsurface_radius_scale: ways / ways.max_element(),
        specular_weight: 0.0,
        ..Default::default()
    }
}

/// As many bounces as pictures usually have. Light turns the more often below the skin, the more
/// there are.
const USUAL: u32 = 16;

/// Two shapes that become one.
pub(super) fn both((mut points, mut triangles): Mesh, (others, more): Mesh, away: Vec3) -> Mesh {
    let first = points.len() as u32;
    points.extend(others.into_iter().map(|point| point + away));
    triangles.extend(more.into_iter().map(|corners| corners.map(|at| first + at)));
    (points, triangles)
}

/// Nobody can see white skin under an even sky, however deep light gets into it. All of it comes out
/// again somewhere.
#[test]
fn white_skin_vanishes() {
    let shot = Shot {
        eye: dvec3(0.0, 1.0, 7.0),
        target: DVec3::ZERO,
        half_width: 0.18,
        size: uvec2(48, 48),
    };
    let white = |ways| skin(Vec3::ONE, ways);
    let turning = |anisotropy| OpenPbr {
        subsurface_scatter_anisotropy: anisotropy,
        ..white(vec3(0.05, 0.02, 0.01))
    };
    let shiny = OpenPbr {
        specular_weight: 1.0,
        ..white(vec3(0.3, 0.2, 0.1))
    };
    let half = OpenPbr {
        subsurface_weight: 0.5,
        base_color: Vec3::ONE,
        ..white(vec3(0.3, 0.2, 0.1))
    };
    let cloud = OpenPbr {
        transmission_weight: 1.0,
        transmission_color: (-0.1 * vec3(1.0, 2.0, 0.5)).exp(),
        transmission_depth: 0.1,
        transmission_scatter: 0.1 * vec3(1.0, 2.0, 0.5),
        specular_weight: 0.0,
        ..Default::default()
    };
    let (points, mut triangles) = ball(32);
    triangles.truncate(triangles.len() * 3 / 4);
    let open = (points, triangles);
    let stuck = both(ball(32), ball(32), vec3(0.6, 0.0, 0.0));
    let round = DAffine3::IDENTITY;
    let mirrored = DAffine3::from_scale(dvec3(-1.0, 1.0, 1.0));
    let large = DAffine3::from_scale(DVec3::splat(1.2));
    type Things = Vec<(OpenPbr, Mesh, DAffine3)>;
    let scenes: [(&str, Things); 11] = [
        (
            "short",
            vec![(white(vec3(3e-3, 2e-3, 1e-3)), ball(32), round)],
        ),
        ("long", vec![(white(vec3(1.0, 0.5, 0.25)), ball(32), round)]),
        (
            "longer",
            vec![(white(vec3(20.0, 10.0, 5.0)), ball(32), round)],
        ),
        ("forward", vec![(turning(0.9), ball(32), round)]),
        ("back", vec![(turning(-0.6), ball(32), round)]),
        ("shiny", vec![(shiny, ball(32), round)]),
        ("half", vec![(half, ball(32), round)]),
        ("open", vec![(white(vec3(0.4, 0.2, 0.1)), open, round)]),
        ("stuck", vec![(white(vec3(0.4, 0.2, 0.1)), stuck, round)]),
        ("mirrored", vec![(shiny, ball(32), mirrored)]),
        (
            "in a cloud",
            vec![
                (white(vec3(0.3, 0.2, 0.1)), ball(32), round),
                (cloud, ball(32), large),
            ],
        ),
    ];
    for search in searches() {
        let mut renderer = renderer(search);
        for (name, things) in &scenes {
            let mut scene = renderer.new_scene().unwrap();
            // A sky with a picture is asked for its light like a lamp, and also met by chance.
            let sky = KnownDome::new(UVec2::ONE, |_, _| Vec3::ONE).light(&mut scene);
            scene.add_light(sky).unwrap();
            for (settings, mesh, to_world) in things {
                add(&mut scene, mesh, made_of(*settings), *to_world);
            }
            let mut picture = renderer.new_picture(shot.size, shot.camera()).unwrap();
            picture.set_bounces(64);
            renderer.finish(&mut scene, &mut picture, 256).unwrap();
            assert_eq!(picture.broken_samples(), 0, "{search:?}, {name}");
            let colors = picture.read_color().unwrap();
            let mean = colors.iter().sum::<Vec3>() / colors.len() as f32;
            assert!(
                mean.abs_diff_eq(Vec3::ONE, 0.004),
                "{search:?}, {name}: {mean}"
            );
        }
    }
}

/// The two domes add up to a uniform white sky. The brighter candidate on a
/// given path must not displace the other one's color or add extra energy.
#[test]
fn choosing_light_on_the_way_out_preserves_white() {
    let mut renderer = renderer(RaySearch::Software);
    let mut scene = renderer.new_scene().unwrap();
    let red = vec3(0.95, 0.2, 0.1);
    for color in [red, Vec3::ONE - red] {
        let dome = KnownDome::new(UVec2::ONE, |_, _| color).light(&mut scene);
        scene.add_light(dome).unwrap();
    }
    let white = skin(Vec3::ONE, vec3(0.02, 0.01, 0.005));
    add(&mut scene, &ball(32), made_of(white), DAffine3::IDENTITY);
    let shot = Shot {
        eye: 3.0 * DVec3::Z,
        target: DVec3::ZERO,
        half_width: 0.25,
        size: uvec2(64, 64),
    };
    let mut moving = renderer.new_picture(shot.size, shot.camera()).unwrap();
    moving.set_guides(crate::Guides::Moving).unwrap();
    moving.use_optical_guides(true);
    renderer.finish(&mut scene, &mut moving, 128).unwrap();
    assert_eq!(moving.broken_samples(), 0);
    let colors = moving.read_color().unwrap();
    let mean = colors.iter().sum::<Vec3>() / colors.len() as f32;
    // As in white_skin_vanishes, about half a million paths in the mean.
    assert!(mean.abs_diff_eq(Vec3::ONE, 0.004), "{mean}");
}

/// Where light hardly gets below, white skin looks like something matte, whatever is on top of it.
/// How dark other skin is depends on how light goes in.
#[test]
fn white_skin_with_short_ways_is_matte() {
    let bare = OpenPbr {
        base_color: vec3(0.1, 0.2, 0.8),
        specular_roughness: 0.4,
        ..skin(Vec3::ONE, Vec3::ONE)
    };
    let shiny = OpenPbr {
        specular_weight: 1.0,
        ..bare
    };
    let all = [
        bare,
        shiny,
        OpenPbr {
            subsurface_weight: 0.4,
            ..shiny
        },
        OpenPbr {
            coat_weight: 0.8,
            coat_color: vec3(0.9, 0.7, 0.8),
            coat_roughness: 0.3,
            ..shiny
        },
        OpenPbr {
            fuzz_weight: 0.7,
            fuzz_color: vec3(0.3, 0.9, 0.5),
            ..shiny
        },
        OpenPbr {
            base_metalness: 0.4,
            ..shiny
        },
        OpenPbr {
            transmission_weight: 0.5,
            ..shiny
        },
        OpenPbr {
            coat_weight: 0.5,
            fuzz_weight: 0.5,
            specular_ior: 1.8,
            specular_roughness: 0.7,
            ..shiny
        },
    ];
    let shot = Shot {
        eye: dvec3(0.0, 9.0, 16.0),
        target: dvec3(0.0, 0.5, 0.0),
        half_width: 0.34,
        size: uvec2(192, 96),
    };
    let lamp = LightForm::Ball {
        center: dvec3(-6.0, 8.0, 5.0),
        radius: 1.0,
    };
    let place = |at: usize| {
        let (x, z) = ((at % 4) as f64, (at / 4) as f64);
        DAffine3::from_translation(dvec3(2.6 * x - 3.9, 1.0, 3.5 * z - 2.0))
    };
    let mut renderer = renderer(RaySearch::Software);
    let mut draw = |way: f32, bounces, samples| {
        let mut scene = renderer.new_scene().unwrap();
        scene.set_sky(Sky::even(vec3(0.3, 0.4, 0.5))).unwrap();
        scene.add_light(unseen(lamp, Vec3::splat(30.0))).unwrap();
        add(
            &mut scene,
            &floor(),
            Material::matte(Vec3::splat(0.3)),
            DAffine3::IDENTITY,
        );
        let (points, triangles) = ball(48);
        // Those of a ball, although it has edges.
        let normals = Some(Values::Points(&points));
        let shape = Shape {
            points: &points,
            triangles: &triangles,
            normals,
            named: &[],
        };
        let shape = scene.add_shape(&shape).unwrap();
        let mut balls = Vec::new();
        for (at, settings) in all.into_iter().enumerate() {
            let settings = OpenPbr {
                subsurface_radius: way,
                subsurface_radius_scale: vec3(1.0, 0.5, 0.25),
                ..settings
            };
            let material = scene.add_material(made_of(settings)).unwrap();
            let object = Object {
                shape,
                material,
                to_world: place(at),
            };
            balls.push(scene.add_object(object).unwrap());
        }
        let (colors, seen) = shot.draw(&mut renderer, &mut scene, bounces, samples);
        let mean = |ball| {
            let on_ball = seen
                .iter()
                .zip(&colors)
                .filter(|(hit, _)| hit.seen == Some(Seen::Object(ball)));
            let (count, sum) = on_ball.fold((0.0, Vec3::ZERO), |(count, sum), (_, color)| {
                (count + 1.0, sum + *color)
            });
            sum / count
        };
        balls.into_iter().map(mean).collect::<Vec<Vec3>>()
    };
    for bounces in [0, 3] {
        // Light does not get into skin at all if its ways have no length, or if that is so short that
        // numbers cannot tell.
        let matte = draw(0.0, bounces, 512);
        for (at, (ours, right)) in draw(1e-9, bounces, 512).iter().zip(&matte).enumerate() {
            assert!(
                ours.abs_diff_eq(*right, 1e-4),
                "{bounces} bounces, {at}: {ours}, not {right}"
            );
        }
        let short = draw(5e-4, bounces, 2048);
        for (at, (ours, right)) in short.into_iter().zip(matte).enumerate() {
            assert!(
                (ours / right).abs_diff_eq(Vec3::ONE, 0.005),
                "{bounces} bounces, {at}: {ours}, not {right}"
            );
        }
    }
}

/// Numbers by chance. After Steele, Lea and Flood, "Fast Splittable Pseudorandom Number Generators"
/// (2014).
struct Dice(u64);

impl Dice {
    fn toss(&mut self) -> f64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let bits = (self.0 ^ self.0 >> 30).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        let bits = (bits ^ bits >> 27).wrapping_mul(0x94d0_49bb_1331_11eb);
        ((bits ^ bits >> 31) >> 11) as f64 / (1_u64 << 53) as f64
    }

    /// The height of a direction, if all of them are as likely.
    fn turn(&mut self) -> f64 {
        2.0 * self.toss() - 1.0
    }

    /// How many ways light goes until it turns.
    fn way(&mut self) -> f64 {
        -(1.0 - self.toss()).ln()
    }
}

/// Which part of the light is lost at every turn below skin of this color.
fn lost_below(color: f32) -> f64 {
    let color = f64::from(color);
    let root = 9.59217 + 41.6808 * color + 17.7126 * color * color;
    (4.09712 + 4.20863 * color - root.sqrt()).powi(2)
}

/// How light goes on that a surface with an index bends. Both are cosines.
fn bent(cosine: f64, index: f64) -> f64 {
    (1.0 - (1.0 - cosine * cosine) / (index * index)).sqrt()
}

/// Which part of it a smooth surface lets in, after Fresnel.
fn let_in(cosine: f64, index: f64) -> f64 {
    let inside = bent(cosine, index);
    let one = (cosine - index * inside) / (cosine + index * inside);
    let other = (index * cosine - inside) / (index * cosine + inside);
    1.0 - (one * one + other * other) / 2.0
}

/// How much more of the light that comes out of something goes straight up, compared with all other
/// directions, because a smooth surface lets out as much as it lets in.
fn let_straight_out(index: f64) -> f64 {
    const STEPS: u32 = 1000;
    let cosines = (0..STEPS).map(|i| (f64::from(i) + 0.5) / f64::from(STEPS));
    let all = cosines.map(|cosine| 2.0 * cosine * let_in(cosine, index));
    let_in(1.0, index) * f64::from(STEPS) / all.sum::<f64>()
}

/// How light gets out of a flat thick block after it has gone straight down into it, found by walks
/// that know no tricks.
struct Walks {
    /// Which part of the light is lost where it would turn.
    lost: f64,
    /// How far away it comes out along one side, in ways, and which part of it. Sorted.
    ends: Vec<(f64, f64)>,
}

impl Walks {
    fn below(color: f32) -> Self {
        let lost = lost_below(color);
        let mut dice = Dice(5);
        let mut ends = Vec::new();
        for _ in 0..200_000 {
            let (mut place, mut carries) = (DVec3::ZERO, 1.0);
            let mut height = -1.0_f64;
            // What is left after so many turns would not show.
            for _ in 0..20_000 {
                let (sine, cosine) = (std::f64::consts::TAU * dice.toss()).sin_cos();
                let across = (1.0 - height * height).sqrt();
                let direction = dvec3(across * cosine, height, across * sine);
                let next = place + dice.way() * direction;
                if next.y > 0.0 {
                    let end = place - place.y / height * direction;
                    ends.extend([(end.x, carries), (end.z, carries)]);
                    break;
                }
                place = next;
                carries *= 1.0 - lost;
                height = dice.turn();
            }
        }
        ends.sort_by(|a, b| a.0.total_cmp(&b.0));
        let all = 400_000.0;
        let mut sum = 0.0;
        for (_, part) in &mut ends {
            sum += *part / all;
            *part = sum;
        }
        Self { lost, ends }
    }

    /// How much of it comes out at least so far to one side.
    fn beyond(&self, way: f64) -> f64 {
        let at = self.ends.partition_point(|(end, _)| *end < -way);
        if at == 0 { 0.0 } else { self.ends[at - 1].1 }
    }
}

/// At the edge of a shadow, light gets below the skin into it, for every color as far as it should.
#[test]
fn light_gets_below_the_skin_into_a_shadow() {
    // From far above, so that light goes straight down.
    let shot = Shot {
        eye: dvec3(0.0, 40.0, 0.0),
        target: dvec3(0.0, 0.0, -1e-3),
        half_width: 0.025,
        size: uvec2(96, 64),
    };
    let sun = LightForm::Sun {
        direction: Vec3::NEG_Y,
        angle: 1e-3,
    };
    let bright = (vec3(0.9, 0.5, 0.2), vec3(0.3, 0.2, 0.1));
    // Small angles matter the most where much of the light is lost.
    let dark = (vec3(0.3, 0.5, 0.2), vec3(0.2, 0.1, 0.3));
    for search in searches() {
        let mut renderer = renderer(search);
        // With a single bounce, some light may not turn often enough to get out by itself.
        for ((color, ways), anisotropy, bounces, total) in [
            (bright, 0.0, USUAL, 0.006),
            (bright, 0.0, 1, 0.01),
            (dark, 0.7, USUAL, 0.006),
        ] {
            let walks = color.to_array().map(Walks::below);
            let mut scene = renderer.new_scene().unwrap();
            // As bright as a white sky.
            let brightness = (0.5e-3_f32).sin().powi(-2);
            scene
                .add_light(unseen(sun, Vec3::splat(brightness)))
                .unwrap();
            // Light that turns by small angles gets further, but not before it is lost.
            let settings = OpenPbr {
                subsurface_scatter_anisotropy: anisotropy,
                ..skin(color, (1.0 - anisotropy) * ways)
            };
            let right = |place: DVec3| {
                // It is dark where x is positive.
                Vec3::from_array(std::array::from_fn(|i| {
                    let way = 1.0 - f64::from(anisotropy) * walks[i].lost;
                    walks[i].beyond(place.x / (way * f64::from(ways[i]))) as f32
                }))
            };
            // Some light gets as far as 20 ways, even in red.
            let block = DAffine3::from_translation(dvec3(0.0, -20.0, 0.0))
                * DAffine3::from_scale(dvec3(80.0, 40.0, 80.0));
            add(&mut scene, &cube(), made_of(settings), block);
            let shade = DAffine3::from_translation(dvec3(20.0, 3.0, 0.0))
                * DAffine3::from_scale(dvec3(40.0, 0.01, 80.0));
            let shade = add(&mut scene, &cube(), Material::matte(Vec3::ZERO), shade);
            // It is between the camera and the skin.
            scene.set_role(shade, seen_by(!Rays::CAMERA)).unwrap();
            let (colors, _) = shot.draw(&mut renderer, &mut scene, bounces, 1024);
            let off = FloorPicture::new(&shot, right).compare(&colors);
            let limits = Off {
                total,
                typical: 0.04,
                worst: 0.15,
            };
            assert!(
                off.within(&limits),
                "{search:?}, {color}, {anisotropy}, {bounces}: {off:?}"
            );
        }
    }
}

/// A block that is put together from parts that stick in each other looks like a block. And light
/// below the skin does not notice other things in there.
#[test]
fn parts_of_skin_become_one() {
    let shot = Shot {
        eye: dvec3(0.0, 3.0, 5.0),
        target: DVec3::ZERO,
        half_width: 0.2,
        size: uvec2(48, 32),
    };
    let settings = skin(vec3(0.9, 0.7, 0.5), vec3(0.6, 0.4, 0.2));
    let block = DAffine3::from_scale(dvec3(1.6, 0.8, 0.8));
    // The same block, with walls inside of it that are its own. They must not share a place.
    let part = |middle: f32, wide: f32, high: f32| {
        let (points, triangles) = cube();
        let size = vec3(wide, high, high);
        let points = points.into_iter();
        let points = points.map(|point| middle * Vec3::X + size * point);
        (points.collect(), triangles)
    };
    let parts = both(part(-0.15, 0.7, 1.0), part(0.15, 0.7, 0.999), Vec3::ZERO);
    let parts = both(parts, part(0.0, 0.3, 0.998), Vec3::ZERO);
    let stone = DAffine3::from_scale(dvec3(0.7, 0.5, 0.5));
    let mut renderer = renderer(RaySearch::Software);
    let mut draw = |mesh: &Mesh, has_stone: bool| {
        let mut scene = renderer.new_scene().unwrap();
        scene.set_sky(Sky::even(Vec3::ONE)).unwrap();
        add(&mut scene, mesh, made_of(settings), block);
        if has_stone {
            add(&mut scene, &cube(), Material::matte(Vec3::ZERO), stone);
        }
        let (colors, seen) = shot.draw(&mut renderer, &mut scene, USUAL, 1024);
        let on_block = seen
            .iter()
            .zip(&colors)
            .filter(|(hit, _)| hit.seen.is_some());
        let (count, sum) = on_block.fold((0.0, Vec3::ZERO), |(count, sum), (_, color)| {
            (count + 1.0, sum + *color)
        });
        sum / count
    };
    let right = draw(&cube(), false);
    // It is lighter than a thick block, because light gets through.
    assert!(right.cmpgt(vec3(0.92, 0.75, 0.52)).all(), "{right}");
    for (what, ours) in [
        ("parts", draw(&parts, false)),
        ("a stone", draw(&cube(), true)),
    ] {
        assert!(ours.abs_diff_eq(right, 0.004), "{what}: {ours}, {right}");
    }
}

/// How much light gets through a white plate, found by walks that know no tricks. Its thickness is
/// counted in ways, and `goes_in` says how steeply light goes in.
fn through_plate(thickness: f64, goes_in: impl Fn(&mut Dice) -> f64) -> f64 {
    const ALL: usize = 200_000;
    let mut dice = Dice(7);
    let gets_through = |_: &usize| {
        let mut cosine = goes_in(&mut dice);
        let mut depth = 0.0;
        loop {
            depth += dice.way() * cosine;
            if !(0.0..thickness).contains(&depth) {
                return depth > 0.0;
            }
            cosine = dice.turn();
        }
    };
    (0..ALL).filter(gets_through).count() as f64 / ALL as f64
}

/// Tables for heat between two black walls say how much light gets through if it goes in like from
/// something matte: Heaslet and Warming, "Radiative transport and wall temperature slip in an
/// absorbing planar medium" (1965).
#[test]
fn walks_through_plates_are_right() {
    let known = [
        (0.1, 0.9157),
        (0.5, 0.7040),
        (1.0, 0.5532),
        (2.0, 0.3900),
        (3.0, 0.3016),
        (5.0, 0.2077),
    ];
    for (thickness, right) in known {
        let through = through_plate(thickness, |dice| dice.toss().sqrt());
        assert!(
            (through - right).abs() < 0.003,
            "{thickness}: {through}, not {right}"
        );
    }
}

/// How steeply the cameras of the tests below look at something flat, as a cosine.
const LOOK: f64 = 0.8;

fn look_at_flat(from_above: bool) -> Shot {
    let height = if from_above { 4.0 } else { -4.0 };
    Shot {
        eye: dvec3(0.0, height, 3.0),
        target: DVec3::ZERO,
        half_width: 0.03,
        size: uvec2(48, 48),
    }
}

/// How bright a plate of skin looks from above and from below. A sun is above it, as bright as a
/// white sky.
fn plate_in_the_sun(renderer: &mut Renderer, settings: OpenPbr, bounces: u32) -> [Vec3; 2] {
    let mut scene = renderer.new_scene().unwrap();
    let sun = LightForm::Sun {
        direction: Vec3::NEG_Y,
        angle: 0.5,
    };
    let brightness = (0.25_f32).sin().powi(-2);
    let sun = unseen(sun, Vec3::splat(brightness));
    scene.add_light(sun).unwrap();
    let plate = DAffine3::from_scale(dvec3(60.0, 0.2, 60.0));
    add(&mut scene, &cube(), made_of(settings), plate);
    [true, false].map(|from_above| {
        let shot = look_at_flat(from_above);
        let (colors, _) = shot.draw(renderer, &mut scene, bounces, 256);
        colors.iter().sum::<Vec3>() / colors.len() as f32
    })
}

/// Skin below a surface that bends light. An index of 1 does not.
fn skin_below(index: f64, roughness: f32, color: Vec3, ways: Vec3) -> OpenPbr {
    OpenPbr {
        specular_weight: if index == 1.0 { 0.0 } else { 1.0 },
        specular_ior: index as f32,
        specular_roughness: roughness,
        ..skin(color, ways)
    }
}

/// What does not get through a white plate comes back. Where many turns are left out, that must not
/// change.
#[test]
fn light_gets_through_a_plate() {
    let thick = [
        vec3(0.1, 0.5, 1.0),
        vec3(2.0, 3.0, 5.0),
        vec3(10.0, 20.0, 40.0),
    ];
    for search in searches() {
        let mut renderer = renderer(search);
        for thickness in thick {
            for index in [1.0, 1.5] {
                let goes_in = bent(LOOK, index);
                let all = let_in(LOOK, index) * let_straight_out(index);
                let through = thickness.to_array().map(|thickness| {
                    let through = through_plate(f64::from(thickness), |_| goes_in);
                    (all * through) as f32
                });
                let through = Vec3::from_array(through);
                let back = Vec3::splat(all as f32) - through;
                let settings = skin_below(index, 0.0, Vec3::ONE, 0.2 / thickness);
                for bounces in [1, USUAL] {
                    let ours = plate_in_the_sun(&mut renderer, settings, bounces);
                    let is_right = |i: usize, right| ours[i].abs_diff_eq(right, 0.005);
                    assert!(
                        is_right(0, back) && is_right(1, through),
                        "{search:?}, {thickness} thick, index {index}, {bounces} bounces: \
                         {ours:?}, not {back} and {through}"
                    );
                }
            }
        }
    }
}

/// Light gets through black skin, too, where that is thin. It never turns in there, so what is left
/// of it says exactly how it has gone in.
#[test]
fn light_gets_through_black_skin() {
    // Counted in ways.
    let thickness = vec3(0.2, 0.5, 1.5);
    let left = |cosine: f64| {
        let left = |thickness: f32| (-f64::from(thickness) / cosine).exp();
        DVec3::from_array(thickness.to_array().map(left))
    };
    let mut renderer = renderer(RaySearch::Software);
    let mut draw = |index, roughness, color| {
        let settings = skin_below(index, roughness, color, 0.2 / thickness);
        plate_in_the_sun(&mut renderer, settings, USUAL)[1]
    };
    for (index, color) in [
        (1.0, Vec3::ZERO),
        (1.0, Vec3::splat(1e-6)),
        (1.5, Vec3::ZERO),
        (2.4, Vec3::ZERO),
    ] {
        let through = draw(index, 0.0, color);
        let all = let_in(LOOK, index) * let_straight_out(index);
        let right = all * left(bent(LOOK, index));
        assert!(
            through.abs_diff_eq(right.as_vec3(), 0.004),
            "{index}, {color}: {through}, not {right}"
        );
    }

    // Rough surfaces are made of small smooth ones. Of the light in a direction, each takes as much
    // as it is seen from there. As in Cycles, light goes straight on where it would bend the other
    // way.
    for (index, roughness) in [(1.5_f64, 0.5_f32), (1.5, 1.0), (0.8, 0.0)] {
        let alpha = f64::from(roughness).powi(2);
        let to_viewer = dvec3((1.0 - LOOK * LOOK).sqrt(), LOOK, 0.0);
        let mut dice = Dice(11);
        let (mut sum, mut all) = (DVec3::ZERO, 0.0);
        for _ in 0..200_000 {
            let u = dice.toss();
            let height = ((1.0 - u) / (1.0 + (alpha * alpha - 1.0) * u)).sqrt();
            let (sine, cosine) = (std::f64::consts::TAU * dice.toss()).sin_cos();
            let across = (1.0 - height * height).sqrt();
            let facet = dvec3(across * cosine, height, across * sine);
            let seen = to_viewer.dot(facet).max(0.0) / height;
            let inwards = (-to_viewer).refract(facet, 1.0 / index.max(1.0));
            if seen > 0.0 && inwards.y < 0.0 {
                sum += seen * left(-inwards.y);
                all += seen;
            }
        }
        // How much gets in is only known for smooth surfaces that bend it this way.
        let (right, through) = (sum / all, draw(index, roughness, Vec3::ZERO));
        let (right, ours) = (right / right.x, through / through.x);
        assert!(
            ours.abs_diff_eq(right.as_vec3(), 0.004),
            "index {index}, {roughness} rough: {ours}, not {right}"
        );
    }
}

/// Light that comes out of the skin asks for more light with the same rays as matte things do, and
/// goes past what those do not see. On its way below, it stays in the skin even if they do not see
/// that.
#[test]
fn light_out_of_the_skin_is_like_light_on_matte_things() {
    let shot = Shot {
        eye: 6.0 * DVec3::Z,
        target: DVec3::ZERO,
        half_width: 0.1,
        size: uvec2(32, 32),
    };
    // Above everything that the camera sees.
    let plate =
        DAffine3::from_translation(1.5 * DVec3::Y) * DAffine3::from_scale(dvec3(3.0, 0.1, 3.0));
    let black = OpenPbr {
        base_weight: 0.0,
        specular_weight: 0.0,
        ..Default::default()
    };
    let matte = Rays::MATTE | Rays::SHADOW;
    for search in searches() {
        let mut renderer = renderer(search);
        // Who sees the plate, if there is one, and who sees the skin.
        let mut draw = |plate_for: Option<Rays>, skin_for: Rays| {
            let mut scene = renderer.new_scene().unwrap();
            scene.set_sky(Sky::even(Vec3::ONE)).unwrap();
            let settings = skin(Vec3::ONE, vec3(0.3, 0.2, 0.1));
            let id = add(&mut scene, &ball(32), made_of(settings), DAffine3::IDENTITY);
            scene.set_role(id, seen_by(skin_for)).unwrap();
            if let Some(rays) = plate_for {
                let id = add(&mut scene, &cube(), made_of(black), plate);
                scene.set_role(id, seen_by(rays)).unwrap();
            }
            let (colors, _) = shot.draw(&mut renderer, &mut scene, USUAL, 256);
            let mean = colors.iter().sum::<Vec3>() / colors.len() as f32;
            (mean, colors)
        };
        // White skin under a white sky cannot be seen, and a black plate takes light away.
        let (mean, white) = draw(None, Rays::all());
        assert!(mean.abs_diff_eq(Vec3::ONE, 0.005), "{search:?}: {mean}");
        let (mean, dark) = draw(Some(Rays::all()), Rays::all());
        assert!(mean.max_element() < 0.95, "{search:?}: {mean}");
        assert!(draw(Some(matte), Rays::all()).1 == dark, "{search:?}");
        assert!(draw(Some(!matte), Rays::all()).1 == white, "{search:?}");
        assert!(draw(None, !matte).1 == white, "{search:?}");
        assert!(draw(None, Rays::CAMERA).1 == white, "{search:?}");
    }
}

/// A thick block that loses a part of the light at every turn. What comes out of it is known:
/// Chandrasekhar, "Radiative Transfer" (1950).
struct ThickBlock {
    lost: f64,
    /// His function H at so many cosines between 0 and 1.
    known: Vec<f64>,
}

impl ThickBlock {
    fn new(color: f32) -> Self {
        let mut block = Self {
            lost: lost_below(color),
            known: vec![1.0; 100],
        };
        for _ in 0..400 {
            block.known = block.cosines().map(|cosine| block.h(cosine)).collect();
        }
        block
    }

    fn cosines(&self) -> impl Iterator<Item = f64> {
        let steps = self.known.len();
        (0..steps).map(move |at| (at as f64 + 0.5) / steps as f64)
    }

    fn h(&self, cosine: f64) -> f64 {
        let known = self.cosines().zip(&self.known);
        let sum = known.map(|(other, h)| other * h / (cosine + other));
        let mean = sum.sum::<f64>() / self.known.len() as f64;
        1.0 / (self.lost.sqrt() + (1.0 - self.lost) / 2.0 * mean)
    }

    /// Which part of the light comes out again, if it goes in with this cosine.
    fn comes_out(&self, cosine: f64) -> f64 {
        1.0 - self.lost.sqrt() * self.h(cosine)
    }
}

/// Under an even sky, a thick block without a surface has the color that its skin should have.
#[test]
fn thick_blocks_are_right() {
    for color in [0.02, 0.1, 0.35, 0.5, 0.8, 0.95] {
        let block = ThickBlock::new(color);
        let seen = |cosine| 2.0 * cosine * block.comes_out(cosine);
        let all = block.cosines().map(seen).sum::<f64>() / block.known.len() as f64;
        assert!((all as f32 - color).abs() < 0.0025, "{color}: {all}");
    }
}

/// Also where light turns by small angles only, or goes back most of the time.
#[test]
fn thick_blocks_have_the_right_color() {
    for search in searches() {
        let mut renderer = renderer(search);
        for (color, ways, anisotropy, index) in [
            (vec3(0.8, 0.5, 0.35), vec3(0.4, 0.2, 0.1), 0.0, 1.0),
            (vec3(0.8, 0.5, 0.35), vec3(0.4, 0.2, 0.1), 0.0, 1.5),
            (vec3(0.95, 0.1, 0.02), vec3(0.1, 0.4, 0.01), 0.0, 1.5),
            (vec3(0.95, 0.9, 0.7), vec3(0.03, 0.03, 0.03), 0.9, 1.0),
            (vec3(0.6, 0.0, 0.3), vec3(0.2, 0.2, 0.2), -0.5, 2.0),
        ] {
            let mut scene = renderer.new_scene().unwrap();
            scene.set_sky(Sky::even(Vec3::ONE)).unwrap();
            let settings = OpenPbr {
                subsurface_scatter_anisotropy: anisotropy,
                ..skin_below(index, 0.0, color, ways)
            };
            let block = DAffine3::from_translation(dvec3(0.0, -50.0, 0.0))
                * DAffine3::from_scale(dvec3(100.0, 100.0, 100.0));
            add(&mut scene, &cube(), made_of(settings), block);
            let right = color.to_array().map(|color| {
                let below = ThickBlock::new(color).comes_out(bent(LOOK, index));
                let let_in = let_in(LOOK, index);
                // The surface mirrors the white sky.
                (1.0 - let_in + let_in * below) as f32
            });
            let right = Vec3::from_array(right);
            for bounces in [1, USUAL] {
                let shot = look_at_flat(true);
                let (colors, _) = shot.draw(&mut renderer, &mut scene, bounces, 256);
                let mean = colors.iter().sum::<Vec3>() / colors.len() as f32;
                assert!(
                    mean.abs_diff_eq(right, 0.004),
                    "{search:?}, {color}, {anisotropy}, index {index}: {mean}, not {right}"
                );
            }
        }
    }
}
