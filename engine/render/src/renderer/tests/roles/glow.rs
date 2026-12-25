//! Things that glow, when not everybody sees the same. Points on them are chosen, and rays meet
//! them. Both have to agree about who sees them, and about what is in the way.

use super::super::floor::FloorPicture;
use super::super::glow::{Lit, Ways, at, floor_below, placed, shot, size, square};
use super::*;

const WARM: Vec3 = vec3(1.0, 0.5, 0.2);
const BLUE: Vec3 = vec3(0.1, 0.4, 2.0);

/// What the floor looks like below things that glow.
fn light_of(lit: &[Lit]) -> FloorPicture {
    floor_below(&shot(), lit, false)
}

/// Two squares glow above a floor, and something dark hangs right below one of them. That hides it
/// from the floor if matte things see it, and also if it only throws a shadow.
#[test]
fn what_matte_things_see_or_what_throws_a_shadow_hides_glow() {
    let left = at(-0.85, 0.8, 0.0) * size(1.5, 1.0, 1.5);
    let right = at(0.85, 0.8, 0.0) * size(1.5, 1.0, 1.5);
    let below_left = at(-0.85, 0.799, 0.0) * size(1.6, 1.0, 1.6);
    let of_right = placed(&square(), right, BLUE);
    let of_both = [placed(&square(), left, WARM), of_right.clone()].concat();
    let [of_right, of_both] = [of_right, of_both].map(|lit| light_of(&lit));
    let hides = Rays::MATTE | Rays::SHADOW;
    for search in searches() {
        let mut ways = Ways::new(search);
        for rays in [Rays::MATTE, Rays::SHADOW, hides, !hides] {
            let expected = if rays.intersects(hides) {
                &of_right
            } else {
                &of_both
            };
            ways.check(&format!("{rays:?}"), expected, 1024, |scene| {
                let black = add(scene, &square(), glowing(Vec3::ZERO, 1.0), below_left);
                scene.set_role(black, seen_by(rays)).unwrap();
                vec![
                    black,
                    add(scene, &square(), glowing(WARM, 1.0), left),
                    add(scene, &square(), glowing(BLUE, 1.0), right),
                ]
            });
        }
    }
}

/// Of two things that glow in the same place, the one in front gives all of its light, and the one
/// below it only what gets through.
#[test]
fn glow_comes_through_what_is_in_front_of_it() {
    let place = at(0.0, 0.8, 0.0) * size(2.0, 1.0, 1.5);
    let light = |color| light_of(&placed(&square(), place, color));
    let mut ways = Ways::new(RaySearch::Software);
    for (warm_order, expected) in [(1, 0.3 * WARM + 0.7 * BLUE), (-1, BLUE)] {
        let name = format!("the warm one has the order {warm_order}");
        ways.check(&name, &light(expected), 1024, |scene| {
            let warm = add(scene, &square(), glowing(WARM, 0.3), place);
            scene.set_role(warm, order(warm_order)).unwrap();
            vec![warm, add(scene, &square(), glowing(BLUE, 1.0), place)]
        });
    }
}

/// Surfaces choose what all their rays can meet. A light card that the camera does not see is as
/// good as a lamp, also one without a shadow. The light of everything else only comes with rays that
/// meet it, and does not come twice.
#[test]
fn only_what_all_surfaces_see_is_chosen() {
    let place = at(0.0, 0.8, 0.0) * size(2.0, 1.0, 1.5);
    let right = light_of(&placed(&square(), place, WARM));
    let hang = |scene: &mut Scene, hidden: Rays, is_chosen: bool| {
        let card = add(scene, &square(), glowing(WARM, 1.0), place);
        scene.set_role(card, seen_by(!hidden)).unwrap();
        let nobody_chooses = scene.demands().glow.is_empty();
        assert_eq!(nobody_chooses, !is_chosen, "{hidden:?}");
        vec![card]
    };
    for search in searches() {
        let mut ways = Ways::new(search);
        for hidden in [Rays::CAMERA, Rays::CAMERA | Rays::SHADOW] {
            let name = format!("hidden from {hidden:?}");
            ways.check(&name, &right, 1024, |scene| hang(scene, hidden, true));
        }
        // From now on all light is as noisy as that which rays meet.
        let [both, _, met] = &mut ways.0[..] else {
            panic!("there are three ways");
        };
        both.1 = met.1;
        ways.0.remove(1);
        for hidden in [Rays::MIRROR, Rays::GLASS] {
            let name = format!("hidden from {hidden:?}");
            ways.check(&name, &right, 1024, |scene| hang(scene, hidden, false));
        }
        let mut scene = renderer(search).new_scene().unwrap();
        hang(&mut scene, Rays::MATTE, false);
    }
}

/// A surface in the light of a square that glows, and a black cover before that.
struct Covered {
    surface: Material,
    /// The square is above the surface, or below it.
    side: f64,
}

impl Covered {
    fn draw(&self, renderer: &mut Renderer, cover_seen_by: Rays, samples: u32) -> Vec<Vec3> {
        let mut scene = renderer.new_scene().unwrap();
        let wide = size(4.0, 4.0, 1.0);
        add(&mut scene, &sheet(), self.surface.clone(), wide);
        // Beside the middle, and hidden from the camera, so that all light comes from the surface.
        let light = at(0.5, 0.2, self.side);
        let square = add(&mut scene, &sheet(), glowing(Vec3::ONE, 1.0), light);
        scene.set_role(square, seen_by(!Rays::CAMERA)).unwrap();
        let before = at(0.5, 0.2, 0.99 * self.side) * size(1.1, 1.1, 1.0);
        let cover = add(&mut scene, &sheet(), glowing(Vec3::ZERO, 1.0), before);
        let rays = cover_seen_by - Rays::CAMERA;
        scene.set_role(cover, seen_by(rays)).unwrap();
        SHOT.draw(renderer, &mut scene, 0, samples).0
    }
}

/// Each surface sends out one kind of ray, whether these look for a point on something that glows
/// or only happen to meet it. What such rays do not see never changes its light, and what they see
/// takes all of it away.
#[test]
fn whoever_chooses_glow_sees_the_same_as_whoever_meets_it() {
    let rough = OpenPbr {
        base_metalness: 1.0,
        base_color: Vec3::ONE,
        specular_roughness: 0.6,
        ..Default::default()
    };
    let frosted = OpenPbr {
        transmission_weight: 1.0,
        specular_roughness: 0.6,
        geometry_thin_walled: true,
        ..Default::default()
    };
    let leaf = OpenPbr {
        subsurface_weight: 1.0,
        subsurface_color: Vec3::ONE,
        specular_weight: 0.0,
        geometry_thin_walled: true,
        ..Default::default()
    };
    let felt = OpenPbr {
        base_weight: 0.0,
        specular_weight: 0.0,
        fuzz_weight: 1.0,
        ..Default::default()
    };
    let from_matte = &[Rays::MATTE, Rays::SHADOW][..];
    let stages = [
        (
            "something matte",
            Material::matte(Vec3::ONE),
            1.0,
            from_matte,
        ),
        ("felt", made_of(felt), 1.0, from_matte),
        ("a leaf", made_of(leaf), -1.0, from_matte),
        ("rough metal", made_of(rough), 1.0, &[Rays::MIRROR]),
        ("a frosted pane", made_of(frosted), -1.0, &[Rays::GLASS]),
    ];
    for way in [Way::Both, Way::Chosen, Way::Met] {
        let mut renderer = renderer_that_finds(way, RaySearch::Software);
        for (name, surface, side, rays) in stages.clone() {
            let stage = Covered { surface, side };
            let mut draw = |seen_by| stage.draw(&mut renderer, seen_by, 16);
            let light = draw(Rays::empty());
            let sum: Vec3 = light.iter().sum();
            assert!(sum.min_element() > 0.1, "{name}, {way:?}: {sum}");
            let mut others = Rays::all();
            for rays in rays {
                others -= *rays;
                let left = draw(*rays);
                let is_dark = left.iter().all(|color| *color == Vec3::ZERO);
                assert!(is_dark, "{name}, {way:?}: {rays:?} should see the cover");
            }
            assert!(
                draw(others) == light,
                "{name}, {way:?}: nobody sees the cover"
            );
        }
    }
}

/// Plastic is matte below and mirrors above. A ray to a point that was chosen is of one kind only,
/// but on average it brings to each part what that part sends on.
#[test]
fn glow_comes_to_both_parts_of_a_glossy_surface() {
    let surface = made_of(OpenPbr {
        base_color: Vec3::splat(0.2),
        specular_roughness: 0.5,
        ..Default::default()
    });
    let stage = Covered { surface, side: 1.0 };
    let mean = |colors: Vec<Vec3>| colors.iter().map(|c| c.x).sum::<f32>() / colors.len() as f32;
    let parts = [Way::Both, Way::Chosen, Way::Met].map(|way| {
        let mut renderer = renderer_that_finds(way, RaySearch::Software);
        let mut draw = |rays| mean(stage.draw(&mut renderer, rays, 4096));
        let light = draw(Rays::empty());
        let [mirrored, matte] = [Rays::MATTE, Rays::MIRROR].map(&mut draw);
        let sum = mirrored + matte;
        assert!(
            (sum / light - 1.0).abs() < 1e-4,
            "{way:?}: {sum}, not {light}"
        );
        [mirrored, matte]
    });
    // A path is of the kind of the part that chose its direction. Adobe's code does not choose quite
    // as often as it should, and makes up for that with all parts together.
    let [_, chosen, met] = parts;
    for (chosen, met) in chosen.into_iter().zip(met) {
        assert!((chosen / met - 1.0).abs() < 0.04, "{parts:?}");
    }
}
