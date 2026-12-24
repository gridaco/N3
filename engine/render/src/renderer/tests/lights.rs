//! Pictures of lights and of what they shine on.

use super::*;
use crate::scene::known::{covers, off_surface, outline, received};
use crate::{Light, LightForm};

/// USD promises that a light of one nit gives a pixel value of one.
#[test]
fn a_lamp_is_as_bright_as_it_says_and_hides_what_is_behind() {
    let facing_us = |z: f64, size: f32, radiance: f32, seen_by_camera| Light {
        form: LightForm::Rectangle {
            center: dvec3(0.0, 0.0, z),
            right: -size * Vec3::X,
            up: size * Vec3::Y,
        },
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
        let mut scene = renderer.new_scene();
        scene.set_sky(Sky::even(Vec3::splat(5.0)));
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

/// The camera sees all of a light that shines towards it, and nothing else of it.
#[test]
fn lights_are_solid_to_the_camera() {
    let center = dvec3(0.2, 0.1, -0.3);
    let forms = [
        LightForm::Rectangle {
            center,
            right: vec3(1.0, 0.0, 0.5),
            up: vec3(0.0, 0.7, 0.0),
        },
        LightForm::Disk {
            center,
            right: vec3(1.0, 0.0, 0.5),
            up: vec3(0.0, 0.7, 0.0),
        },
        LightForm::Ball {
            center,
            radius: 0.6,
        },
        LightForm::Tube {
            center,
            along: vec3(0.8, 0.3, 0.6),
            radius: 0.2,
        },
    ];
    let shot = |eye| Shot {
        eye,
        target: center,
        half_width: 0.4,
        size: uvec2(48, 48),
    };
    let around = [
        dvec3(1.5, 1.0, -3.5),
        dvec3(-1.0, 0.5, 3.0),
        // Inside the ball and the tube.
        dvec3(0.3, 0.2, -0.2),
        // Along the tube, through its open end.
        dvec3(-3.0, -1.2, -2.4),
    ];
    for search in searches() {
        for form in forms {
            for eye in around {
                let mut renderer = renderer(search);
                let mut scene = renderer.new_scene();
                scene.set_sky(Sky::even(Vec3::Z));
                let light = Light {
                    form,
                    radiance: Vec3::X,
                    seen_by_camera: true,
                };
                let light = scene.add_light(light).unwrap();
                let shot = shot(eye);
                let (colors, hits) = shot.draw(&mut renderer, &mut scene, 0, 4);
                let outline = outline(&form, eye);
                for (i, (color, hit)) in colors.iter().zip(&hits).enumerate() {
                    let middle = shot.middle_of(i);
                    let ahead = shot.ahead(middle);
                    let inside = covers(&outline, ahead);
                    let name = format!("{search:?}, {form:?} from {eye}, pixel {i}: {hit:?}");
                    assert_eq!(hit.seen, inside.then_some(Seen::Light(light)), "{name}");
                    if inside {
                        let place = eye + f64::from(hit.depth) * ahead;
                        let (off, facing) = off_surface(&form, place);
                        assert!(off.abs() < 1e-6 && facing.dot(ahead) < 0.0, "{name}");
                    }
                    // Samples land up to a pixel and a half from the middle.
                    let corners = [(-1.5, -1.5), (1.5, -1.5), (1.5, 1.5), (-1.5, 1.5)];
                    let all_of_it = corners
                        .iter()
                        .all(|&(x, y)| covers(&outline, shot.ahead(middle + vec2(x, y))));
                    if all_of_it {
                        assert_eq!(*color, Vec3::X, "{name}");
                    }
                    if outline.is_empty() {
                        assert_eq!(*color, Vec3::Z, "{name}");
                    }
                }
            }
        }
    }
}

/// A large floor at height zero.
fn floor() -> Mesh {
    let corner = |x: f32, z: f32| vec3(50.0 * x, 0.0, 50.0 * z);
    let points = vec![
        corner(-1.0, -1.0),
        corner(-1.0, 1.0),
        corner(1.0, 1.0),
        corner(1.0, -1.0),
    ];
    (points, vec![[0, 1, 2], [0, 2, 3]])
}

/// A look down at the middle of the floor.
fn floor_shot() -> Shot {
    Shot {
        eye: dvec3(0.0, 6.0, 8.0),
        target: DVec3::ZERO,
        half_width: 0.4,
        size: uvec2(64, 48),
    }
}

/// How far a picture is from what is right, as shares.
#[derive(Debug, Clone, Copy)]
struct Off {
    /// All pixels together.
    total: f32,
    /// At a typical pixel, and at the worst one.
    typical: f32,
    worst: f32,
}

impl Off {
    fn within(&self, limits: &Off) -> bool {
        self.total < limits.total && self.typical < limits.typical && self.worst < limits.worst
    }
}

/// Compares a picture of the floor with how bright its points should be.
fn off_on_floor(shot: &Shot, colors: &[Vec3], brightness: impl Fn(DVec3) -> Vec3) -> Off {
    let brightness = |place: Vec2| {
        let ahead = shot.ahead(place);
        brightness(shot.eye - shot.eye.y / ahead.y * ahead)
    };
    let (mut ours, mut right) = (Vec3::ZERO, Vec3::ZERO);
    let (mut worst, mut squares, mut count) = (0.0f32, 0.0, 0.0);
    for (i, color) in colors.iter().enumerate() {
        let middle = shot.middle_of(i);
        // Where a light ends on the floor, some places in a pixel are bright and others dark.
        // A few of them cannot stand for all.
        let dark = |x: f32, y: f32| brightness(middle + vec2(x, y)) == Vec3::ZERO;
        let reach = [-1.5, 0.0, 1.5];
        let count_dark = reach
            .iter()
            .flat_map(|&x| reach.map(|y| dark(x, y)))
            .filter(|dark| *dark)
            .count();
        if count_dark % 9 != 0 {
            continue;
        }
        let expected = through_filter(|x, y| brightness(middle + vec2(x, y)));
        ours += color;
        right += expected;
        let off = (color - expected).abs().max_element() / expected.max_element().max(0.01);
        worst = worst.max(off);
        squares += off * off;
        count += 1.0;
    }
    Off {
        total: (ours / right - 1.0).abs().max_element(),
        typical: (squares / count).sqrt(),
        worst,
    }
}

/// What a pixel shows of something that changes smoothly. Samples land around its middle as
/// often as the filter says, and with weights like that five places in a row are enough.
fn through_filter(brightness: impl Fn(f32, f32) -> Vec3) -> Vec3 {
    let places = [-1.0f32, -0.5, 0.0, 0.5, 1.0];
    let weights = places.map(|x| filter::window(x.into()) as f32);
    let all: f32 = weights.iter().sum();
    let mut sum = Vec3::ZERO;
    for (x, across) in places.iter().zip(weights) {
        for (y, down) in places.iter().zip(weights) {
            sum += across * down * brightness(*x, *y);
        }
    }
    sum / (all * all)
}

/// A matte floor below a light has a known brightness at every point.
#[test]
fn a_floor_below_a_lamp() {
    let clear_of_it = [
        (
            "a near and large rectangle",
            LightForm::Rectangle {
                center: dvec3(0.0, 0.5, 0.0),
                right: 1.5 * Vec3::Z,
                up: 2.0 * Vec3::X,
            },
        ),
        (
            "a far and tiny rectangle",
            LightForm::Rectangle {
                center: dvec3(1.0, 40.0, 0.0),
                right: 0.1 * Vec3::Z,
                up: 0.1 * Vec3::X,
            },
        ),
        (
            "a leaning rectangle",
            LightForm::Rectangle {
                center: dvec3(-1.0, 2.0, 0.0),
                right: Vec3::Z,
                up: vec3(1.0, 1.0, 0.0),
            },
        ),
        (
            "a leaning disk",
            LightForm::Disk {
                center: dvec3(-1.0, 2.0, 0.0),
                right: Vec3::Z,
                up: vec3(1.0, 1.0, 0.0),
            },
        ),
        (
            "a ball",
            LightForm::Ball {
                center: dvec3(0.0, 1.5, 0.0),
                radius: 0.5,
            },
        ),
        (
            "a tiny ball",
            LightForm::Ball {
                center: dvec3(0.0, 1.5, 0.0),
                radius: 1e-4,
            },
        ),
        (
            "a tube",
            LightForm::Tube {
                center: dvec3(0.0, 1.0, 0.0),
                along: vec3(3.0, 0.5, 0.0),
                radius: 0.2,
            },
        ),
    ];
    let close_to_it = [
        (
            "a large disk",
            LightForm::Disk {
                center: dvec3(0.0, 0.5, 0.0),
                right: 2.0 * Vec3::Z,
                up: 2.0 * Vec3::X,
            },
        ),
        (
            "an ellipse on its edge",
            LightForm::Disk {
                center: dvec3(-1.0, 0.2, 0.0),
                right: 2.0 * Vec3::NEG_Z,
                up: vec3(0.0, 1.0, 0.0),
            },
        ),
        (
            "a ball that is half in the floor",
            LightForm::Ball {
                center: dvec3(0.0, 0.0, 0.0),
                radius: 1.0,
            },
        ),
        (
            "a tube that is stuck in the floor",
            LightForm::Tube {
                center: dvec3(0.0, 0.0, 0.0),
                along: vec3(0.5, 2.0, 0.0),
                radius: 0.4,
            },
        ),
    ];
    // What 256 samples leave of the noise. Right beside a lamp a few pixels are so bright
    // that all of it comes from them.
    let limits = |total, typical, worst| Off {
        total,
        typical,
        worst,
    };
    let clear = clear_of_it.map(|lamp| (lamp, limits(0.0005, 0.005, 0.05)));
    let close = close_to_it.map(|lamp| (lamp, limits(0.005, 0.02, 0.2)));
    let shot = floor_shot();
    let color = vec3(0.8, 0.5, 0.2);
    for search in searches() {
        for ((name, form), limits) in clear.into_iter().chain(close) {
            let light = Light {
                form,
                radiance: Vec3::splat(3.0),
                seen_by_camera: false,
            };
            let mut renderer = renderer(search);
            let mut scene = scene_with(&renderer, &floor(), None, color, DAffine3::IDENTITY);
            scene.add_light(light).unwrap();
            let (colors, hits) = shot.draw(&mut renderer, &mut scene, 16, 256);
            for (i, hit) in hits.iter().enumerate() {
                let depth = -shot.eye.y / shot.ahead(shot.middle_of(i)).y;
                let off = (f64::from(hit.depth) / depth - 1.0).abs();
                assert!(off < 1e-5, "pixel {i}: {hit:?}");
            }
            let off = off_on_floor(&shot, &colors, |point| {
                color / PI * 3.0 * received(&form, point, DVec3::Y) as f32
            });
            assert!(off.within(&limits), "{search:?}, {name}: {off:?}");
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
    // Each with the size of its surface.
    let lamps = [
        (
            LightForm::Rectangle {
                center: dvec3(0.1, 0.3, -0.2),
                right: 0.4 * Vec3::X,
                up: 0.3 * Vec3::Z,
            },
            0.4 * 0.3,
        ),
        (
            LightForm::Disk {
                center: dvec3(0.1, 0.3, -0.2),
                right: 0.4 * Vec3::X,
                up: 0.3 * Vec3::Z,
            },
            PI * 0.2 * 0.15,
        ),
        (
            LightForm::Ball {
                center: dvec3(0.1, 0.3, -0.2),
                radius: 0.1,
            },
            4.0 * PI * 0.1 * 0.1,
        ),
        (
            LightForm::Tube {
                center: dvec3(0.1, 0.3, -0.2),
                along: vec3(0.3, 0.0, 0.4),
                radius: 0.05,
            },
            2.0 * PI * 0.05 * 0.5,
        ),
    ];
    let shot = Shot {
        eye: dvec3(0.0, 0.2, 0.6),
        target: dvec3(0.0, -0.3, -1.0),
        half_width: 0.8,
        size: uvec2(64, 64),
    };
    for search in searches() {
        for (form, area) in lamps {
            // All light that leaves the lamp, spread over the ball.
            let average = 10.0 * PI * area / (4.0 * PI);
            let light = Light {
                form,
                radiance: Vec3::splat(10.0),
                seen_by_camera: false,
            };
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
                    let straight = 10.0 * received(&form, place, -place.normalize()) as f32;
                    ours += seen;
                    right += color / PI * (straight + bounced);
                }
                let off = (ours / right - 1.0).abs().max_element();
                assert!(
                    off < 0.0015,
                    "{search:?}, {form:?}, {bounces} bounces: off by {off}"
                );
            }
        }
    }
}
