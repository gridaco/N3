//! Where in the picture things show up, and how soft their edges are.
//!
//! A white card stands straight in front of the camera, under an even sky that the camera
//! does not see. Samples that land on the card find one, and all others find nothing. So a
//! pixel is as bright as the share of its samples that land on the card.

use super::*;

const SIZE: UVec2 = uvec2(16, 12);

/// The card's edges in the picture, in pixels from the upper left corner.
const LOW: Vec2 = vec2(3.2, 2.0);
const HIGH: Vec2 = vec2(9.0, 8.4);

/// How far away the card is, in meters.
const AWAY: f32 = 4.0;

const PROJECTIONS: [Projection; 2] = [Projection::Perspective, Projection::Parallel];

/// A camera somewhere in the world that looks past its own middle, and the card.
fn camera_and_card(renderer: &Renderer, projection: Projection) -> (Camera, Scene) {
    let place = DAffine3::from_translation(dvec3(5.0, -3.0, 7.0));
    let camera = Camera {
        window_low: vec2(-0.2, -0.35),
        window_high: vec2(0.6, 0.13),
        ..Camera::centered(place * DAffine3::from_rotation_y(0.8), projection, 1.0, 1.0)
    };
    let corner = |x: f32, y: f32| {
        let share = vec2(x, y) / SIZE.as_vec2();
        let share = vec2(share.x, 1.0 - share.y);
        let seen = camera.window_low + share * (camera.window_high - camera.window_low);
        let there = match projection {
            Projection::Perspective => AWAY * seen,
            Projection::Parallel => seen,
        };
        let there = there.extend(-AWAY).as_dvec3();
        camera.to_world.transform_point3(there).as_vec3()
    };
    let points = vec![
        corner(LOW.x, HIGH.y),
        corner(HIGH.x, HIGH.y),
        corner(HIGH.x, LOW.y),
        corner(LOW.x, LOW.y),
    ];
    let card = (points, vec![[0, 1, 2], [0, 2, 3]]);
    let mut scene = scene_with(renderer, &card, None, Vec3::ONE, DAffine3::IDENTITY);
    let sky = Sky {
        light: Vec3::ONE,
        backdrop: Vec3::ZERO,
    };
    scene.set_sky(sky).unwrap();
    (camera, scene)
}

fn draw(
    renderer: &mut Renderer,
    scene: &mut Scene,
    camera: Camera,
    samples: u32,
) -> (Vec<Vec3>, Vec<FirstHit>) {
    let mut picture = renderer.new_picture(SIZE, camera).unwrap();
    picture.set_bounces(0);
    renderer.finish(scene, &mut picture, samples).unwrap();
    let colors = picture.read_color().unwrap();
    (colors, picture.read_first_hits().unwrap())
}

#[test]
fn edges_are_in_their_place_and_as_soft_as_the_filter() {
    // How far samples land from the middle of their pixel. One is as likely as the other.
    let steps = filter::table();
    let share_between = |low: f32, high: f32, middle: f32| {
        let places = steps.iter().map(|step| middle + step);
        let inside = places.filter(|place| (low..high).contains(place)).count();
        inside as f32 / steps.len() as f32
    };
    let mut renderer = renderer(RaySearch::Software);
    for projection in PROJECTIONS {
        let (camera, mut scene) = camera_and_card(&renderer, projection);
        let (colors, hits) = draw(&mut renderer, &mut scene, camera, 256);
        for (i, (color, hit)) in colors.iter().zip(&hits).enumerate() {
            let pixel = uvec2(i as u32 % SIZE.x, i as u32 / SIZE.x);
            let middle = pixel.as_vec2() + 0.5;
            let on_card = middle.cmpgt(LOW).all() && middle.cmplt(HIGH).all();
            assert_eq!(hit.seen.is_some(), on_card, "{projection:?}, {pixel}");
            let right =
                share_between(LOW.x, HIGH.x, middle.x) * share_between(LOW.y, HIGH.y, middle.y);
            // That is five of 256 samples. They are spread so evenly that about one is on the
            // wrong side of an edge, and two or three are at a corner.
            let off = (color.x - right).abs();
            assert!(off < 0.02, "{projection:?}, {pixel}: {color}, not {right}");
        }
    }
}

/// Near and far are measured straight ahead. Along its line of sight, the card's lower right
/// corner is 20 centimeters farther away than that.
#[test]
fn only_what_is_between_near_and_far_is_seen() {
    let mut renderer = renderer(RaySearch::Software);
    for projection in PROJECTIONS {
        let (camera, mut scene) = camera_and_card(&renderer, projection);
        let everything = draw(&mut renderer, &mut scene, camera, 4);
        for (near, far, is_seen) in [
            (AWAY - 0.01, AWAY + 0.01, true),
            (AWAY + 0.01, f32::INFINITY, false),
            (0.0, AWAY - 0.01, false),
        ] {
            let camera = Camera {
                near,
                far,
                ..camera
            };
            let (colors, hits) = draw(&mut renderer, &mut scene, camera, 4);
            if is_seen {
                assert!((colors, hits) == everything, "{camera:?}");
            } else {
                assert_eq!(largest_error(&colors, Vec3::ZERO), 0.0, "{camera:?}");
                assert!(hits.iter().all(|hit| hit.seen.is_none()), "{camera:?}");
            }
        }
    }
}
