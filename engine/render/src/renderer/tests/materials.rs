//! Materials that are more than matte.

use bytemuck::Zeroable;

use super::floor::{floor, floor_shot};
use super::lights::{Way, renderer_that_finds, unseen};
use super::*;
use crate::gpu::testing::{LONELY_WORK_SHADER, ask};
use crate::scene::{self, Demands, Kind};
use crate::trace::RAY_SHADER;
use crate::{LightForm, ObjectId, OpenPbr, Rays, Role, openpbr};

pub(super) fn made_of(settings: OpenPbr) -> Material {
    Material {
        settings,
        ..Default::default()
    }
}

pub(super) fn add(
    scene: &mut Scene,
    (points, triangles): &Mesh,
    material: Material,
    to_world: DAffine3,
) -> ObjectId {
    let shape = Shape {
        points,
        triangles,
        normals: None,
        named: &[],
    };
    let object = Object {
        shape: scene.add_shape(&shape).unwrap(),
        material: scene.add_material(material).unwrap(),
        to_world,
    };
    scene.add_object(object).unwrap()
}

/// One for each kind of program. All of them are rough, so that chance finds lamps in them.
fn one_of_each() -> [OpenPbr; 6] {
    let rough = OpenPbr {
        base_color: vec3(0.8, 0.5, 0.2),
        specular_roughness: 0.6,
        ..Default::default()
    };
    let coated = OpenPbr {
        coat_weight: 0.7,
        coat_roughness: 0.5,
        fuzz_weight: 0.3,
        ..rough
    };
    let all = [
        OpenPbr {
            specular_weight: 0.0,
            ..rough
        },
        OpenPbr {
            base_metalness: 0.5,
            ..rough
        },
        coated,
        OpenPbr {
            transmission_weight: 0.6,
            ..rough
        },
        OpenPbr {
            transmission_weight: 0.6,
            ..coated
        },
        OpenPbr {
            transmission_weight: 0.3,
            thin_film_weight: 1.0,
            thin_film_thickness: 0.4,
            ..coated
        },
    ];
    let kinds = all.map(|settings| Kind::of(&made_of(settings)));
    assert_eq!(kinds, Kind::OPEN_PBR);
    all
}

#[derive(Debug, Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
#[repr(C)]
struct Question {
    settings: [f32; 56],
    view: Vec3,
    seed: u32,
    /// Of the directions with this seed, the ones from here on.
    first: u32,
    padding: [u32; 3],
}

/// What becomes of light that comes evenly from everywhere, found in two ways.
#[derive(Debug, Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
#[repr(C)]
struct Answer {
    /// Added up over all directions, and over those that `scatter` chooses.
    evaluated: Vec3,
    density: f32,
    chosen: Vec3,
    valid: f32,
}

const QUESTION: &str = "
struct Question {
    settings: OpenPbr,
    view: vec3f,
    seed: u32,
    first: u32,
}
struct Answer {
    evaluated: vec3f,
    density: f32,
    chosen: vec3f,
    valid: f32,
}

const COUNT = 64u;

fn answer(q: Question) -> Answer {
    var surface: Surface;
    surface.side = sign(q.view.y);
    surface.facing = vec3f(0.0, surface.side, 0.0);
    surface.normal = surface.facing;
    let look = Look(q.settings, surface.normal, surface.normal, vec3f(0.0), fiber_defaults(), no_mix());
    let scattering = scattering_at(surface, look, surface.normal, q.view, vec3f(1.0));
    var sum: Answer;
    for (var i = 0u; i < COUNT; i++) {
        let dice = Dice(q.first + i, q.seed);
        let u = roll(dice, 0u);
        let height = 1.0 - 2.0 * u.x;
        let turn = 2.0 * PI * u.y;
        let direction = vec3f(vec2f(cos(turn), sin(turn)) * sqrt(1.0 - height * height), height).xzy;
        sum.evaluated += 4.0 * PI * share_from(scattering, direction);
        sum.density += 4.0 * PI * scatter_density(scattering, direction);
        let next = scatter(scattering, vec3f(roll(dice, 1u), roll(dice, 2u).x));
        if next.density > 0.0 {
            sum.chosen += next.share;
            sum.valid += 1.0;
        }
    }
    let share = 1.0 / f32(COUNT);
    return Answer(share * sum.evaluated, share * sum.density, share * sum.chosen, share * sum.valid);
}
";

/// Asks the card about 16,384 directions for each question, with the chosen program.
fn light_from_everywhere(program: Kind, questions: &[Question]) -> Vec<Answer> {
    // Many parts, because one answer has to be quick.
    const PARTS: u32 = 256;
    let parts: Vec<Question> = questions
        .iter()
        .flat_map(|question| {
            (0..PARTS).map(|part| Question {
                first: 64 * part,
                ..*question
            })
        })
        .collect();
    let renderer = renderer(RaySearch::Software);
    let mut scene = renderer.new_scene().unwrap();
    let bound = scene.bind(DVec3::ZERO, Demands::default()).unwrap();
    let mut shader = vec![
        scene::ENABLE_TEXTURES,
        RAY_SHADER,
        LONELY_WORK_SHADER,
        sampling::SHADER,
        scene::TABLES_SHADER,
        scene::SURFACE_SHADER,
        scene::LOOK_SHADER,
        include_str!("../../shaders/volume.wgsl"),
        include_str!("../../shaders/traits.wgsl"),
        include_str!("../../shaders/skin.wgsl"),
    ];
    shader.extend(if program == Kind::Hair {
        vec![include_str!("../../shaders/hair.wgsl")]
    } else if program == Kind::Matte {
        vec![include_str!("../../shaders/matte.wgsl")]
    } else {
        vec![
            openpbr::SHADER,
            openpbr::INPUTS_SHADER,
            include_str!("../../shaders/axes.wgsl"),
            include_str!("../../shaders/layers.wgsl"),
        ]
    });
    shader.push(QUESTION);
    let groups = [None, Some((&renderer.scenes.layout, &bound.tables)), None];
    let answers: Vec<[f32; 8]> = ask(&renderer.gpu, &shader, groups, |_| {}, &parts);
    let (questions, _) = answers.as_chunks::<{ PARTS as usize }>();
    let mean = |parts: &[[f32; 8]; PARTS as usize]| {
        bytemuck::cast(std::array::from_fn::<_, 8, _>(|i| {
            parts.iter().map(|part| part[i]).sum::<f32>() / PARTS as f32
        }))
    };
    questions.iter().map(mean).collect()
}

/// The angle of the view decides what happens at a surface. More than a right angle looks from
/// behind, or from inside.
fn view(degrees: f32) -> Vec3 {
    let (sine, cosine) = degrees.to_radians().sin_cos();
    vec3(sine, cosine, 0.0)
}

/// Light is found by choosing lamps and by meeting them, and both have to count each
/// direction the same.
#[test]
fn what_is_chosen_is_what_there_is() {
    const SEEDS: usize = 16;
    let angles = [10.0, 45.0, 80.0, 100.0, 135.0, 170.0];
    let all = one_of_each();
    let ask_about = |materials: &[OpenPbr]| -> Vec<Question> {
        let each = materials
            .iter()
            .flat_map(|settings| angles.map(|angle| (settings, angle)));
        each.flat_map(|(settings, angle)| {
            (0..SEEDS as u32).map(move |seed| Question {
                settings: settings.numbers(),
                view: view(angle),
                seed,
                ..Zeroable::zeroed()
            })
        })
        .collect()
    };
    for (program, materials) in [(Kind::Matte, &all[..1]), (Kind::Everything, &all[..])] {
        let answers = light_from_everywhere(program, &ask_about(materials));
        for (i, answers) in answers.chunks(SEEDS).enumerate() {
            let mean = |of: fn(&Answer) -> Vec3| {
                answers.iter().map(of).sum::<Vec3>() / answers.len() as f32
            };
            let kind = Kind::of(&made_of(materials[i / angles.len()]));
            let case = format!("{kind:?} at {}", angles[i % angles.len()]);
            let (evaluated, chosen) = (mean(|a| a.evaluated), mean(|a| a.chosen));
            assert!(evaluated.min_element() > 0.05, "{case}: {evaluated}");
            assert!(
                evaluated.abs_diff_eq(chosen, 0.002),
                "{case}: {evaluated}, {chosen}"
            );
            // The share of directions that mean something is the same as well.
            let (density, valid) = (mean(|a| a.density * Vec3::X), mean(|a| a.valid * Vec3::X));
            assert!(
                density.abs_diff_eq(valid, 0.002),
                "{case}: {density}, {valid}"
            );
        }
    }
}

/// White materials of all kinds, by name. Nothing in them absorbs light.
fn white_materials(roughness: f32) -> [(&'static str, OpenPbr); 14] {
    let plastic = OpenPbr {
        base_color: Vec3::ONE,
        specular_roughness: roughness,
        coat_roughness: roughness,
        fuzz_color: Vec3::ONE,
        fuzz_roughness: roughness,
        base_diffuse_roughness: roughness,
        thin_film_thickness: 0.5,
        ..Default::default()
    };
    let but = |change: fn(&mut OpenPbr)| {
        let mut settings = plastic;
        change(&mut settings);
        settings
    };
    [
        ("plastic", plastic),
        ("matte", but(|m| m.specular_weight = 0.0)),
        ("metal", but(|m| m.base_metalness = 1.0)),
        ("glass", but(|m| m.transmission_weight = 1.0)),
        ("fuzz", but(|m| m.fuzz_weight = 1.0)),
        ("coated plastic", but(|m| m.coat_weight = 1.0)),
        (
            "coated metal",
            but(|m| (m.base_metalness, m.coat_weight) = (1.0, 1.0)),
        ),
        ("plastic with a film", but(|m| m.thin_film_weight = 1.0)),
        (
            "metal with a film",
            but(|m| (m.base_metalness, m.thin_film_weight) = (1.0, 1.0)),
        ),
        (
            "glass with a film",
            but(|m| (m.transmission_weight, m.thin_film_weight) = (1.0, 1.0)),
        ),
        (
            "a prism",
            but(|m| (m.transmission_weight, m.transmission_dispersion_scale) = (1.0, 1.0)),
        ),
        (
            "a thin pane",
            but(|m| (m.transmission_weight, m.geometry_thin_walled) = (1.0, true)),
        ),
        (
            "a coated thin pane",
            but(|m| {
                m.transmission_weight = 1.0;
                m.geometry_thin_walled = true;
                m.coat_weight = 1.0;
            }),
        ),
        (
            "a leaf",
            but(|m| {
                m.subsurface_weight = 1.0;
                m.subsurface_color = Vec3::ONE;
                m.geometry_thin_walled = true;
                // Bumps on each side only know their own half of the light.
                m.base_diffuse_roughness = 0.0;
            }),
        ),
    ]
}

/// What absorbs nothing sends back or lets through all light that arrives. Adobe's code comes
/// close to that by looking up in tables what gets lost.
#[test]
fn white_materials_keep_all_light() {
    // How far off they may be. The flatter the angle, the worse, above all with a film.
    let angles = [(0.5, 0.025), (45.0, 0.025), (75.0, 0.04), (88.0, 0.05)];
    let mut cases = Vec::new();
    for roughness in [0.1, 0.3, 0.6, 1.0] {
        for (name, settings) in white_materials(roughness) {
            for (angle, allowed) in angles {
                for angle in [angle, 180.0 - angle] {
                    let case = format!("{name}, {roughness} rough, at {angle}");
                    cases.push((case, settings, angle, allowed));
                }
            }
        }
    }
    let questions: Vec<Question> = cases
        .iter()
        .map(|(_, settings, angle, _)| Question {
            settings: settings.numbers(),
            view: view(*angle),
            seed: 7,
            ..Zeroable::zeroed()
        })
        .collect();
    let answers = light_from_everywhere(Kind::Everything, &questions);
    let mut wrong = Vec::new();
    for ((case, _, _, allowed), answer) in cases.iter().zip(answers) {
        if !answer.chosen.abs_diff_eq(Vec3::ONE, *allowed) {
            wrong.push(format!("{case}: {}", answer.chosen));
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// Light meets the bumps of rough metal several times before it leaves, and takes on its color
/// each time. The right numbers come from following it between such bumps, as in
/// "Multiple-Scattering Microfacet BSDFs with the Smith Model" by Heitz and others, 2016.
#[test]
fn rough_metal_colors_light_with_every_bounce() {
    // How rough it is, the angle of the view, which part of the light comes back from metal that
    // mirrors 29 or 71 percent straight ahead, and how far off this may be.
    let known = [
        (0.5, 0.0, [0.2746, 0.6938], 0.03),
        (0.5, 60.0, [0.2850, 0.6938], 0.03),
        (0.75, 0.0, [0.2130, 0.6237], 0.03),
        (0.75, 60.0, [0.2327, 0.6431], 0.06),
        (1.0, 0.0, [0.1307, 0.5078], 0.08),
        // Where bumps hide each other from both sides, too much counts as hidden.
        (1.0, 60.0, [0.1737, 0.5704], 0.15),
    ];
    let questions = known.map(|(roughness, angle, ..)| Question {
        settings: OpenPbr {
            base_metalness: 1.0,
            base_color: vec3(0.29, 0.71, 1.0),
            specular_roughness: roughness,
            ..Default::default()
        }
        .numbers(),
        view: view(angle),
        seed: 7,
        ..Zeroable::zeroed()
    });
    let answers = light_from_everywhere(Kind::Everything, &questions);
    for ((roughness, angle, [dark, bright], allowed), answer) in known.into_iter().zip(answers) {
        let off = answer.chosen / vec3(dark, bright, 1.0) - 1.0;
        assert!(
            off.abs().max_element() < allowed,
            "{roughness} rough, at {angle}: off by {off}"
        );
    }
}

/// A lamp above the tiles below, and one under them that only shines through glass. They have
/// different colors, so that light which goes through cannot make up for light which is mirrored.
fn lamps(scene: &mut Scene) {
    let above = LightForm::Ball {
        center: dvec3(0.0, 1.5, 0.0),
        radius: 1.0,
    };
    let below = LightForm::Rectangle {
        center: dvec3(0.0, -1.5, 1.0),
        right: 8.0 * Vec3::X,
        up: 3.0 * Vec3::Z,
    };
    for (lamp, color) in [(above, vec3(1.0, 0.2, 1.0)), (below, vec3(0.2, 1.0, 1.0))] {
        scene.add_light(unseen(lamp, color)).unwrap();
    }
}

/// Things that glow in their place, just outside of the picture. There is one of each kind, because
/// their glow comes from below whatever covers them.
fn glowing_panels(scene: &mut Scene) {
    let panels = one_of_each().into_iter().enumerate().map(|(i, settings)| {
        let (x, z) = ((i % 3) as f64 - 1.0, (i / 3) as f64 - 0.5);
        let to_world = DAffine3::from_translation(dvec3(2.0 * x, 0.7, 5.5 * z))
            * DAffine3::from_rotation_x(1.2 * z)
            * DAffine3::from_scale(dvec3(1.9, 1.0, 0.1));
        let color = if i % 2 == 0 {
            vec3(1.0, 0.2, 1.0)
        } else {
            vec3(0.6, 0.4, 0.2)
        };
        (settings, color, to_world)
    });
    let below = DAffine3::from_translation(dvec3(0.0, -1.5, 1.0))
        * DAffine3::from_scale(dvec3(8.0, 0.1, 3.0));
    let below = (one_of_each()[1], vec3(0.2, 1.0, 1.0), below);
    for (settings, color, to_world) in panels.chain([below]) {
        let glowing = OpenPbr {
            emission_luminance: 2.0,
            emission_color: color,
            ..settings
        };
        add(scene, &cube(), made_of(glowing), to_world);
    }
}

/// A floor made of all kinds of materials. Returns how bright each tile is on average.
fn light_from_tiles(
    renderer: &mut Renderer,
    opacity: f32,
    add_lights: fn(&mut Scene),
) -> Vec<Vec3> {
    let shot = Shot {
        eye: dvec3(0.0, 8.0, 0.001),
        target: DVec3::ZERO,
        half_width: 0.38,
        size: uvec2(96, 64),
    };
    let tile = floor();
    let mut scene = renderer.new_scene().unwrap();
    let ids = one_of_each().into_iter().enumerate().map(|(i, settings)| {
        let place = dvec3((i % 3) as f64 - 1.0, 0.0, (i / 3) as f64 - 0.5);
        // The gaps between them are two pixels wide, so no pixel shows more than one tile.
        let to_world =
            DAffine3::from_translation(2.0 * place) * DAffine3::from_scale(DVec3::splat(0.0186));
        let settings = OpenPbr {
            geometry_opacity: opacity,
            ..settings
        };
        add(&mut scene, &tile, made_of(settings), to_world)
    });
    let ids: Vec<_> = ids.collect();
    add_lights(&mut scene);
    let (colors, hits) = shot.draw(renderer, &mut scene, 0, 2048);
    let of_tile = |id| {
        let is_mine = |hit: &FirstHit| hit.seen == Some(Seen::Object(id));
        let mine = std::iter::zip(&colors, &hits).filter(|(_, hit)| is_mine(hit));
        let (sum, count) = mine.fold((Vec3::ZERO, 0), |(sum, n), (color, _)| (sum + color, n + 1));
        assert!(count > 800, "only {count} pixels");
        sum / count as f32
    };
    ids.into_iter().map(of_tile).collect()
}

#[test]
fn three_ways_to_find_light_agree_for_every_kind() {
    for search in searches() {
        let mut renderers =
            [Way::Both, Way::Chosen, Way::Met].map(|way| renderer_that_finds(way, search));
        // Points on small panels are rarely chosen where glass bends much light to.
        for (add_lights, for_glass) in [(lamps as fn(&mut Scene), 0.004), (glowing_panels, 0.02)] {
            let [both, chosen, met] =
                (renderers.each_mut()).map(|renderer| light_from_tiles(renderer, 1.0, add_lights));
            for (i, kind) in Kind::OPEN_PBR.iter().enumerate() {
                let is_glass = one_of_each()[i].transmission_weight > 0.0;
                let limit = if is_glass { for_glass } else { 0.004 };
                for (way, other) in [("chosen", chosen[i]), ("met", met[i])] {
                    let off = (other / both[i] - 1.0).abs().max_element();
                    assert!(
                        off < limit,
                        "{search:?}, {kind:?}: only {way} is off by {off}"
                    );
                }
            }
        }
    }
}

/// Whether a surface is there is one decision, and what light does on it is another. If one
/// roll of the dice made both, light would always go the same way through a thin veil.
#[test]
fn what_is_half_there_gives_half_the_light() {
    for search in searches() {
        let mut renderer = renderer(search);
        let [all, half] = [1.0, 0.5].map(|opacity| light_from_tiles(&mut renderer, opacity, lamps));
        for (i, kind) in Kind::OPEN_PBR.iter().enumerate() {
            let off = (half[i] / all[i] - 0.5).abs().max_element();
            assert!(off < 0.003, "{search:?}, {kind:?}: off by {off}");
        }
    }
}

/// Paths are sorted by the kind of material they meet. That must not change what they find.
#[test]
fn a_material_looks_the_same_next_to_others() {
    let mesh = ball(48);
    let shot = Shot {
        eye: dvec3(0.0, 0.0, 30.0),
        target: DVec3::ZERO,
        half_width: 0.3,
        size: uvec2(288, 48),
    };
    let sun = LightForm::Sun {
        direction: vec3(0.2, -0.3, -1.0),
        angle: 0.1,
    };
    for search in searches() {
        let mut renderer = renderer(search);
        let mut draw = |present: &dyn Fn(usize) -> bool| {
            let mut scene = renderer.new_scene().unwrap();
            scene.add_light(unseen(sun, Vec3::splat(100.0))).unwrap();
            for (i, settings) in one_of_each().iter().enumerate() {
                if present(i) {
                    let place = DAffine3::from_translation(dvec3(3.0 * i as f64 - 7.5, 0.0, 0.0));
                    add(&mut scene, &mesh, made_of(*settings), place);
                }
            }
            shot.draw(&mut renderer, &mut scene, 0, 8).0
        };
        let together = draw(&|_| true);
        for (i, kind) in Kind::OPEN_PBR.iter().enumerate() {
            let alone = draw(&|other| other == i);
            // Each ball has a sixth of the width.
            let mine = |at: usize| at % 288 / 48 == i;
            let lit = (0..alone.len())
                .filter(|&at| mine(at) && alone[at] != Vec3::ZERO)
                .count();
            assert!(lit > 700, "{kind:?}: only {lit} pixels");
            for at in (0..alone.len()).filter(|&at| mine(at)) {
                assert_eq!(together[at], alone[at], "{search:?}, {kind:?}, pixel {at}");
            }
        }
    }
}

/// The same when neighbors are of different kinds everywhere. All of them glow, so a pixel is
/// black only if somebody has forgotten its path.
#[test]
fn no_path_is_forgotten_between_other_kinds() {
    let size = uvec2(96, 64);
    // Every pixel looks at a tile of its own.
    let shot = Shot {
        eye: dvec3(48.0, 32.0, 48.0),
        target: dvec3(48.0, 32.0, 0.0),
        half_width: 1.0,
        size,
    };
    let kinds = one_of_each();
    let tiles_of = |kind: usize| {
        let (mut points, mut triangles) = (Vec::new(), Vec::new());
        // A few more than there are pixels, because rays also look a little beyond the edges.
        for (x, y) in (0..size.y + 8).flat_map(|y| (0..size.x + 8).map(move |x| (x, y))) {
            // The rows are in different orders.
            if (x * x + 3 * y * y + x * y) as usize % kinds.len() == kind {
                let first = points.len() as u32;
                let corners = [
                    vec2(0.0, 0.0),
                    vec2(1.0, 0.0),
                    vec2(1.0, 1.0),
                    vec2(0.0, 1.0),
                ];
                let place = uvec2(x, y).as_vec2() - 4.0;
                points.extend(corners.map(|corner| (place + corner).extend(0.0)));
                triangles.extend([[0, 1, 2], [0, 2, 3]].map(|t: [u32; 3]| t.map(|i| first + i)));
            }
        }
        (points, triangles)
    };
    for search in searches() {
        let mut renderer = renderer(search);
        let mut scene = renderer.new_scene().unwrap();
        for (kind, settings) in kinds.iter().enumerate() {
            let material = made_of(OpenPbr {
                emission_luminance: 1.0,
                ..*settings
            });
            add(&mut scene, &tiles_of(kind), material, DAffine3::IDENTITY);
        }
        let mut picture = renderer.new_picture(size, shot.camera()).unwrap();
        for seed in 0..8 {
            picture.set_seed(seed);
            renderer.finish(&mut scene, &mut picture, 1).unwrap();
            let colors = picture.read_color().unwrap();
            let black = colors.iter().filter(|color| **color == Vec3::ZERO);
            assert_eq!(black.count(), 0, "{search:?}, seed {seed}");
        }
    }
}

/// Through a thick pane of clear glass, everything is moved to the side a little and loses
/// what the glass reflects and absorbs. Snell, Fresnel and Beer know how much.
#[test]
fn a_thick_pane_of_glass() {
    let (angle, thick, ior) = (0.6_f64, 0.5, 1.5);
    let inside = (angle.sin() / ior).asin();
    let moved = thick * (angle - inside).sin() / inside.cos();
    let way = (thick / inside.cos()) as f32;
    let reflected = {
        let (c, t) = (angle.cos(), inside.cos());
        let across = (c - ior * t) / (c + ior * t);
        let along = (t - ior * c) / (t + ior * c);
        (across * across + along * along) / 2.0
    };
    let mut color = vec3(0.9, 0.5, 0.1);
    let glass = OpenPbr {
        transmission_weight: 1.0,
        transmission_color: color,
        transmission_depth: 0.4,
        specular_roughness: 0.0,
        ..Default::default()
    };
    color = color.powf(way / 0.4) * (1.0 - reflected).powi(2) as f32;

    // The camera looks along -Z. A lamp behind the pane covers the left half of what it sees.
    let camera = Camera::centered(
        DAffine3::from_translation(5.0 * DVec3::Z),
        Projection::Parallel,
        1.0,
        8.0,
    );
    let lamp = LightForm::Rectangle {
        center: dvec3(-5.0, 0.0, -5.0),
        right: -10.0 * Vec3::X,
        up: 10.0 * Vec3::Y,
    };
    let to_world =
        DAffine3::from_rotation_y(angle) * DAffine3::from_scale(dvec3(30.0, 30.0, thick));
    for search in searches() {
        let mut renderer = renderer(search);
        let mut scene = renderer.new_scene().unwrap();
        add(&mut scene, &cube(), made_of(glass), to_world);
        scene.add_light(unseen(lamp, Vec3::ONE)).unwrap();
        let mut picture = renderer.new_picture(uvec2(64, 8), camera).unwrap();
        // In and out again, without any light that goes back and forth in between.
        picture.set_bounces(1);
        renderer.finish(&mut scene, &mut picture, 1024).unwrap();
        let colors = picture.read_color().unwrap();
        let columns: Vec<Vec3> = (0..64)
            .map(|x| (0..8).map(|y| colors[y * 64 + x]).sum::<Vec3>() / 8.0)
            .collect();
        let bright = columns[..28].iter().sum::<Vec3>() / 28.0;
        let off = (bright / color - 1.0).abs().max_element();
        assert!(off < 0.01, "{search:?}: {bright}, not {color}");
        // Even smooth glass is a little rough, and spreads a billionth of the light.
        assert!(columns[40..].iter().all(|dark| dark.max_element() < 1e-6));
        let lit = columns.iter().sum::<Vec3>().x / bright.x / 32.0;
        let (ours, right) = (lit - 1.0, moved as f32);
        assert!(
            (ours - right).abs() < 0.002,
            "{search:?}: moved by {ours}, not {right}"
        );
    }
}

/// Under an even sky nobody can see a ball of clear glass, however much it bends the light.
#[test]
fn a_glass_ball_vanishes() {
    let shot = Shot {
        eye: dvec3(0.0, 0.0, 7.0),
        target: DVec3::ZERO,
        half_width: 0.1,
        size: uvec2(32, 32),
    };
    for search in searches() {
        for (roughness, allowed) in [(0.0, 0.003), (0.5, 0.01)] {
            let glass = OpenPbr {
                transmission_weight: 1.0,
                specular_roughness: roughness,
                ..Default::default()
            };
            let mut renderer = renderer(search);
            let mut scene = renderer.new_scene().unwrap();
            add(&mut scene, &ball(96), made_of(glass), DAffine3::IDENTITY);
            scene.set_sky(Sky::even(Vec3::ONE)).unwrap();
            let (colors, _) = shot.draw(&mut renderer, &mut scene, 64, 256);
            let mean = colors.iter().sum::<Vec3>() / colors.len() as f32;
            let off = (mean - 1.0).abs().max_element();
            assert!(off < allowed, "{search:?}, {roughness} rough: {mean}");
        }
    }
}

/// A surface that glows looks as bright as it says, and lights a floor like a lamp of the
/// same form.
#[test]
fn a_glowing_surface_is_a_lamp() {
    let shot = Shot {
        size: uvec2(48, 32),
        ..floor_shot()
    };
    let square = (
        vec![
            vec3(-1.0, 1.0, -1.0),
            vec3(1.0, 1.0, -1.0),
            vec3(1.0, 1.0, 1.0),
            vec3(-1.0, 1.0, 1.0),
        ],
        vec![[0, 1, 2], [0, 2, 3]],
    );
    let glow = OpenPbr {
        base_weight: 0.0,
        specular_weight: 0.0,
        emission_luminance: 4.0,
        emission_color: vec3(1.0, 0.5, 0.25),
        ..Default::default()
    };
    let lamp = LightForm::Rectangle {
        center: DVec3::Y,
        right: 2.0 * Vec3::Z,
        up: 2.0 * Vec3::X,
    };
    for search in searches() {
        for plain in [false, true] {
            let mut renderer = renderer(search);
            let mut scene = scene_with(&renderer, &floor(), None, Vec3::ONE, DAffine3::IDENTITY);
            let light = scene
                .add_light(unseen(lamp, 4.0 * vec3(1.0, 0.5, 0.25)))
                .unwrap();
            let (right, _) = shot.draw(&mut renderer, &mut scene, 0, 64);
            scene.remove_light(light).unwrap();
            let settings = OpenPbr {
                // Too little to see, but now it needs another program.
                base_metalness: if plain { 1e-6 } else { 0.0 },
                ..glow
            };
            let id = add(&mut scene, &square, made_of(settings), DAffine3::IDENTITY);
            let (ours, hits) = shot.draw(&mut renderer, &mut scene, 1, 2048);
            // Samples of a pixel also land on its neighbors.
            let shows_floor = |pixel: usize| {
                let (x, y) = (pixel % 48, pixel / 48);
                let mut near = (y.saturating_sub(2)..(y + 3).min(32))
                    .flat_map(|y| (x.saturating_sub(2)..(x + 3).min(48)).map(move |x| y * 48 + x));
                near.all(|pixel| hits[pixel].seen != Some(Seen::Object(id)))
            };
            let floor: Vec<usize> = (0..ours.len()).filter(|&at| shows_floor(at)).collect();
            let sum = |colors: &[Vec3]| floor.iter().map(|&at| colors[at]).sum::<Vec3>();
            let off = (sum(&ours) / sum(&right) - 1.0).abs().max_element();
            assert!(off < 0.002, "{search:?}, plain {plain}: {off}");
            let first = hits
                .iter()
                .position(|hit| hit.seen == Some(Seen::Object(id)));
            let inside = ours[first.unwrap() + 2 + 2 * 48];
            assert!(inside.abs_diff_eq(glow.emission_luminance * glow.emission_color, 1e-5));
        }
    }
}

/// Programs for materials take up to a second to make. A window shows such things matte and
/// solid until then, and a finished picture waits.
#[test]
fn a_window_does_not_wait_for_programs() {
    // Matte, it would be red. Glass takes no color from this setting, and vanishes.
    let glass = OpenPbr {
        base_color: Vec3::X,
        transmission_weight: 1.0,
        ..Default::default()
    };
    let hardly_colored = OpenPbr {
        transmission_color: Vec3::splat(0.99),
        transmission_depth: 1.0,
        ..glass
    };
    let cloudy = OpenPbr {
        transmission_scatter: Vec3::splat(0.9),
        ..hardly_colored
    };
    let skin = OpenPbr {
        base_color: Vec3::X,
        subsurface_weight: 1.0,
        subsurface_color: Vec3::ONE,
        ..Default::default()
    };
    let not_there = OpenPbr {
        base_color: Vec3::X,
        specular_weight: 0.0,
        geometry_opacity: 0.0,
        ..Default::default()
    };
    for settings in [glass, hardly_colored, cloudy, skin, not_there] {
        programs_come_later(settings, Role::default(), false);
    }
    // It takes other programs not to see what is there.
    let red = OpenPbr {
        base_color: Vec3::X,
        specular_weight: 0.0,
        ..Default::default()
    };
    let hidden = Role {
        seen_by: Rays::empty(),
        ..Default::default()
    };
    programs_come_later(red, hidden, false);
    programs_come_later(red, Role::default(), true);
}

/// `settings` and `role` are those of something that is red until its program is ready, and then
/// cannot be seen. Or the picture leaves it out.
fn programs_come_later(settings: OpenPbr, role: Role, is_left_out: bool) {
    let size = uvec2(32, 32);
    let to_world = DAffine3::from_translation(7.0 * DVec3::Z);
    let camera = Camera::centered(to_world, Projection::Perspective, 0.02, 1.0);
    let open = || {
        let renderer = renderer(RaySearch::Software);
        let mut scene = renderer.new_scene().unwrap();
        let ball = add(&mut scene, &ball(96), made_of(settings), DAffine3::IDENTITY);
        scene.set_role(ball, role).unwrap();
        scene.set_sky(Sky::even(Vec3::ONE)).unwrap();
        let left_out = is_left_out.then_some(Seen::Object(ball));
        (renderer, scene, left_out)
    };
    let average = |colors: &[Vec3]| colors.iter().sum::<Vec3>() / colors.len() as f32;

    let (mut renderer, mut scene, left_out) = open();
    let mut live = renderer.new_live_picture(size, camera).unwrap();
    live.leave_out(left_out.as_slice());
    let mut shown = Vec::new();
    let start = std::time::Instant::now();
    while shown
        .last()
        .is_none_or(|(_, is_provisional)| *is_provisional)
    {
        assert!(start.elapsed().as_secs() < 60, "{shown:?}");
        let budget = live.usual_budget(&scene);
        live.advance(&mut renderer, &mut scene, budget).unwrap();
        let everything = wgpu::PollType::wait_indefinitely();
        test_gpu().device.poll(everything).unwrap();
        if let Some((best, colors)) = live_colors(&live) {
            shown.push((average(&colors), best.is_provisional()));
        }
    }
    // It is red for as long as the picture says that it may be, and no longer.
    let ((last, _), provisional) = shown.split_last().unwrap();
    let is_red = |(color, _): &&(Vec3, bool)| color.abs_diff_eq(Vec3::X, 0.01);
    let mut others = provisional.iter().skip_while(is_red);
    // The program that knows how glass colors light may come later than the one for glass. Until
    // then, it is clear. And skin has its color before light can get below it.
    let takes_two = settings.transmission_depth > 0.0 || settings.subsurface_weight > 0.0;
    assert!(
        others.all(|(color, _)| takes_two && color.y > 0.9),
        "{provisional:?}"
    );
    assert!(!provisional.is_empty() && last.y > 0.9, "{last}");

    let (mut renderer, mut scene, left_out) = open();
    let mut picture = renderer.new_picture(size, camera).unwrap();
    picture.leave_out(left_out.as_slice());
    renderer.finish(&mut scene, &mut picture, 16).unwrap();
    assert!(!picture.is_provisional() && average(&picture.read_color().unwrap()).y > 0.9);
}

/// Integrate the BSDF using uniform directions as well. Sampling a wrong
/// density and dividing it out could otherwise hide an energy error.
#[test]
fn hair_scattering_integrates_to_one() {
    const SEEDS: usize = 128;
    let views = [view(0.), view(50.), view(80.), vec3(0.6, 0.48, 0.64)];
    let questions: Vec<_> = views
        .iter()
        .flat_map(|&view| {
            (0..SEEDS as u32).map(move |seed| Question {
                settings: OpenPbr::default().numbers(),
                view,
                seed,
                ..Zeroable::zeroed()
            })
        })
        .collect();
    let answers = light_from_everywhere(Kind::Hair, &questions);
    for (v, group) in views.iter().zip(answers.chunks(SEEDS)) {
        let eval = group.iter().map(|a| a.evaluated).sum::<Vec3>() / SEEDS as f32;
        let pdf = group.iter().map(|a| a.density).sum::<f32>() / SEEDS as f32;
        // Uniform quadrature resolves the narrow transmitted lobe more
        // slowly than importance sampling it, especially along the strand.
        assert!(eval.abs_diff_eq(Vec3::ONE, 0.005), "{v}: {eval}");
        assert!((pdf - 1.).abs() < 0.005, "{v}: {pdf}");
        for a in group {
            assert!(a.chosen.abs_diff_eq(Vec3::ONE, 2e-6), "{v}: {}", a.chosen);
        }
    }
}

/// The two sides of a leaf can have different colors. Mixing scales both
/// reflection and transmission, adding keeps both at full strength.
#[test]
fn diffuse_light_through_a_sheet_is_independent_of_its_front() {
    use crate::scene::known::received;
    use crate::{Setting, Step};
    let mut renderer = renderer(RaySearch::Software);
    let shot = Shot {
        size: uvec2(32, 16),
        ..floor_shot()
    };
    let red = vec3(0.6, 0.1, 0.);
    let green = vec3(0., 0.5, 0.2);
    for weight in [0., 0.25, 1.] {
        let mut material = Material::matte(red);
        let blue = (1. - weight) * Vec3::Z;
        let net = &mut material.network;
        let w = net.add(Step::value(weight));
        net.set(Setting::ScatteringWeight, w);
        let r = net.add(Step::color(blue));
        net.set(Setting::DiffuseReflection, r);
        let t = net.add(Step::color(green));
        net.set(Setting::DiffuseTransmission, t);
        let front = weight * red + blue;
        for (direction, expected) in [(Vec3::Y, green), (-Vec3::Y, front)] {
            let mut scene = renderer.new_scene().unwrap();
            add(&mut scene, &floor(), material.clone(), DAffine3::IDENTITY);
            let sun = LightForm::Sun {
                direction,
                angle: 0.05,
            };
            let flux = received(&sun, DVec3::ZERO, -direction.as_dvec3()) as f32;
            scene
                .add_light(unseen(sun, Vec3::splat(PI / flux)))
                .unwrap();
            let (colors, _) = shot.draw(&mut renderer, &mut scene, 4, 32);
            let mean = colors.iter().sum::<Vec3>() / colors.len() as f32;
            // One small disk sampled across a 32 x 16 patch. Projection varies
            // by at most 0.00032 across the disk, plus single precision rounding.
            assert!(
                mean.abs_diff_eq(expected, 0.001),
                "{direction} {weight}: {mean} vs {expected}"
            );
        }
        let mut scene = renderer.new_scene().unwrap();
        add(&mut scene, &floor(), material, DAffine3::IDENTITY);
        scene.set_sky(Sky::even(Vec3::ONE)).unwrap();
        let (colors, _) = shot.draw(&mut renderer, &mut scene, 4, 256);
        let mean = colors.iter().sum::<Vec3>() / colors.len() as f32;
        // A mixture sample picks one of three colors. The mean over 131k
        // samples must recover their sum, including overlap on the front.
        assert!(
            mean.abs_diff_eq(front + green, 0.004),
            "{weight}: {mean} vs {}",
            front + green
        );
    }
}
