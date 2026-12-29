//! What the camera looks through although it is there.

use std::f64::consts::FRAC_PI_2;

use glam::Vec4;

use super::artwork::camera;
use super::holes::{glowing, sheet};
use super::lights::seen;
use super::materials::{add, made_of};
use super::*;
use crate::{LightForm, LightId, ObjectId, OpenPbr, Rays, Role, Seen};

const SIZE: UVec2 = uvec2(48, 48);

fn at(x: f64, y: f64, z: f64) -> DAffine3 {
    DAffine3::from_translation(dvec3(x, y, z))
}

struct Room {
    scene: Scene,
    card: ObjectId,
    ball: ObjectId,
    veil: ObjectId,
    lamp: LightId,
    sun: LightId,
}

/// A floor and a mirror, and things in front of them that light up others and throw shadows.
fn room(renderer: &Renderer) -> Room {
    let mut scene = renderer.new_scene().unwrap();
    let sky = Sky {
        light: vec3(0.1, 0.2, 0.3),
        backdrop: None,
    };
    scene.set_sky(sky).unwrap();
    let wide = DAffine3::from_scale(dvec3(3.0, 3.0, 1.0));
    let mirror = made_of(OpenPbr {
        base_metalness: 1.0,
        specular_roughness: 0.0,
        ..Default::default()
    });
    add(&mut scene, &sheet(), mirror, at(0.8, 0.0, -2.0));
    let floor = at(0.0, -1.2, 0.0) * DAffine3::from_rotation_x(-FRAC_PI_2) * wide;
    add(&mut scene, &sheet(), Material::matte(Vec3::ONE), floor);
    let small = DAffine3::from_scale(DVec3::splat(0.5));
    let card = glowing(vec3(2.0, 0.5, 0.1), 1.0);
    let card = add(&mut scene, &sheet(), card, at(-0.6, 0.2, 0.6) * small);
    let ball = add(
        &mut scene,
        &ball(24),
        Material::default(),
        at(0.4, -0.4, 0.0) * small,
    );
    let veil = glowing(vec3(0.1, 0.5, 2.0), 0.5);
    let veil = add(&mut scene, &sheet(), veil, at(-0.2, 0.5, 1.0) * small);
    let disk = LightForm::Disk {
        center: dvec3(0.9, 1.1, 0.8),
        right: 0.4 * Vec3::NEG_X,
        up: vec3(0.0, 0.3, 0.2),
    };
    let lamp = scene.add_light(seen(disk, Vec3::splat(5.0))).unwrap();
    // Low, so that the camera sees it.
    let sun = LightForm::Sun {
        direction: vec3(0.1, -0.1, 1.0),
        angle: 0.4,
    };
    let sun = scene.add_light(seen(sun, Vec3::splat(3.0))).unwrap();
    Room {
        scene,
        card,
        ball,
        veil,
        lamp,
        sun,
    }
}

/// Everything that a picture knows, to the last bit.
fn draw(renderer: &mut Renderer, scene: &mut Scene, picture: &mut Picture) -> Vec<Vec4> {
    renderer.finish(scene, picture, 8).unwrap();
    assert_eq!(picture.broken_samples(), 0);
    let alphas = picture.read_alpha().unwrap();
    let colors = picture.read_color().unwrap().into_iter().zip(alphas);
    let depths = picture.read_first_hits().unwrap();
    let depths = depths.iter().map(|hit| Vec4::splat(hit.depth));
    colors.map(|(c, a)| c.extend(a)).chain(depths).collect()
}

/// Whether a picture leaves something out or the scene hides it from every camera, the result is
/// the same. So everybody else still sees it.
#[test]
fn leaving_out_is_hiding_for_one_picture() {
    for search in searches() {
        let mut renderer = renderer(search);
        let Room {
            mut scene,
            card,
            ball,
            veil,
            lamp,
            sun,
        } = room(&renderer);
        let mut picture = renderer.new_picture(SIZE, camera()).unwrap();
        let mut other = renderer.new_picture(SIZE, camera()).unwrap();
        let whole = draw(&mut renderer, &mut scene, &mut other);
        let [card, ball, veil] = [card, ball, veil].map(Seen::Object);
        let [lamp, sun] = [lamp, sun].map(Seen::Light);
        let cases: [&[Seen]; 7] = [
            &[card],
            &[ball],
            &[veil],
            &[lamp],
            &[sun],
            &[veil, sun, ball],
            &[lamp, card, ball, veil, sun],
        ];
        for things in cases {
            picture.leave_out(things);
            let left_out = draw(&mut renderer, &mut scene, &mut picture);
            assert_ne!(left_out, whole, "{things:?} cannot be seen anyway");
            // The other picture does not notice.
            assert_eq!(draw(&mut renderer, &mut scene, &mut other), whole);

            for thing in things {
                hide(&mut scene, *thing, true);
            }
            picture.leave_out(&[]);
            let hidden = draw(&mut renderer, &mut scene, &mut picture);
            assert!(left_out == hidden, "{search:?}, {things:?}");
            for thing in things {
                hide(&mut scene, *thing, false);
            }
        }
        // With an empty list, everything is back.
        assert!(draw(&mut renderer, &mut scene, &mut picture) == whole);
    }
}

/// From all cameras.
fn hide(scene: &mut Scene, thing: Seen, is_hidden: bool) {
    match thing {
        Seen::Object(id) => {
            let mut role = Role::default();
            role.seen_by.set(Rays::CAMERA, !is_hidden);
            scene.set_role(id, role).unwrap();
        }
        Seen::Light(id) => {
            let mut light = *scene.light(id).unwrap();
            light.seen_by_camera = !is_hidden;
            scene.set_light(id, light).unwrap();
        }
    }
}

/// A picture that only shows one thing has its whole shape, whatever is in front of it.
#[test]
fn a_covered_thing_can_be_shown_alone() {
    let mut renderer = renderer(RaySearch::Software);
    let Room {
        mut scene,
        card,
        ball: covered,
        lamp,
        ..
    } = room(&renderer);
    let shape = Seen::Object(covered);
    let cover = |scene: &mut Scene, z| {
        add(scene, &sheet(), glowing(Vec3::ONE, 1.0), at(0.4, -0.4, z));
    };
    cover(&mut scene, 0.9);
    let mut picture = renderer.new_picture(SIZE, camera()).unwrap();
    picture.keep_masks(true).unwrap();
    picture.set_bounces(0);
    let mut masks = |scene: &mut Scene, picture: &mut Picture, things: &[Seen]| {
        renderer.finish(scene, picture, 16).unwrap();
        let alphas = picture.read_alpha().unwrap();
        (picture.read_mask(things).unwrap(), alphas)
    };
    let (mask, _) = masks(&mut scene, &mut picture, &[shape]);
    assert!(mask.iter().all(|mask| *mask == 0.0), "nothing covers it");

    picture.show_only(&[shape]);
    let (whole, alphas) = masks(&mut scene, &mut picture, &[shape]);
    assert_eq!(whole, alphas, "there is something else");
    assert_eq!(
        picture.read_visible(UVec2::ZERO, SIZE).unwrap(),
        [shape].into()
    );
    assert!(picture.read_visible(SIZE, SIZE).unwrap().is_empty());
    let hits = picture.read_first_hits().unwrap();
    for (i, hit) in hits.iter().enumerate().step_by(79) {
        let at = uvec2(i as u32 % SIZE.x, i as u32 / SIZE.x);
        let visible = picture.read_visible(at, at + UVec2::ONE).unwrap();
        assert_eq!(visible, hit.seen.into_iter().collect());
    }
    let area = whole.iter().sum::<f32>() * 16.0 / SIZE.element_product() as f32;
    // The ball has a radius of half a meter, and it is not quite round.
    assert!((area - PI * 0.25).abs() < 0.02, "{area}");
    // What comes into the scene later is not shown either.
    cover(&mut scene, 0.8);
    let (later, alphas) = masks(&mut scene, &mut picture, &[shape]);
    assert!(later == whole && alphas == whole);

    // Two of them, and one is a light.
    let two = [Seen::Light(lamp), Seen::Object(card)];
    picture.show_only(&two);
    let (both, alphas) = masks(&mut scene, &mut picture, &two);
    assert_eq!(both, alphas);
    let counts = two.map(|thing| {
        let mask = picture.read_mask(&[thing]).unwrap();
        mask.iter().filter(|mask| **mask > 0.0).count()
    });
    assert!(counts.iter().all(|count| *count > 20), "{counts:?}");
}

/// Close to its middle.
fn color(renderer: &mut Renderer, scene: &mut Scene, picture: &mut Picture) -> Vec3 {
    renderer.finish(scene, picture, 1).unwrap();
    picture.read_color().unwrap()[4 * 2 + 2]
}

/// Names of things that are gone do not hide what comes into their places, and a list stays right
/// while the scene grows.
#[test]
fn what_is_left_out_stays_so_when_others_come_and_go() {
    let mut renderer = renderer(RaySearch::Software);
    let mut scene = renderer.new_scene().unwrap();
    let mut picture = renderer.new_picture(uvec2(4, 4), camera()).unwrap();
    picture.set_place_in_pixel(Some(Vec2::ZERO));
    let place =
        |scene: &mut Scene, color, z| add(scene, &sheet(), glowing(color, 1.0), at(0.0, 0.0, z));
    let red = place(&mut scene, Vec3::X, 0.5);
    place(&mut scene, Vec3::Y, 0.0);
    picture.leave_out(&[Seen::Object(red)]);
    assert_eq!(color(&mut renderer, &mut scene, &mut picture), Vec3::Y);
    let edition = picture.edition();
    picture.leave_out(&[Seen::Object(red), Seen::Object(red)]);
    assert_eq!(picture.edition(), edition, "nothing has changed");

    // Another one gets its place in the table.
    scene.remove_object(red).unwrap();
    let blue = place(&mut scene, Vec3::Z, 0.5);
    assert_eq!(color(&mut renderer, &mut scene, &mut picture), Vec3::Z);
    picture.leave_out(&[Seen::Object(red), Seen::Object(blue)]);
    assert_eq!(color(&mut renderer, &mut scene, &mut picture), Vec3::Y);

    // So many more that the bits of the lights move.
    let many = [0; 100].map(|_| place(&mut scene, Vec3::ONE, 0.3));
    assert_eq!(color(&mut renderer, &mut scene, &mut picture), Vec3::ONE);
    let orange = vec3(1.0, 0.5, 0.0);
    let disk = LightForm::Disk {
        center: dvec3(0.0, 0.0, 1.0),
        right: 3.0 * Vec3::NEG_X,
        up: 3.0 * Vec3::Y,
    };
    let lamp = scene.add_light(seen(disk, orange)).unwrap();
    assert_eq!(color(&mut renderer, &mut scene, &mut picture), orange);
    let mut hidden: Vec<Seen> = many.map(Seen::Object).into();
    hidden.extend([Seen::Object(blue), Seen::Light(lamp)]);
    picture.leave_out(&hidden);
    assert_eq!(color(&mut renderer, &mut scene, &mut picture), Vec3::Y);
    picture.show_only(&[Seen::Object(many[70])]);
    assert_eq!(color(&mut renderer, &mut scene, &mut picture), Vec3::ONE);

    // In another scene the same names mean nothing.
    let mut other = renderer.new_scene().unwrap();
    for _ in 0..102 {
        place(&mut other, Vec3::X, 0.0);
    }
    assert_eq!(color(&mut renderer, &mut other, &mut picture), Vec3::ZERO);
    picture.leave_out(&hidden);
    assert_eq!(color(&mut renderer, &mut other, &mut picture), Vec3::X);
}

/// The first picture of a renderer that leaves something out waits for programs that can do that. The
/// others have all they need.
#[test]
fn a_picture_that_waits_does_not_disturb_others() {
    let mut renderer = renderer(RaySearch::Software);
    let Room {
        mut scene, card, ..
    } = room(&renderer);
    let glass = made_of(OpenPbr {
        transmission_weight: 1.0,
        ..Default::default()
    });
    add(&mut scene, &ball(24), glass, at(0.0, 0.3, 0.5));
    let mut pictures = [(); 2].map(|()| renderer.new_picture(SIZE, camera()).unwrap());
    let [one, other] = &mut pictures;
    renderer.finish(&mut scene, one, 2).unwrap();
    let (edition, version) = (one.edition(), scene.version());

    other.leave_out(&[Seen::Object(card)]);
    let begin = std::time::Instant::now();
    let mut calls = 0;
    while calls == 0 || other.is_provisional() {
        assert!(begin.elapsed().as_secs() < 60);
        for picture in [&mut *other, &mut *one] {
            let budget = std::time::Duration::from_millis(5);
            renderer.advance(&mut scene, picture, budget).unwrap();
        }
        let everything = wgpu::PollType::wait_indefinitely();
        test_gpu().device.poll(everything).unwrap();
        assert!(!one.is_provisional());
        assert_eq!((one.edition(), scene.version()), (edition, version));
        calls += 1;
    }
    assert!(calls > 1, "nobody had to wait");
    renderer.finish(&mut scene, other, 2).unwrap();
    let is_card = |picture: &Picture| {
        let hits = picture.read_first_hits().unwrap();
        hits.iter().any(|hit| hit.seen == Some(Seen::Object(card)))
    };
    assert!(is_card(one) && !is_card(other));
}
