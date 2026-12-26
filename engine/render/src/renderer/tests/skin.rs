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

/// Where light hardly gets below, skin looks like something matte in the same color, whatever is on
/// top of it.
#[test]
fn skin_with_short_ways_is_matte() {
    let color = vec3(0.9, 0.5, 0.2);
    let bare = OpenPbr {
        base_color: vec3(0.1, 0.2, 0.8),
        specular_roughness: 0.4,
        ..skin(color, Vec3::ONE)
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
        // The formula that turns the color of skin into what light meets below is off by so much.
        let most = 0.005 + 0.0021 / color;
        for (at, (ours, right)) in short.into_iter().zip(matte).enumerate() {
            let off = ours / right - 1.0;
            assert!(
                off.abs().cmplt(most).all(),
                "{bounces} bounces, {at}: {ours}, not {right}"
            );
        }
    }
}

/// How light gets out of a flat thick block after it has gone in, found by walks that know no
/// tricks.
struct Walks {
    /// Which part of the light is lost where it would turn.
    lost: f64,
    /// How far away it comes out along one side, in ways, and which part of it. Sorted.
    ends: Vec<(f64, f64)>,
}

impl Walks {
    fn below(color: f32) -> Self {
        let color = f64::from(color);
        let root = 9.59217 + 41.6808 * color + 17.7126 * color * color;
        let lost = (4.09712 + 4.20863 * color - root.sqrt()).powi(2);
        let mut state = 5_u64;
        // Steele, Lea and Flood, "Fast Splittable Pseudorandom Number Generators" (2014).
        let mut toss = || {
            state = state.wrapping_add(0x9e37_79b9_7f4a_7c15);
            let bits = (state ^ state >> 30).wrapping_mul(0xbf58_476d_1ce4_e5b9);
            let bits = (bits ^ bits >> 27).wrapping_mul(0x94d0_49bb_1331_11eb);
            ((bits ^ bits >> 31) >> 11) as f64 / (1_u64 << 53) as f64
        };
        let mut ends = Vec::new();
        for _ in 0..200_000 {
            let (mut place, mut carries) = (DVec3::ZERO, 1.0);
            // Down is where most of it goes at first, like from something matte.
            let mut height = -toss().sqrt();
            // What is left after so many turns would not show.
            for _ in 0..20_000 {
                let (sine, cosine) = (std::f64::consts::TAU * toss()).sin_cos();
                let across = (1.0 - height * height).sqrt();
                let direction = dvec3(across * cosine, height, across * sine);
                let next = place - (1.0 - toss()).ln() * direction;
                if next.y > 0.0 {
                    let end = place - place.y / height * direction;
                    ends.extend([(end.x, carries), (end.z, carries)]);
                    break;
                }
                place = next;
                carries *= 1.0 - lost;
                height = 2.0 * toss() - 1.0;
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
    let shot = Shot {
        eye: dvec3(0.0, 2.0, 0.0),
        target: dvec3(0.0, 0.0, -1e-3),
        half_width: 0.5,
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
            add(&mut scene, &cube(), Material::matte(Vec3::ZERO), shade);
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

/// How much light gets through white plates is known from tables for heat between two black walls:
/// Heaslet and Warming, "Radiative transport and wall temperature slip in an absorbing planar
/// medium" (1965). The rest comes back. Where many turns are left out, that must not change.
#[test]
fn light_gets_through_a_plate() {
    // Their thickness, counted in ways. For the last two it is 4 / 3 of a way in so many of them,
    // and Hopf's constant twice.
    let thick = |thickness: f32| 4.0 / 3.0 / (thickness + 2.0 * 0.71045);
    let known = [
        (vec3(0.1, 0.5, 1.0), vec3(0.9157, 0.7040, 0.5532)),
        (vec3(2.0, 3.0, 5.0), vec3(0.3900, 0.3016, 0.2077)),
        (vec3(10.0, 20.0, 40.0), vec3(10.0, 20.0, 40.0).map(thick)),
    ];
    let above = Shot {
        eye: dvec3(0.0, 5.0, 3.0),
        target: DVec3::ZERO,
        half_width: 0.05,
        size: uvec2(48, 48),
    };
    let below = Shot {
        eye: dvec3(0.0, -5.0, 3.0),
        ..above
    };
    let sun = LightForm::Sun {
        direction: Vec3::NEG_Y,
        angle: 0.5,
    };
    let brightness = (0.25_f32).sin().powi(-2);
    for search in searches() {
        let mut renderer = renderer(search);
        for (thickness, through) in known {
            let mut scene = renderer.new_scene().unwrap();
            scene
                .add_light(unseen(sun, Vec3::splat(brightness)))
                .unwrap();
            let settings = skin(Vec3::ONE, 0.2 / thickness);
            let plate = DAffine3::from_scale(dvec3(60.0, 0.2, 60.0));
            add(&mut scene, &cube(), made_of(settings), plate);
            for bounces in [1, USUAL] {
                for (shot, right) in [(&above, 1.0 - through), (&below, through)] {
                    let (colors, _) = shot.draw(&mut renderer, &mut scene, bounces, 256);
                    let mean = colors.iter().sum::<Vec3>() / colors.len() as f32;
                    assert!(
                        mean.abs_diff_eq(right, 0.005),
                        "{search:?}, {thickness} thick, {bounces} bounces: {mean}, not {right}"
                    );
                }
            }
        }
    }
}

/// Light gets through black skin, too, where that is thin. It never turns in there, so what is left
/// of it is known.
#[test]
fn light_gets_through_black_skin() {
    // Counted in ways.
    let thickness = vec3(0.2, 0.5, 1.5);
    // Light goes in like it leaves something matte.
    let through = thickness.to_array().map(|thickness| {
        const STEPS: u32 = 10_000;
        let cosines = (0..STEPS).map(|i| (f64::from(i) + 0.5) / f64::from(STEPS));
        let left = cosines.map(|cosine| 2.0 * cosine * (-f64::from(thickness) / cosine).exp());
        (left.sum::<f64>() / f64::from(STEPS)) as f32
    });
    let below = Shot {
        eye: dvec3(0.0, -5.0, 3.0),
        target: DVec3::ZERO,
        half_width: 0.05,
        size: uvec2(48, 48),
    };
    let sun = LightForm::Sun {
        direction: Vec3::NEG_Y,
        angle: 0.5,
    };
    let brightness = (0.25_f32).sin().powi(-2);
    let mut renderer = renderer(RaySearch::Software);
    for color in [Vec3::ZERO, Vec3::splat(1e-6)] {
        let mut scene = renderer.new_scene().unwrap();
        scene
            .add_light(unseen(sun, Vec3::splat(brightness)))
            .unwrap();
        let settings = skin(color, 0.2 / thickness);
        let plate = DAffine3::from_scale(dvec3(60.0, 0.2, 60.0));
        add(&mut scene, &cube(), made_of(settings), plate);
        let (colors, _) = below.draw(&mut renderer, &mut scene, USUAL, 256);
        let mean = colors.iter().sum::<Vec3>() / colors.len() as f32;
        let is_right = mean.abs_diff_eq(Vec3::from_array(through), 0.005);
        assert!(is_right, "{color}: {mean}, not {through:?}");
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
            let (colors, _) = shot.draw(&mut renderer, &mut scene, USUAL, 64);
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

/// A thick block has the color that its skin should have, also where light turns by small angles
/// only, or goes back most of the time.
#[test]
fn thick_blocks_have_the_right_color() {
    let shot = Shot {
        eye: dvec3(0.0, 5.0, 3.0),
        target: DVec3::ZERO,
        half_width: 0.05,
        size: uvec2(48, 48),
    };
    for search in searches() {
        let mut renderer = renderer(search);
        for (color, ways, anisotropy) in [
            (vec3(0.8, 0.5, 0.35), vec3(0.4, 0.2, 0.1), 0.0),
            (vec3(0.95, 0.1, 0.02), vec3(0.1, 0.4, 0.01), 0.0),
            (vec3(0.95, 0.9, 0.7), vec3(0.03, 0.03, 0.03), 0.9),
            (vec3(0.6, 0.0, 0.3), vec3(0.2, 0.2, 0.2), -0.5),
        ] {
            let mut scene = renderer.new_scene().unwrap();
            scene.set_sky(Sky::even(Vec3::ONE)).unwrap();
            let settings = OpenPbr {
                subsurface_scatter_anisotropy: anisotropy,
                ..skin(color, ways)
            };
            let block = DAffine3::from_translation(dvec3(0.0, -50.0, 0.0))
                * DAffine3::from_scale(dvec3(100.0, 100.0, 100.0));
            add(&mut scene, &cube(), made_of(settings), block);
            for bounces in [1, USUAL] {
                let (colors, _) = shot.draw(&mut renderer, &mut scene, bounces, 256);
                let mean = colors.iter().sum::<Vec3>() / colors.len() as f32;
                assert!(
                    mean.abs_diff_eq(color, 0.004),
                    "{search:?}, {anisotropy}: {mean}, not {color}"
                );
            }
        }
    }
}
