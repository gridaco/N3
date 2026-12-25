//! Coats and skins, and normals that lean.

use std::f32::consts::PI;

use super::floor::floor;
use super::lights::unseen;
use super::materials::{add, made_of};
use super::*;
use crate::{Light, LightForm, OpenPbr, Setting, Step};

/// A direction above the floor. It leans towards +Z, where the camera is, by so many degrees.
/// More than a right angle is below the floor.
fn leaning(degrees: f32) -> Vec3 {
    let (sine, cosine) = degrees.to_radians().sin_cos();
    vec3(0.0, cosine, sine)
}

/// How bright the middle of a floor looks on average, to a camera at this angle.
fn seen_from(degrees: f32, renderer: &mut Renderer, scene: &mut Scene, samples: u32) -> Vec3 {
    let shot = Shot {
        eye: 5.0 * leaning(degrees).as_dvec3(),
        target: DVec3::ZERO,
        half_width: 0.002,
        size: uvec2(16, 16),
    };
    let (colors, _) = shot.draw(renderer, scene, 4, samples);
    colors.iter().sum::<Vec3>() / colors.len() as f32
}

/// A floor and a sky that is evenly white.
fn white_scene(renderer: &Renderer, material: Material) -> Scene {
    let mut scene = renderer.new_scene().unwrap();
    scene.set_sky(Sky::even(Vec3::ONE)).unwrap();
    add(&mut scene, &floor(), material, DAffine3::IDENTITY);
    scene
}

/// A round part of the sky, `width` radians wide. What faces it gets as much light as from a
/// whole white sky.
fn sun(towards: Vec3, width: f32) -> Light {
    let form = LightForm::Sun {
        direction: -towards,
        angle: width,
    };
    unseen(form, Vec3::splat((width / 2.0).sin().powi(-2)))
}

/// A material whose base and coat have normals of their own.
fn bumpy(settings: OpenPbr, base: Vec3, coat: Vec3) -> Material {
    let mut material = made_of(settings);
    let network = &mut material.network;
    for (setting, normal) in [(Setting::Normal, base), (Setting::CoatNormal, coat)] {
        let normal = network.add(Step::color(normal));
        network.set(setting, normal);
    }
    material
}

/// A matte base with a coat over it. Each has its own normal.
fn coated(color: Vec3, base: Vec3, (weight, roughness, coat): (f32, f32, Vec3)) -> Material {
    let settings = OpenPbr {
        coat_weight: weight,
        coat_roughness: roughness,
        ..Material::matte(color).settings
    };
    bumpy(settings, base, coat)
}

/// How far the normal of a mirror leans if it should lean by so many degrees, away from the
/// camera. Much further, and the camera would see what is below the floor. Cycles stops where
/// the mirror shows what is a hundredth above it.
fn lifted(lean: f32, camera: f32) -> f32 {
    let horizon = 0.01_f32.acos().to_degrees();
    lean.max((camera - horizon) / 2.0)
}

/// The share of light that clear lacquer reflects at an angle, by Fresnel's formulas.
fn fresnel(degrees: f32, ior: f32) -> f32 {
    let angle = degrees.to_radians();
    let (outside, inside) = (angle.cos(), (angle.sin() / ior).asin().cos());
    let across = (outside - ior * inside) / (outside + ior * inside);
    let along = (inside - ior * outside) / (inside + ior * outside);
    (across * across + along * along) / 2.0
}

/// A smooth coat is a mirror, whatever the base below it looks like: scratched metal and carbon
/// under clear lacquer are like that. The other way round, the coat may have bumps of its own.
#[test]
fn a_coat_shines_by_its_own_normal() {
    for search in searches() {
        let mut renderer = renderer(search);
        // From below, an opaque floor looks the same.
        for angle in [20.0, 50.0, 65.0, 130.0] {
            for (base, coat) in [
                (0.0, 0.0),
                (45.0, 0.0),
                (-45.0, 0.0),
                (0.0, 15.0),
                (0.0, -15.0),
            ] {
                let lacquer = (1.0, 0.0, leaning(coat));
                let material = coated(Vec3::ZERO, leaning(base), lacquer);
                let mut scene = white_scene(&renderer, material);
                let ours = seen_from(angle, &mut renderer, &mut scene, 256);
                let normal = if angle < 90.0 {
                    lifted(coat, angle)
                } else {
                    coat + 180.0
                };
                let right = fresnel(angle - normal, 1.6);
                assert!(
                    ours.abs_diff_eq(Vec3::splat(right), 0.002),
                    "{search:?}, seen at {angle}, base at {base}, coat at {coat}: {ours}, not {right}"
                );
            }
        }
    }
}

/// A coat that is hardly there takes nothing away from the base, however far its normal leans.
#[test]
fn a_base_gets_all_the_light_above_it() {
    let color = vec3(0.8, 0.5, 0.2);
    for search in searches() {
        let mut renderer = renderer(search);
        let hardly = (1e-3, 0.0, leaning(-60.0));
        let mut scene = white_scene(&renderer, coated(color, Vec3::Y, hardly));
        let ours = seen_from(20.0, &mut renderer, &mut scene, 64);
        assert!(ours.abs_diff_eq(color, 0.003), "{search:?}: {ours}");
    }
}

/// A bump in the coat can point so far to the side that it would mirror what is below the floor.
#[test]
fn light_does_not_get_below_a_floor_through_its_coat() {
    // A coat that leans back by 45 degrees would mirror a line of sight at 30 degrees to there.
    let lamp = LightForm::Ball {
        center: -5.0 * leaning(60.0).as_dvec3(),
        radius: 1.0,
    };
    for search in searches() {
        let mut renderer = renderer(search);
        for roughness in [0.0, 0.3] {
            let bumpy = (1.0, roughness, leaning(-45.0));
            let mut scene = white_scene(&renderer, coated(Vec3::ZERO, Vec3::Y, bumpy));
            scene.set_sky(Sky::default()).unwrap();
            scene.add_light(unseen(lamp, Vec3::ONE)).unwrap();
            let ours = seen_from(30.0, &mut renderer, &mut scene, 64);
            assert_eq!(ours, Vec3::ZERO, "{search:?}, {roughness} rough");
        }
    }
}

/// Skin has the color of skin, also if no light gets into it. Metal has no skin.
#[test]
fn skin_has_a_color_of_its_own() {
    let skin = OpenPbr {
        subsurface_radius: 0.0,
        base_weight: 0.5,
        base_color: vec3(0.2, 0.4, 1.0),
        subsurface_weight: 1.0,
        subsurface_color: vec3(0.8, 0.5, 0.2),
        specular_weight: 0.0,
        ..Default::default()
    };
    let half = OpenPbr {
        subsurface_weight: 0.5,
        ..skin
    };
    // Seen from straight above, smooth metal reflects exactly its color.
    let gold = OpenPbr {
        base_color: vec3(1.0, 0.6, 0.1),
        base_metalness: 1.0,
        specular_roughness: 0.0,
        subsurface_weight: 1.0,
        subsurface_color: Vec3::Z,
        ..Default::default()
    };
    let cases = [
        (skin, skin.subsurface_color),
        (half, (0.5 * skin.base_color + skin.subsurface_color) / 2.0),
        (gold, gold.base_color),
    ];
    let mut renderer = renderer(RaySearch::Software);
    for (settings, right) in cases {
        let mut scene = white_scene(&renderer, made_of(settings));
        let ours = seen_from(0.01, &mut renderer, &mut scene, 16);
        assert!(
            ours.abs_diff_eq(right, 0.002),
            "{ours}, not {right}: {settings:?}"
        );
    }
}

/// What gets into a leaf comes out on both sides, and the anisotropy says how much on which.
#[test]
fn a_leaf_glows_against_the_light() {
    let leaf = OpenPbr {
        base_weight: 0.5,
        base_color: vec3(0.2, 0.4, 1.0),
        subsurface_weight: 0.5,
        subsurface_color: vec3(0.8, 0.5, 0.2),
        subsurface_scatter_anisotropy: 0.5,
        specular_weight: 0.0,
        geometry_thin_walled: true,
        ..Default::default()
    };
    let skin = 0.5 * leaf.subsurface_color;
    let front = 0.25 * leaf.base_color + 0.25 * skin;
    let behind = 0.75 * skin;
    let mut renderer = renderer(RaySearch::Software);
    let mut scene = white_scene(&renderer, made_of(leaf));
    scene.set_sky(Sky::default()).unwrap();
    scene.add_light(sun(Vec3::Y, 0.1)).unwrap();
    for (angle, right) in [
        (0.01, front),
        (30.0, front),
        (150.0, behind),
        (179.99, behind),
    ] {
        let ours = seen_from(angle, &mut renderer, &mut scene, 64);
        assert!(
            ours.abs_diff_eq(right, 0.005),
            "from {angle}: {ours}, not {right}"
        );
    }
}

/// A floor in the dark whose normals lean.
fn leaning_floor(renderer: &Renderer, settings: OpenPbr, normal: Vec3) -> Scene {
    let mut scene = white_scene(renderer, bumpy(settings, normal, normal));
    scene.set_sky(Sky::default()).unwrap();
    scene
}

/// Something matte, and the same with a trace of metal, which leaves it to Adobe's code.
fn matte_for_both_programs(color: Vec3) -> [OpenPbr; 2] {
    let matte = Material::matte(color).settings;
    let hardly_metal = OpenPbr {
        base_metalness: 1e-6,
        ..matte
    };
    [matte, hardly_metal]
}

/// Networks have normals that point outside. A floor without an inside still looks the same from
/// below, when the light comes from there as well.
#[test]
fn bumps_look_the_same_from_behind() {
    let color = vec3(0.8, 0.5, 0.2);
    let right = 20_f32.to_radians().cos() * color;
    let mut renderer = renderer(RaySearch::Software);
    for settings in matte_for_both_programs(color) {
        let mut scene = leaning_floor(&renderer, settings, leaning(30.0));
        let light = scene.add_light(sun(Vec3::Y, 0.1)).unwrap();
        for (from, eye) in [(50.0, 10.0), (230.0, 190.0)] {
            scene.set_light(light, sun(leaning(from), 0.1)).unwrap();
            let ours = seen_from(eye, &mut renderer, &mut scene, 64);
            assert!(
                ours.abs_diff_eq(right, 0.002),
                "from {eye}: {ours}, not {right}: {settings:?}"
            );
        }
    }
}

/// What is matte has nothing to mirror. It looks the same from everywhere, even where its normal
/// points away from the camera.
#[test]
fn matte_parts_keep_their_normal() {
    let color = vec3(0.8, 0.5, 0.2);
    let [matte, hardly_metal] = matte_for_both_programs(color);
    // Adobe's code lets too much light through rough leaves.
    let smooth_leaf = OpenPbr {
        subsurface_weight: 1.0,
        subsurface_color: color,
        specular_roughness: 0.0,
        geometry_thin_walled: true,
        ..matte
    };
    // Light comes evenly from one side of the floor, and what leans gets less of it.
    let right = (1.0 + 45_f32.to_radians().cos()) / 2.0 * color;
    let mut renderer = renderer(RaySearch::Software);
    for (settings, from_above, from_below) in [
        (matte, 1.0, 0.0),
        (hardly_metal, 1.0, 0.0),
        (smooth_leaf, 0.5, 0.5),
    ] {
        let mut scene = leaning_floor(&renderer, settings, leaning(-45.0));
        let light = scene.add_light(sun(Vec3::Y, PI)).unwrap();
        for (side, share) in [(Vec3::Y, from_above), (Vec3::NEG_Y, from_below)] {
            scene.set_light(light, sun(side, PI)).unwrap();
            let ours = seen_from(80.0, &mut renderer, &mut scene, 256);
            // Where nothing should get through, it has to be nothing at all.
            assert!(
                ours.abs_diff_eq(share * right, 0.005 * share),
                "from {side}: {ours}, not {}: {settings:?}",
                share * right
            );
        }
    }
}

/// Under a white sky, white things look white, also where they have bumps. A mirror would be
/// black where it shows what is below the floor, and from the side everything smooth is a mirror.
#[test]
fn white_bumps_have_no_black_spots() {
    let plastic = OpenPbr {
        base_color: Vec3::ONE,
        specular_roughness: 0.0,
        coat_roughness: 0.0,
        ..Default::default()
    };
    let lacquer = OpenPbr {
        specular_weight: 0.0,
        coat_weight: 1.0,
        ..plastic
    };
    let metal = OpenPbr {
        base_metalness: 1.0,
        ..plastic
    };
    let mut renderer = renderer(RaySearch::Software);
    // Metal mirrors everything, like something with a huge index of refraction.
    for (settings, ior) in [(plastic, 1.5), (lacquer, 1.6), (metal, 1e6)] {
        for (camera, lean) in [(80.0, -15.0), (80.0, -60.0), (60.0, -30.0)] {
            let normal = leaning(lean);
            let mut scene = white_scene(&renderer, bumpy(settings, normal, normal));
            let ours = seen_from(camera, &mut renderer, &mut scene, 256).x;
            let mirrored = fresnel(camera - lifted(lean, camera), ior);
            // The matte part leans as well, and nothing comes from below the floor. A bare one
            // would lose more: that light arrives at flat angles, where little of it gets in.
            let matte = (1.0 + lean.to_radians().cos()) / 2.0;
            let least = mirrored + (1.0 - mirrored) * matte;
            assert!(
                ours > least - 0.003 && ours < 1.003,
                "seen at {camera}, leaning by {lean}: {ours}, not {least} or more: {settings:?}"
            );
        }
    }
}

/// A normal that leans too far turns straight towards that of the floor, and no further than it
/// has to. One that mirrors something above the floor stays as it is.
#[test]
fn mirrors_show_what_is_above_the_floor() {
    let metal = OpenPbr {
        base_color: Vec3::ONE,
        base_metalness: 1.0,
        specular_roughness: 0.0,
        ..Default::default()
    };
    let mut renderer = renderer(RaySearch::Software);
    for (camera, normal) in [
        (45.0, leaning(20.0)),
        (45.0, vec3(0.3, 0.9, -0.3)),
        (80.0, leaning(-4.0)),
        // Even what is flat hardly mirrors anything above the floor from here.
        (89.77, Vec3::Y),
        // A mirror is the same from below.
        (45.0, -leaning(20.0)),
        // These lean too far.
        (80.0, leaning(-15.0)),
        (80.0, leaning(-60.0)),
        (80.0, leaning(120.0)),
        (45.0, vec3(0.75, 0.5, -0.43)),
    ] {
        let mirrored = |turned: f32| {
            let normal = normal.lerp(Vec3::Y, turned).normalize();
            (-leaning(camera)).reflect(normal)
        };
        let least = 0.01_f32.min(0.9 * leaning(camera).y);
        let mut steps = (0..=10_000).map(|step| mirrored(step as f32 / 10_000.0));
        let right = steps.find(|direction| direction.y >= least).unwrap();
        // So small that nothing but the right direction meets it.
        let sun = sun(right, 0.007);
        let mut scene = leaning_floor(&renderer, metal, normal);
        scene.add_light(sun).unwrap();
        let ours = seen_from(camera, &mut renderer, &mut scene, 64) / sun.radiance;
        assert!(
            ours.abs_diff_eq(Vec3::ONE, 0.01),
            "seen at {camera}, leaning to {normal}: {ours} of what is at {right}"
        );
    }
}

/// The normal is not only lifted for the one direction that a smooth mirror shows. A rough one
/// looks exactly as if its normal had never leaned further.
#[test]
fn rough_mirrors_are_lifted_as_well() {
    let metal = OpenPbr {
        base_metalness: 1.0,
        specular_roughness: 1.0,
        ..Default::default()
    };
    let mut renderer = renderer(RaySearch::Software);
    let [ours, right] = [-60.0, lifted(-60.0, 80.0)].map(|lean| {
        let mut scene = leaning_floor(&renderer, metal, leaning(lean));
        // From there, light meets the back of the first normal, but not of the lifted one.
        scene.add_light(sun(leaning(60.0), 0.1)).unwrap();
        seen_from(80.0, &mut renderer, &mut scene, 256)
    });
    assert!(right.min_element() > 0.1, "{right}");
    assert!(ours.abs_diff_eq(right, 0.002), "{ours}, not {right}");
}
