//! Pictures whose right answer is known without any other renderer.

use std::f32::consts::PI;

use glam::{DAffine3, DVec3, UVec2, Vec2, Vec3, dvec3, uvec2, vec2, vec3};

use super::*;
use crate::gpu::testing::{open_gpu, searches, test_gpu};
use crate::scene::arriving;
use crate::{
    BaseColor, FirstHit, Material, Object, Projection, RectangleLight, Seen, Shape, Sky, Values,
};

mod camera;
mod changes;
mod far;
mod limits;
mod numbers;
mod surfaces;

fn renderer(search: RaySearch) -> Renderer {
    let gpu = test_gpu();
    Renderer::new(&gpu.device, &gpu.queue, search).expect("no renderer")
}

/// Points and triangles.
type Mesh = (Vec<Vec3>, Vec<[u32; 3]>);

/// A ball of radius one, made of `around` by `around / 2` faces.
fn ball(around: u32) -> Mesh {
    let rings = around / 2;
    let point = |ring: u32, i: u32| {
        let down = PI * ring as f32 / rings as f32;
        let turn = 2.0 * PI * (i % around) as f32 / around as f32;
        vec3(down.sin() * turn.sin(), down.cos(), down.sin() * turn.cos())
    };
    let points = (0..=rings)
        .flat_map(|ring| (0..around).map(move |i| point(ring, i)))
        .collect();
    let mut triangles = Vec::new();
    for ring in 0..rings {
        for i in 0..around {
            let next = (i + 1) % around;
            let (a, b) = (ring * around + i, ring * around + next);
            let (c, d) = (a + around, b + around);
            if ring > 0 {
                triangles.push([a, c, b]);
            }
            if ring + 1 < rings {
                triangles.push([b, c, d]);
            }
        }
    }
    (points, triangles)
}

/// A box of size one around the origin. The lid, at the top, comes last.
fn cube() -> Mesh {
    let points = (0..8)
        .map(|i| vec3((i & 1) as f32, (i >> 1 & 1) as f32, (i >> 2) as f32) - 0.5)
        .collect();
    let faces = [
        [0, 2, 3, 1],
        [4, 5, 7, 6],
        [0, 1, 5, 4],
        [0, 4, 6, 2],
        [1, 3, 7, 5],
        [2, 6, 7, 3],
    ];
    let triangles = faces.map(|[a, b, c, d]| [[a, b, c], [a, c, d]]).concat();
    (points, triangles)
}

/// A scene with one matte object in it, and no light yet.
fn scene_with(
    renderer: &Renderer,
    (points, triangles): &Mesh,
    normals: Option<Values>,
    color: Vec3,
    to_world: DAffine3,
) -> Scene {
    let mut scene = renderer.new_scene().unwrap();
    let shape = scene
        .add_shape(&Shape {
            points,
            triangles,
            normals,
            colors: None,
        })
        .unwrap();
    let material = scene
        .add_material(Material {
            base_color: BaseColor::Value(color),
        })
        .unwrap();
    scene
        .add_object(Object {
            shape,
            material,
            to_world,
        })
        .unwrap();
    scene
}

/// From where to where a camera looks, and how wide it sees.
struct Shot {
    eye: DVec3,
    target: DVec3,
    half_width: f32,
    size: UVec2,
}

impl Shot {
    fn camera(&self) -> Camera {
        let to_camera = glam::dcamera::rh::view::look_at_affine3(self.eye, self.target, DVec3::Y);
        let aspect = self.size.x as f32 / self.size.y as f32;
        let to_world = to_camera.inverse();
        Camera::centered(to_world, Projection::Perspective, self.half_width, aspect)
    }

    /// Draws the scene and checks that nothing broke on the way.
    fn draw(
        &self,
        renderer: &mut Renderer,
        scene: &mut Scene,
        bounces: u32,
        samples: u32,
    ) -> (Vec<Vec3>, Vec<FirstHit>) {
        let mut picture = renderer.new_picture(self.size, self.camera()).unwrap();
        picture.set_bounces(bounces);
        renderer.finish(scene, &mut picture, samples).unwrap();
        assert_eq!(picture.samples(), samples);
        assert_eq!(picture.broken_samples(), 0);
        (
            picture.read_color().unwrap(),
            picture.read_first_hits().unwrap(),
        )
    }

    fn middle_of(&self, pixel: usize) -> Vec2 {
        let pixel = pixel as u32;
        uvec2(pixel % self.size.x, pixel / self.size.x).as_vec2() + 0.5
    }

    /// The direction seen at a place in the picture, one meter straight ahead.
    fn ahead(&self, place: Vec2) -> DVec3 {
        let camera = self.camera();
        let share = 2.0 * place / self.size.as_vec2() - 1.0;
        let window = camera.window_high * vec2(share.x, -share.y);
        camera
            .to_world
            .transform_vector3(window.extend(-1.0).as_dvec3())
    }
}

fn largest_error(colors: &[Vec3], right: Vec3) -> f32 {
    colors
        .iter()
        .map(|color| (color - right).abs().max_element())
        .fold(0.0, f32::max)
}

/// A ball that reflects all light under an even sky cannot be seen. If it shows, light is
/// lost or made up.
#[test]
fn a_white_ball_vanishes() {
    let mesh = ball(96);
    let shot = Shot {
        eye: dvec3(0.0, 0.0, 7.0),
        target: DVec3::ZERO,
        half_width: 0.36,
        size: uvec2(320, 180),
    };
    for search in searches() {
        for smooth in [false, true] {
            let mut renderer = renderer(search);
            let normals = smooth.then_some(Values::Points(&mesh.0));
            let mut scene = scene_with(&renderer, &mesh, normals, Vec3::ONE, DAffine3::IDENTITY);
            scene.set_sky(Sky::even(Vec3::splat(0.5))).unwrap();
            let (colors, hits) = shot.draw(&mut renderer, &mut scene, 16, 16);
            let on_ball = hits.iter().filter(|hit| hit.seen.is_some()).count();
            assert!(on_ball > 8_000, "the ball covers only {on_ball} pixels");
            let error = largest_error(&colors, Vec3::splat(0.5));
            // Directions that point below a flat triangle but above its smooth normal are
            // lost. Cycles loses them as well.
            let allowed = if smooth { 0.04 } else { 1e-6 };
            assert!(
                error <= allowed,
                "{search:?}, smooth {smooth}: off by {error}"
            );
        }
    }
}

/// White walls that see each other hand light around without losing any, so an open white
/// box vanishes like the ball. Its light needs many bounces to get out.
#[test]
fn an_open_white_box_vanishes() {
    let mut mesh = cube();
    let lid = mesh.1.len() - 2;
    mesh.1.truncate(lid);
    let shot = Shot {
        eye: dvec3(0.4, 2.0, 0.9),
        target: DVec3::ZERO,
        half_width: 0.4,
        size: uvec2(64, 64),
    };
    for search in searches() {
        let mut renderer = renderer(search);
        let mut scene = scene_with(&renderer, &mesh, None, Vec3::ONE, DAffine3::IDENTITY);
        scene.set_sky(Sky::even(Vec3::splat(0.5))).unwrap();
        // At every surface about four of five paths stay inside.
        let (colors, _) = shot.draw(&mut renderer, &mut scene, 100, 16);
        let error = largest_error(&colors, Vec3::splat(0.5));
        assert!(error < 1e-6, "{search:?}: off by {error}");
    }
}

/// The sky must not reach the inside of a closed box, however far from the origin it is.
#[test]
fn a_closed_box_is_dark() {
    let mesh = cube();
    let turned = DAffine3::from_rotation_y(0.3) * DAffine3::from_rotation_x(0.5);
    for search in searches() {
        for (away, side) in [(0.0, 1.0), (1e6, 1.0), (1e4, 50.0), (0.0, 0.001)] {
            let mut renderer = renderer(search);
            let center = dvec3(away, -0.7 * away, 0.4 * away);
            let to_world = DAffine3::from_translation(center)
                * turned
                * DAffine3::from_scale(DVec3::splat(side));
            let mut scene = scene_with(&renderer, &mesh, None, Vec3::ONE, to_world);
            scene.set_sky(Sky::even(Vec3::ONE)).unwrap();
            let shot = Shot {
                eye: center + side * dvec3(0.1, 0.05, 0.2),
                target: center - side * DVec3::Z,
                half_width: 1.2,
                size: uvec2(128, 128),
            };
            let (colors, _) = shot.draw(&mut renderer, &mut scene, 8, 16);
            let lit = colors.iter().filter(|color| **color != Vec3::ZERO).count();
            assert_eq!(
                lit, 0,
                "{search:?}: light leaks into a {side} m box at {center}"
            );
        }
    }
}

/// A sky can light a scene without being seen.
#[test]
fn the_backdrop_is_only_for_the_camera() {
    let shot = Shot {
        eye: dvec3(0.0, 0.0, 7.0),
        target: DVec3::ZERO,
        half_width: 0.2,
        size: uvec2(32, 32),
    };
    for search in searches() {
        let mut renderer = renderer(search);
        let mut scene = scene_with(&renderer, &ball(64), None, Vec3::ONE, DAffine3::IDENTITY);
        let backdrop = vec3(0.0, 0.1, 0.2);
        scene
            .set_sky(Sky {
                light: Vec3::splat(0.5),
                backdrop,
            })
            .unwrap();
        let (colors, hits) = shot.draw(&mut renderer, &mut scene, 16, 4);
        assert_eq!((colors[0], hits[0].seen), (backdrop, None));
        let middle = 16 * 32 + 16;
        assert!(hits[middle].seen.is_some());
        assert!((colors[middle] - 0.5).abs().max_element() < 1e-6);
    }
}

/// Side by side lines of sight show everything in its true size, however far away it is.
/// USD promises that a light of one nit gives a pixel value of one.
#[test]
fn a_lamp_is_as_bright_as_it_says_and_hides_what_is_behind() {
    let facing_us = |z: f64, size: f32, radiance: f32, seen_by_camera| RectangleLight {
        center: dvec3(0.0, 0.0, z),
        right: -size * Vec3::X,
        up: size * Vec3::Y,
        radiance: Vec3::splat(radiance),
        seen_by_camera,
    };
    let shot = |eye: f64| Shot {
        eye: dvec3(0.0, 0.0, eye),
        target: dvec3(0.0, 0.0, -5.0),
        half_width: 1.0,
        size: uvec2(16, 16),
    };
    let middle = 8 * 16 + 8;
    for search in searches() {
        let mut renderer = renderer(search);
        let mut scene = renderer.new_scene().unwrap();
        scene.set_sky(Sky::even(Vec3::splat(5.0))).unwrap();
        let small = scene.add_light(facing_us(-2.0, 1.0, 1.0, true)).unwrap();
        let large = scene.add_light(facing_us(-4.0, 10.0, 2.0, true)).unwrap();
        scene.add_light(facing_us(-1.0, 10.0, 9.0, false)).unwrap();
        let (colors, hits) = shot(0.0).draw(&mut renderer, &mut scene, 2, 4);
        assert_eq!((colors[middle], colors[0]), (Vec3::ONE, Vec3::splat(2.0)));
        let seen = |hit: &FirstHit| (hit.seen, hit.depth);
        assert_eq!(seen(&hits[middle]), (Some(Seen::Light(small)), 2.0));
        assert_eq!(seen(&hits[0]), (Some(Seen::Light(large)), 4.0));

        // From behind there is only the sky.
        let (colors, hits) = shot(-10.0).draw(&mut renderer, &mut scene, 2, 4);
        assert!(colors.iter().all(|&color| color == Vec3::splat(5.0)));
        assert!(hits.iter().all(|hit| hit.seen.is_none()));
    }
}

#[test]
fn parallel_sight_keeps_sizes() {
    let size = uvec2(64, 32);
    for search in searches() {
        for away in [2.0, 200.0] {
            let mut renderer = renderer(search);
            let turned = DAffine3::from_rotation_y(0.8);
            let mut scene = scene_with(&renderer, &cube(), None, Vec3::ONE, turned);
            scene.set_sky(Sky::even(Vec3::ONE)).unwrap();
            let to_world = turned * DAffine3::from_translation(dvec3(0.0, 0.0, away));
            let camera = Camera::centered(to_world, Projection::Parallel, 2.0, 2.0);
            let mut picture = renderer.new_picture(size, camera).unwrap();
            renderer.finish(&mut scene, &mut picture, 1).unwrap();
            for (i, hit) in picture.read_first_hits().unwrap().iter().enumerate() {
                // The picture shows four by two meters, and the box is one meter wide.
                let place = (uvec2(i as u32 % 64, i as u32 / 64).as_vec2() + 0.5) / 16.0;
                let on_box = (place - vec2(2.0, 1.0)).abs().max_element() < 0.5;
                assert_eq!(hit.seen.is_some(), on_box, "{search:?}, {away}, pixel {i}");
                if on_box {
                    let right = away as f32 - 0.5;
                    assert!((hit.depth - right).abs() < 1e-4 * right, "{hit:?}");
                }
            }
        }
    }
}

/// A matte floor below a glowing rectangle has a known brightness at every point.
#[test]
fn a_floor_below_a_lamp() {
    let floor = (
        vec![
            vec3(-50.0, 0.0, -50.0),
            vec3(-50.0, 0.0, 50.0),
            vec3(50.0, 0.0, 50.0),
            vec3(50.0, 0.0, -50.0),
        ],
        vec![[0, 1, 2], [0, 2, 3]],
    );
    // One near and large, one far and tiny, one leaning.
    let lamps = [
        (dvec3(0.0, 0.5, 0.0), Vec3::Z * 1.5, Vec3::X * 2.0),
        (dvec3(1.0, 40.0, 0.0), Vec3::Z * 0.1, Vec3::X * 0.1),
        (dvec3(-1.0, 2.0, 0.0), Vec3::Z, vec3(1.0, 1.0, 0.0)),
    ];
    let shot = Shot {
        eye: dvec3(0.0, 6.0, 8.0),
        target: DVec3::ZERO,
        half_width: 0.4,
        size: uvec2(96, 64),
    };
    let color = vec3(0.8, 0.5, 0.2);
    // Samples land in and around a pixel, as the filter says.
    let steps = filter::table();
    let spread: Vec<f32> = steps.iter().skip(64).step_by(128).copied().collect();
    for search in searches() {
        for (center, right, up) in lamps {
            let light = RectangleLight {
                center,
                right,
                up,
                radiance: Vec3::splat(3.0),
                seen_by_camera: false,
            };
            let mut renderer = renderer(search);
            let mut scene = scene_with(&renderer, &floor, None, color, DAffine3::IDENTITY);
            scene.add_light(light).unwrap();
            let (colors, hits) = shot.draw(&mut renderer, &mut scene, 16, 256);

            let depth_at = |place: Vec2| -shot.eye.y / shot.ahead(place).y;
            let light_at = |place: Vec2| {
                let point = shot.eye + depth_at(place) * shot.ahead(place);
                color / PI * 3.0 * arriving(&light, point).dot(DVec3::Y) as f32
            };
            let (mut ours, mut right) = (Vec3::ZERO, Vec3::ZERO);
            let (mut worst, mut squares) = (0.0f32, 0.0);
            for (i, (color, hit)) in colors.iter().zip(&hits).enumerate() {
                let middle = shot.middle_of(i);
                let depth = depth_at(middle) as f32;
                assert!((hit.depth / depth - 1.0).abs() < 1e-5, "pixel {i}: {hit:?}");
                let around = spread
                    .iter()
                    .flat_map(|&x| spread.iter().map(move |&y| middle + vec2(x, y)));
                let expected =
                    around.map(light_at).sum::<Vec3>() / (spread.len() * spread.len()) as f32;
                ours += color;
                right += expected;
                let off = (color - expected).abs().max_element();
                let off = off / expected.max_element().max(0.01);
                worst = worst.max(off);
                squares += off * off;
            }
            let total = (ours / right - 1.0).abs().max_element();
            let typical = (squares / colors.len() as f32).sqrt();
            // The whole picture is right, and single pixels only have the noise that 256
            // samples leave.
            assert!(
                total < 0.0005 && typical < 0.005 && worst < 0.05,
                "{search:?}, lamp at {center}: {total} in total, {typical}, {worst}"
            );
        }
    }
}

/// Inside a matte ball, light that left any place reaches all others evenly. So after the
/// first surface every bounce adds the same everywhere: the average of what the lamp gives,
/// times the ball's color once more.
#[test]
fn a_lamp_in_a_ball() {
    let mesh = ball(256);
    let color = vec3(0.8, 0.5, 0.2);
    let light = RectangleLight {
        center: dvec3(0.1, 0.3, -0.2),
        right: 0.4 * Vec3::X,
        up: 0.3 * Vec3::Z,
        radiance: Vec3::splat(10.0),
        seen_by_camera: false,
    };
    // All light that leaves the lamp, spread over the ball.
    let average = 10.0 * PI * 0.4 * 0.3 / (4.0 * PI);
    let shot = Shot {
        eye: dvec3(0.0, 0.2, 0.6),
        target: dvec3(0.0, -0.3, -1.0),
        half_width: 0.8,
        size: uvec2(64, 64),
    };
    for search in searches() {
        for bounces in [0, 1, 3, 12] {
            let mut renderer = renderer(search);
            let mut scene = scene_with(&renderer, &mesh, None, color, DAffine3::IDENTITY);
            scene.add_light(light).unwrap();
            let (colors, hits) = shot.draw(&mut renderer, &mut scene, bounces, 256);

            let bounced: Vec3 = (1..=bounces).map(|k| average * color.powf(k as f32)).sum();
            let (mut ours, mut right) = (Vec3::ZERO, Vec3::ZERO);
            for (i, (seen, hit)) in colors.iter().zip(&hits).enumerate() {
                let place = shot.eye + f64::from(hit.depth) * shot.ahead(shot.middle_of(i));
                assert!(
                    (place.length() - 1.0).abs() < 1e-3,
                    "{place} is not on the ball"
                );
                let straight = 10.0 * arriving(&light, place).dot(-place.normalize()) as f32;
                ours += seen;
                right += color / PI * (straight + bounced);
            }
            // The ball is made of flat triangles, which leaves a little.
            let off = (ours / right - 1.0).abs().max_element();
            assert!(off < 0.0015, "{search:?}, {bounces} bounces: off by {off}");
        }
    }
}

/// A shape that the card has no room for is refused, and everything else stays.
#[test]
fn a_shape_that_does_not_fit_changes_nothing() {
    let gpu = open_gpu(|limits| wgpu::Limits {
        max_buffer_size: 1 << 20,
        max_storage_buffer_binding_size: 1 << 20,
        ..limits
    });
    let mut renderer = Renderer::new(&gpu.device, &gpu.queue, RaySearch::Software).unwrap();
    let mut scene = scene_with(&renderer, &cube(), None, Vec3::ONE, DAffine3::IDENTITY);
    let version = scene.version();
    let (points, triangles) = ball(512);
    let too_large = Shape {
        points: &points,
        triangles: &triangles,
        normals: None,
        colors: None,
    };
    let refused = scene.add_shape(&too_large);
    let refused_for_size = matches!(refused, Err(Error::OutOfMemory { .. }));
    assert!(refused_for_size, "{refused:?}");
    assert_eq!(scene.version(), version);

    // The next shape still gets the right place.
    let (points, triangles) = ball(8);
    let shape = scene
        .add_shape(&Shape {
            points: &points,
            triangles: &triangles,
            normals: None,
            colors: None,
        })
        .unwrap();
    let material = scene
        .add_material(Material {
            base_color: BaseColor::Value(Vec3::ONE),
        })
        .unwrap();
    let to_world = DAffine3::from_translation(dvec3(0.0, 0.0, 2.0));
    let ball = scene
        .add_object(Object {
            shape,
            material,
            to_world,
        })
        .unwrap();
    scene.set_sky(Sky::even(Vec3::ONE)).unwrap();
    let shot = Shot {
        eye: dvec3(0.0, 0.0, 5.0),
        target: DVec3::ZERO,
        half_width: 0.1,
        size: uvec2(8, 8),
    };
    let (_, hits) = shot.draw(&mut renderer, &mut scene, 0, 1);
    for hit in hits {
        assert_eq!(hit.seen, Some(Seen::Object(ball)));
        assert!((hit.depth - 2.0).abs() < 0.2, "{hit:?}");
    }
}
