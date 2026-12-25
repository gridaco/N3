//! Light that turns inside of things: in cloudy glass, in milk, in fog.

use super::floor::{FloorPicture, Off};
use super::inside::{Block, towards_a_ball};
use super::lights::{Way, renderer_that_finds, unseen};
use super::materials::{add, made_of};
use super::roles::seen_by;
use super::*;
use crate::gpu::testing::{LONELY_WORK_SHADER, ask};
use crate::trace::RAY_SHADER;
use crate::{LightForm, OpenPbr, Rays};

/// How likely light turns by an angle with this cosine, per solid angle.
fn turning(anisotropy: f32, cosine: f32) -> f32 {
    let g = anisotropy;
    (1.0 - g * g) / (4.0 * PI * (1.0 + g * g - 2.0 * g * cosine).powf(1.5))
}

const QUESTION: &str = "
struct Question {
    anisotropy: f32,
    seed: u32,
}
struct Answer {
    // The mean cosine of the angles that chance chooses, and all chances together.
    cosine: f32,
    all: f32,
    // How many fall into each eighth of the cosines, and how many should.
    chosen: array<f32, 8>,
    likely: array<f32, 8>,
}

const COUNT = 16384u;

fn answer(q: Question) -> Answer {
    var sums: Answer;
    for (var i = 0u; i < COUNT; i++) {
        let u = roll(Dice(i, q.seed), 0u);
        let cosine = turn_by_chance(q.anisotropy, u.x);
        sums.cosine += cosine / f32(COUNT);
        sums.chosen[min(u32((cosine + 1.0) * 4.0), 7u)] += 1.0 / f32(COUNT);
        // Close to the peak, all of them would be too far apart if they were even.
        let near = 1.0 - 2.0 * pow((f32(i) + 0.5) / f32(COUNT), 4.0);
        let width = 8.0 * pow((f32(i) + 0.5) / f32(COUNT), 3.0) / f32(COUNT);
        let even = select(-near, near, q.anisotropy > 0.0);
        let density = 2.0 * PI * turning_density(q.anisotropy, even) * width;
        sums.all += density;
        sums.likely[min(u32((even + 1.0) * 4.0), 7u)] += density;
    }
    return sums;
}
";

/// The anisotropy is the mean cosine of the angle by which light turns.
#[test]
fn light_turns_as_far_as_it_should() {
    let gpu = test_gpu();
    let questions = [-0.9_f32, -0.5, -0.1, -5e-4, 0.0, 5e-4, 0.02, 0.3, 0.7, 0.95]
        .map(|anisotropy| [anisotropy.to_bits(), 5]);
    let shader = [
        RAY_SHADER,
        LONELY_WORK_SHADER,
        sampling::SHADER,
        include_str!("../../shaders/volume.wgsl"),
        QUESTION,
    ];
    let answers: Vec<[f32; 18]> = ask(&gpu, &shader, [None; 3], |_| {}, &questions);
    for ([anisotropy, _], answer) in questions.into_iter().zip(answers) {
        let anisotropy = f32::from_bits(anisotropy);
        let (cosine, all) = (answer[0], answer[1]);
        assert!((cosine - anisotropy).abs() < 5e-4, "{anisotropy}: {cosine}");
        assert!((all - 1.0).abs() < 1e-3, "{anisotropy}: {all}");
        let (chosen, likely) = answer[2..].split_at(8);
        for (chosen, likely) in chosen.iter().zip(likely) {
            let off = (chosen - likely).abs();
            assert!(off < 2e-3, "{anisotropy}: {chosen}, not {likely}");
        }
    }
}

/// Draws a scene in which light may turn so often.
fn draw(
    renderer: &mut Renderer,
    scene: &mut Scene,
    shot: &Shot,
    [bounces, turns]: [u32; 2],
    samples: u32,
) -> Vec<Vec3> {
    let mut picture = renderer.new_picture(shot.size, shot.camera()).unwrap();
    picture.set_bounces(bounces);
    picture.set_turns(Some(turns));
    renderer.finish(scene, &mut picture, samples).unwrap();
    assert_eq!(picture.broken_samples(), 0);
    picture.read_color().unwrap()
}

/// Nobody can see white milk under an even sky, however deep it is, and however little the picture
/// lets light turn. The same goes for white things in it, and for milk in glass.
#[test]
fn white_clouds_vanish() {
    let shot = Shot {
        eye: dvec3(0.0, 1.0, 7.0),
        target: DVec3::ZERO,
        half_width: 0.18,
        size: uvec2(48, 48),
    };
    // As a color, the part that turns cannot be more than one. So it is given for a short way.
    let cloudy = |scattering: Vec3, anisotropy: f32, roughness: f32| OpenPbr {
        transmission_weight: 1.0,
        transmission_color: (-0.1 * scattering).exp(),
        transmission_depth: 0.1,
        transmission_scatter: 0.1 * scattering,
        transmission_scatter_anisotropy: anisotropy,
        specular_roughness: roughness,
        ..Default::default()
    };
    let white = OpenPbr {
        base_color: Vec3::ONE,
        specular_weight: 0.0,
        ..Default::default()
    };
    let clear = cloudy(Vec3::ZERO, 0.0, 0.0);
    // From inside, the surface of glass is a mirror to some directions. Light that goes on straight
    // never leaves a ball in those.
    let fog = OpenPbr {
        specular_weight: 0.0,
        ..cloudy(vec3(2.0, 6.0, 0.5), -0.3, 0.0)
    };
    // Colors that turn differently often are still all there.
    let thin = vec3(0.2, 0.5, 1.0);
    let deep = vec3(2.0, 6.0, 0.5);
    let half_there = OpenPbr {
        geometry_opacity: 0.5,
        ..cloudy(thin, 0.4, 0.0)
    };
    let small = |size: f64| DAffine3::from_scale(DVec3::splat(size));
    let shell = DAffine3::from_scale(DVec3::splat(1.2));
    type Things = Vec<(OpenPbr, DAffine3)>;
    let scenes: [(&str, u32, Things); 8] = [
        ("thin", 64, vec![(cloudy(thin, 0.0, 0.0), small(1.0))]),
        ("full of holes", 64, vec![(half_there, small(1.0))]),
        ("deep", 120, vec![(cloudy(deep, 0.6, 0.0), small(1.0))]),
        ("in a hurry", 2, vec![(fog, small(1.0))]),
        ("rough", 64, vec![(cloudy(thin, 0.3, 0.6), small(1.0))]),
        (
            "a stone",
            64,
            vec![(cloudy(deep, 0.2, 0.0), small(1.0)), (white, small(0.5))],
        ),
        (
            "milk in glass",
            120,
            vec![(clear, shell), (cloudy(thin, 0.0, 0.0), small(1.0))],
        ),
        (
            "two in each other",
            120,
            vec![
                (cloudy(thin, 0.5, 0.0), small(1.1)),
                (cloudy(deep, -0.2, 0.0), small(0.7)),
            ],
        ),
    ];
    for search in searches() {
        let mut renderer = renderer(search);
        for (name, turns, things) in &scenes {
            let mut scene = renderer.new_scene().unwrap();
            scene.set_sky(Sky::even(Vec3::ONE)).unwrap();
            for (settings, to_world) in things {
                add(&mut scene, &ball(96), made_of(*settings), *to_world);
            }
            let colors = draw(&mut renderer, &mut scene, &shot, [120, *turns], 256);
            let mean = colors.iter().sum::<Vec3>() / colors.len() as f32;
            let off = (mean - 1.0).abs().max_element();
            assert!(off < 0.005, "{search:?}, {name}: {mean}");
        }
    }
}

/// What comes back from a cloud without an end, by the cosine of the angle to its surface, when one
/// nit comes from everywhere. This is the exact answer of Chandrasekhar, "Radiative Transfer"
/// (1950), for light that turns in all directions alike. `share` is how much of the light that
/// meets something is not lost.
fn from_a_deep_cloud(share: f64) -> impl Fn(f64) -> f64 {
    const STEPS: usize = 400;
    let cosines: Vec<f64> = (0..STEPS)
        .map(|i| (i as f64 + 0.5) / STEPS as f64)
        .collect();
    let lost = (1.0 - share).sqrt();
    let mut h = vec![1.0; STEPS];
    let at = move |cosine: f64, h: &[f64], cosines: &[f64]| {
        let parts = h.iter().zip(cosines);
        let sum: f64 = parts.map(|(h, other)| other * h / (cosine + other)).sum();
        1.0 / (lost + 0.5 * share * sum / STEPS as f64)
    };
    for _ in 0..200 {
        h = cosines
            .iter()
            .map(|&cosine| at(cosine, &h, &cosines))
            .collect();
    }
    move |cosine| 1.0 - lost * at(cosine, &h, &cosines)
}

/// A cloud that is as deep as one can wish has a color that is known. It only depends on how much
/// of the light is lost, not on how far the light gets.
#[test]
fn a_deep_cloud_has_the_right_color() {
    let shares = vec3(0.5, 0.9, 0.98);
    let right = [shares.x, shares.y, shares.z].map(|share| from_a_deep_cloud(share.into()));
    // Close to the upper face, and flat enough to see it from several sides.
    let shot = Shot {
        eye: dvec3(0.0, 0.3, 0.45),
        target: DVec3::ZERO,
        half_width: 0.5,
        size: uvec2(64, 64),
    };
    let right = FloorPicture::of_sight(&shot, |ahead| {
        let cosine = -ahead.normalize().y;
        Vec3::from_array(right.each_ref().map(|right| right(cosine) as f32))
    });
    for search in searches() {
        let mut renderer = renderer(search);
        // Rays start a few micrometers behind a wall. That would show in a denser cloud: where light
        // gets no further than 7 millimeters, red is a quarter of a percent too dark.
        for extinction in [Vec3::splat(50.0), vec3(50.0, 33.0, 23.0)] {
            let cloud = Block {
                scattering: shares * extinction,
                ..Block::around(
                    -1.5 * DVec3::Y,
                    dvec3(8.0, 3.0, 8.0),
                    (1.0 - shares) * extinction,
                )
            };
            let mut scene = renderer.new_scene().unwrap();
            scene.set_sky(Sky::even(Vec3::ONE)).unwrap();
            cloud.add_to(&mut scene, cloud.settings());
            let colors = draw(&mut renderer, &mut scene, &shot, [4, 120], 256);
            let off = right.compare(&colors);
            let limits = Off {
                total: 0.004,
                typical: 0.02,
                worst: 0.1,
            };
            assert!(off.within(&limits), "{search:?}, {extinction}: {off:?}");
        }
    }
}

/// Light from a lamp in fog that turns once on its way to the camera. Where, how much, by which
/// angle and in which color is all known.
#[test]
fn a_lamp_in_fog() {
    let fog = |center: DVec3, size: DVec3, absorption, scattering, anisotropy| Block {
        scattering,
        anisotropy,
        ..Block::around(center, size, absorption)
    };
    let one = fog(
        DVec3::ZERO,
        dvec3(4.0, 2.0, 2.0),
        vec3(0.05, 0.0, 0.2),
        vec3(0.3, 0.5, 0.1),
        0.5,
    );
    let other = fog(
        dvec3(-0.5, 0.1, 0.0),
        dvec3(1.6, 1.4, 1.5),
        vec3(0.0, 0.3, 0.1),
        vec3(0.6, 0.1, 0.4),
        -0.4,
    );
    let (center, radius) = (dvec3(-1.0, 0.65, -0.1), 0.15);
    let lamp = LightForm::Ball {
        center,
        radius: radius as f32,
    };
    let outside = Shot {
        eye: dvec3(0.3, -0.2, 4.0),
        target: dvec3(-0.1, -0.35, 0.0),
        half_width: 0.12,
        size: uvec2(48, 48),
    };
    let inside = Shot {
        eye: dvec3(0.6, -0.2, 0.9),
        half_width: 0.3,
        ..outside
    };
    let precise = Off {
        total: 0.005,
        typical: 0.025,
        worst: 0.12,
    };
    let noisy = Off {
        total: 0.03,
        typical: 0.3,
        worst: 3.0,
    };
    let (one, two) = (&[one][..], &[one, other][..]);
    // How many of them throw a shadow: light from the lamp does not notice the others.
    let cases = [
        ("one", one, 1, &outside, Way::Both, precise),
        ("one", one, 1, &outside, Way::Chosen, precise),
        ("one", one, 1, &outside, Way::Met, noisy),
        // A wall between a place and the lamp stops the ray that looks for it. What comes through
        // there is only met by chance.
        ("two", two, 2, &outside, Way::Both, noisy),
        ("inside", two, 2, &inside, Way::Both, noisy),
        // Light that comes in through walls without a shadow counts once more, as with clear
        // glass. In here, there are none on its way.
        ("no shadow", two, 1, &outside, Way::Chosen, precise),
        ("no shadow", one, 0, &outside, Way::Met, noisy),
    ];
    for search in searches() {
        for (name, blocks, shadows, shot, way, limits) in &cases {
            let right = FloorPicture::of_sight(shot, |ahead| {
                let ahead = ahead.normalize();
                light_that_turns_once(blocks, &blocks[..*shadows], shot.eye, ahead, |point| {
                    towards_a_ball(point, center, radius, 4)
                })
            });
            let mut renderer = renderer_that_finds(*way, search);
            let mut scene = renderer.new_scene().unwrap();
            for (i, block) in blocks.iter().enumerate() {
                let fog = block.add_to(&mut scene, block.settings());
                if i >= *shadows {
                    scene.set_role(fog, seen_by(!Rays::SHADOW)).unwrap();
                }
            }
            scene.add_light(unseen(lamp, Vec3::splat(100.0))).unwrap();
            // One turn, and enough bounces to get out of all blocks.
            let colors = draw(&mut renderer, &mut scene, shot, [4, 1], 4096);
            let colors: Vec<Vec3> = colors.iter().map(|color| 0.01 * color).collect();
            let off = right.compare(&colors);
            assert!(off.within(limits), "{search:?}, {name}, {way:?}: {off:?}");
        }
    }
}

/// `lamps` says from where one nit comes to a point, and `on_light` what is in its way. After the
/// turn, light goes on straight.
fn light_that_turns_once(
    blocks: &[Block],
    on_light: &[Block],
    eye: DVec3,
    direction: DVec3,
    lamps: impl Fn(DVec3) -> Vec<(DVec3, f64, f32)>,
) -> Vec3 {
    const STEPS: u32 = 200;
    let depth = |block: &Block, from: DVec3, direction: DVec3, way: f64| {
        let [into, out] = block.crossing(from, direction).unwrap_or_default();
        (out.min(way) - into).max(0.0) as f32
    };
    let crossings = blocks
        .iter()
        .filter_map(|block| block.crossing(eye, direction));
    let far = crossings.map(|[_, out]| out).fold(0.0, f64::max);
    let step = far / f64::from(STEPS);
    let mut sum = Vec3::ZERO;
    for i in 0..STEPS {
        let way = (f64::from(i) + 0.5) * step;
        let point = eye + way * direction;
        let around = blocks
            .iter()
            .filter(|block| (point.cmpge(block.low) & point.cmple(block.high)).all());
        let around: Vec<&Block> = around.collect();
        if around.is_empty() {
            continue;
        }
        let lost: Vec3 = blocks
            .iter()
            .map(|block| (block.absorption + block.scattering) * depth(block, eye, direction, way))
            .sum();
        for (to_lamp, distance, angle) in lamps(point) {
            let cosine = to_lamp.dot(direction) as f32;
            let turns: Vec3 = around
                .iter()
                .map(|block| block.scattering * turning(block.anisotropy, cosine))
                .sum();
            let lost_later: Vec3 = on_light
                .iter()
                .map(|block| block.absorption * depth(block, point, to_lamp, distance))
                .sum();
            sum += step as f32 * angle * turns * (-lost - lost_later).exp();
        }
    }
    sum
}

/// Light that has turned asks for more light with the same rays as matte things do, and goes past
/// what those do not see. But if they do not see the fog itself, it still has to get out of there
/// as always.
#[test]
fn turned_light_is_like_light_on_matte_things() {
    let fog = Block {
        scattering: Vec3::splat(2.0),
        ..Block::around(DVec3::ZERO, DVec3::splat(2.0), Vec3::ZERO)
    };
    let shot = Shot {
        eye: 6.0 * DVec3::Z,
        target: DVec3::ZERO,
        half_width: 0.1,
        size: uvec2(32, 32),
    };
    // In the fog, and below everything that the camera sees.
    let plate = Block::around(dvec3(0.0, -0.8, 0.0), dvec3(1.6, 0.1, 1.6), Vec3::ZERO);
    let black = OpenPbr {
        base_weight: 0.0,
        specular_weight: 0.0,
        ..Default::default()
    };
    let matte = Rays::MATTE | Rays::SHADOW;
    for search in searches() {
        let mut renderer = renderer(search);
        // Who sees the plate, if there is one, and who sees the fog.
        let mut draw = |plate_for: Option<Rays>, fog_for: Rays| {
            let mut scene = renderer.new_scene().unwrap();
            scene.set_sky(Sky::even(Vec3::ONE)).unwrap();
            let id = fog.add_to(&mut scene, fog.settings());
            scene.set_role(id, seen_by(fog_for)).unwrap();
            if let Some(rays) = plate_for {
                let id = plate.add_to(&mut scene, black);
                scene.set_role(id, seen_by(rays)).unwrap();
            }
            let colors = draw(&mut renderer, &mut scene, &shot, [16, 64], 64);
            let mean = colors.iter().sum::<Vec3>() / colors.len() as f32;
            (mean, colors)
        };
        // White fog under a white sky cannot be seen, and a black plate takes light away.
        let (mean, white) = draw(None, Rays::all());
        assert!(mean.abs_diff_eq(Vec3::ONE, 0.002), "{search:?}: {mean}");
        let (mean, dark) = draw(Some(Rays::all()), Rays::all());
        assert!(mean.max_element() < 0.95, "{search:?}: {mean}");
        assert!(draw(Some(matte), Rays::all()).1 == dark, "{search:?}");
        assert!(draw(Some(!matte), Rays::all()).1 == white, "{search:?}");
        assert!(draw(None, !matte).1 == white, "{search:?}");
        assert!(draw(None, !Rays::MATTE).1 == white, "{search:?}");
    }
}

/// How far a path gets in fog says nothing about light that does not notice the fog, because it
/// throws no shadow. It has to be the same light whether paths meet the lamp or look for it, as
/// long as it does not come in through the walls as well. The same goes where more fog is around
/// all this, and light only notices that.
#[test]
fn light_does_not_turn_where_no_shadow_is() {
    let fog = Block {
        scattering: vec3(1.5, 0.7, 0.3),
        ..Block::around(DVec3::Y, dvec3(4.0, 2.0, 4.0), vec3(0.1, 0.0, 0.3))
    };
    let around = Block {
        scattering: vec3(0.2, 0.6, 1.0),
        ..Block::around(DVec3::Y, dvec3(4.02, 2.02, 4.02), vec3(0.0, 0.1, 0.0))
    };
    let stone = Block::around(DVec3::ZERO, dvec3(3.0, 0.5, 3.0), Vec3::ZERO);
    let white = OpenPbr {
        base_color: Vec3::ONE,
        specular_weight: 0.0,
        ..Default::default()
    };
    let lamps = [dvec3(-0.7, 1.2, 0.0), dvec3(0.6, 1.5, -0.6)].map(|center| LightForm::Ball {
        center,
        radius: 0.4,
    });
    let shot = Shot {
        eye: dvec3(0.3, 1.1, 1.8),
        target: 0.5 * DVec3::Y,
        half_width: 0.5,
        size: uvec2(64, 64),
    };
    for search in searches() {
        for others in [&[][..], &[around]] {
            let [met, chosen] = [Way::Met, Way::Chosen].map(|way| {
                let mut renderer = renderer_that_finds(way, search);
                let mut scene = renderer.new_scene().unwrap();
                let id = fog.add_to(&mut scene, fog.settings());
                scene.set_role(id, seen_by(!Rays::SHADOW)).unwrap();
                for other in others {
                    other.add_to(&mut scene, other.settings());
                }
                stone.add_to(&mut scene, white);
                for lamp in lamps {
                    scene.add_light(unseen(lamp, Vec3::ONE)).unwrap();
                }
                let colors = draw(&mut renderer, &mut scene, &shot, [4, 8], 512);
                colors.iter().sum::<Vec3>() / colors.len() as f32
            });
            let off = (chosen / met - 1.0).abs().max_element();
            let more = others.len();
            assert!(
                off < 0.015,
                "{search:?}, {more} around: {chosen}, not {met}"
            );
        }
    }
}

/// Everything that a camera in fog sees is the fog or something in it, for masks as well, also if
/// nothing is behind.
#[test]
fn masks_know_the_fog() {
    let fog = Block {
        scattering: Vec3::splat(1.0),
        ..Block::around(DVec3::ZERO, DVec3::splat(4.0), Vec3::ZERO)
    };
    let stone = Block::around(dvec3(0.5, 0.0, -1.0), DVec3::splat(0.6), Vec3::ZERO);
    let shot = Shot {
        eye: dvec3(0.3, -0.2, 1.0),
        target: DVec3::ZERO,
        half_width: 0.8,
        size: uvec2(32, 32),
    };
    for search in searches() {
        let mut renderer = renderer(search);
        let mut scene = renderer.new_scene().unwrap();
        let (light, backdrop) = (Vec3::ONE, None);
        scene.set_sky(Sky { light, backdrop }).unwrap();
        let fog = Seen::Object(fog.add_to(&mut scene, fog.settings()));
        let stone = Seen::Object(stone.add_to(&mut scene, OpenPbr::default()));
        let mut picture = renderer.new_picture(shot.size, shot.camera()).unwrap();
        picture.keep_masks(true).unwrap();
        renderer.finish(&mut scene, &mut picture, 64).unwrap();
        let alphas = picture.read_alpha().unwrap();
        assert!(alphas.iter().all(|alpha| *alpha == 1.0));
        let [fog, stone, both] =
            [&[fog][..], &[stone], &[fog, stone]].map(|things| picture.read_mask(things).unwrap());
        assert!(both.iter().all(|mask| *mask == 1.0), "{search:?}");
        // Half way behind so much fog.
        let sees = |mask: &[f32], least: f32, most: f32| {
            mask.iter()
                .filter(|mask| (least..most).contains(*mask))
                .count()
        };
        assert!(sees(&stone, 0.05, 0.4) > 40 && sees(&fog, 0.6, 0.95) > 40);
    }
}
