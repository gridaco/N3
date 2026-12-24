//! Pictures of lights and of what they shine on.

use super::floor::{Off, floor, floor_shot, off_on_floor};
use super::*;
use crate::scene::known::{Spot, covers, distance_to, outline, received, shaped, spots};
use crate::{Beam, Light, LightForm};

/// A light that only shows on what it shines on.
pub(super) fn unseen(form: LightForm, radiance: Vec3) -> Light {
    Light {
        form,
        radiance,
        beam: None,
        seen_by_camera: false,
    }
}

/// A light that the camera sees as well.
pub(super) fn seen(form: LightForm, radiance: Vec3) -> Light {
    Light {
        seen_by_camera: true,
        ..unseen(form, radiance)
    }
}

/// USD promises that a light of one nit gives a pixel value of one.
#[test]
fn a_lamp_is_as_bright_as_it_says_and_hides_what_is_behind() {
    let facing_us = |z: f64, size: f32| LightForm::Rectangle {
        center: dvec3(0.0, 0.0, z),
        right: -size * Vec3::X,
        up: size * Vec3::Y,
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
        let small = scene.add_light(seen(facing_us(-2.0, 1.0), Vec3::ONE));
        let large = scene.add_light(seen(facing_us(-4.0, 10.0), Vec3::splat(2.0)));
        let (small, large) = (small.unwrap(), large.unwrap());
        scene
            .add_light(unseen(facing_us(-1.0, 10.0), Vec3::splat(9.0)))
            .unwrap();
        let (colors, hits) = shot(0.0).draw(&mut renderer, &mut scene, 2, 4);
        assert_eq!((colors[middle], colors[0]), (Vec3::ONE, Vec3::splat(2.0)));
        let found = |hit: &FirstHit| (hit.seen, hit.depth);
        assert_eq!(found(&hits[middle]), (Some(Seen::Light(small)), 2.0));
        assert_eq!(found(&hits[0]), (Some(Seen::Light(large)), 4.0));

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
        // Only the first eye looks that way.
        LightForm::Sun {
            direction: vec3(1.1, 1.2, -3.0),
            angle: 0.4,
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
        let mut renderer = renderer(search);
        for form in forms {
            for eye in around {
                let mut scene = renderer.new_scene();
                scene.set_sky(Sky::even(Vec3::Z));
                let light = seen(form, Vec3::X);
                let light = scene.add_light(light).unwrap();
                let shot = shot(eye);
                let (colors, hits) = shot.draw(&mut renderer, &mut scene, 0, 4);
                let outline = outline(&form, eye, 1000);
                for (i, (color, hit)) in colors.iter().zip(&hits).enumerate() {
                    let middle = shot.middle_of(i);
                    let ahead = shot.ahead(middle);
                    let inside = covers(&outline, ahead);
                    let name = format!("{search:?}, {form:?} from {eye}, pixel {i}: {hit:?}");
                    assert_eq!(hit.seen, inside.then_some(Seen::Light(light)), "{name}");
                    if inside {
                        let off = f64::from(hit.depth) / distance_to(&form, eye, ahead) - 1.0;
                        // Looking along the tube, single precision keeps no more than this.
                        assert!(off.abs() < 1e-5, "{name}: off by {off}");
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
        let mut renderer = renderer(search);
        for ((name, form), limits) in clear.into_iter().chain(close) {
            let light = unseen(form, Vec3::splat(3.0));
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

/// Everywhere on the floor, a sun is equally bright.
#[test]
fn a_floor_in_the_sun() {
    let suns = [
        ("the real one", vec3(1.0, -2.0, 0.5), 0.53f32, 0.001),
        ("half below the horizon", vec3(1.0, 0.0, 0.5), 40.0, 0.03),
        ("wider than half the sky", vec3(1.0, -1.0, 0.5), 250.0, 0.03),
        ("the whole sky", vec3(1.0, 1.0, 0.5), 360.0, 0.03),
    ];
    let color = vec3(0.8, 0.5, 0.2);
    for search in searches() {
        let mut renderer = renderer(search);
        for (name, direction, degrees, noise) in suns {
            let angle = degrees.to_radians();
            let form = LightForm::Sun { direction, angle };
            let mut scene = scene_with(&renderer, &floor(), None, color, DAffine3::IDENTITY);
            let light = unseen(form, Vec3::splat(3.0));
            scene.add_light(light).unwrap();
            let (colors, _) = floor_shot().draw(&mut renderer, &mut scene, 16, 256);
            let right = color / PI * 3.0 * received(&form, DVec3::ZERO, DVec3::Y) as f32;
            let mean = colors.iter().sum::<Vec3>() / colors.len() as f32;
            let total = (mean / right - 1.0).abs().max_element();
            let worst = largest_error(&colors, right) / right.max_element();
            assert!(
                total < 0.0005 && worst < noise,
                "{search:?}, {name}: {total} in total, {worst}"
            );
        }
    }
}

/// Lamps of every form with a beam, against USD's formulas for each spot of their surface.
#[test]
fn a_floor_in_a_beam() {
    let beam = Beam {
        axis: vec3(0.2, -1.0, 0.1),
        cone: 0.5,
        softness: 0.0,
        focus: 0.0,
        focus_tint: Vec3::ZERO,
    };
    let center = dvec3(0.2, 2.5, 0.1);
    let (right, up) = (vec3(0.5, 0.1, 0.0), 0.6 * Vec3::Z);
    let cases = [
        (
            "a tiny ball with a sharp cone",
            LightForm::Ball {
                center,
                radius: 1e-3,
            },
            beam,
        ),
        (
            "a ball with a soft cone",
            LightForm::Ball {
                center,
                radius: 0.4,
            },
            Beam {
                cone: 1.2,
                softness: 0.6,
                ..beam
            },
        ),
        (
            "a rectangle with a sharp cone",
            LightForm::Rectangle {
                center,
                right,
                up: -up,
            },
            beam,
        ),
        (
            "a disk with a colorful focus",
            LightForm::Disk {
                center,
                right,
                up: -up,
            },
            Beam {
                cone: PI,
                focus: 20.0,
                focus_tint: vec3(0.0, 0.1, 0.5),
                ..beam
            },
        ),
        (
            "a tube that points along itself",
            LightForm::Tube {
                center,
                along: vec3(0.3, 0.8, 0.0),
                radius: 0.1,
            },
            Beam {
                axis: vec3(-0.3, -0.8, 0.0),
                cone: 1.0,
                softness: 0.3,
                focus: 2.0,
                ..beam
            },
        ),
        (
            "a sun with a beam that leaves its middle",
            LightForm::Sun {
                direction: beam.axis,
                angle: 0.8,
            },
            Beam {
                cone: 0.2,
                softness: 0.5,
                ..beam
            },
        ),
    ];
    let shot = floor_shot();
    let radiance = vec3(3.0, 2.0, 1.0);
    for search in searches() {
        let mut renderer = renderer(search);
        for (name, form, beam) in cases {
            let mut scene = scene_with(&renderer, &floor(), None, Vec3::ONE, DAffine3::IDENTITY);
            let light = Light {
                beam: Some(beam),
                ..unseen(form, radiance)
            };
            scene.add_light(light).unwrap();
            let (colors, _) = shot.draw(&mut renderer, &mut scene, 0, 256);
            let spots = spots(&form, 48);
            let off = off_on_floor(&shot, &colors, |point| {
                let gives = |spot: &Spot| {
                    let share = shaped(&beam, point - spot.place);
                    spot.gives(point, DVec3::Y) * share
                };
                spots.iter().map(gives).sum::<DVec3>().as_vec3() * radiance / PI
            });
            // What a beam cuts off is chosen as often as the rest, and that is noisier.
            let limits = Off {
                total: 0.001,
                typical: 0.02,
                worst: 0.1,
            };
            assert!(off.within(&limits), "{search:?}, {name}: {off:?}");
        }
    }
}

/// From outside of its beam a lamp is dark, and still hides what is behind it.
#[test]
fn a_beam_is_dark_from_the_side() {
    let center = DVec3::ZERO;
    let forms = [
        LightForm::Rectangle {
            center,
            right: Vec3::NEG_X,
            up: Vec3::Y,
        },
        LightForm::Disk {
            center,
            right: Vec3::NEG_X,
            up: Vec3::Y,
        },
        LightForm::Ball {
            center,
            radius: 0.5,
        },
        LightForm::Tube {
            center,
            along: Vec3::X,
            radius: 0.5,
        },
    ];
    let shot = Shot {
        eye: 5.0 * DVec3::Z,
        target: center,
        half_width: 0.08,
        size: uvec2(16, 16),
    };
    for search in searches() {
        let mut renderer = renderer(search);
        for form in forms {
            for (axis, right) in [(vec3(0.3, 0.0, 1.0), Vec3::X), (Vec3::X, Vec3::ZERO)] {
                let mut scene = renderer.new_scene();
                scene.set_sky(Sky::even(Vec3::ONE));
                let beam = Beam {
                    axis,
                    cone: 0.5,
                    softness: 0.0,
                    focus: 0.0,
                    focus_tint: Vec3::ZERO,
                };
                let light = Light {
                    beam: Some(beam),
                    ..seen(form, Vec3::X)
                };
                let light = scene.add_light(light).unwrap();
                let (colors, hits) = shot.draw(&mut renderer, &mut scene, 0, 4);
                let middle = 8 * 16 + 8;
                assert_eq!(hits[middle].seen, Some(Seen::Light(light)), "{form:?}");
                assert_eq!(colors[middle], right, "{form:?}, aimed at {axis}");
            }
        }
    }
}

/// A sun is farther away than anything else, and no far plane hides it.
#[test]
fn a_sun_is_behind_everything() {
    let mesh = ball(64);
    let size = uvec2(32, 32);
    let mut camera = Shot {
        eye: dvec3(0.0, 0.0, 6.0),
        target: DVec3::ZERO,
        half_width: 0.5,
        size,
    }
    .camera();
    for search in searches() {
        let mut renderer = renderer(search);
        let mut scene = scene_with(&renderer, &mesh, None, Vec3::ONE, DAffine3::IDENTITY);
        let add =
            |scene: &mut Scene, form, radiance| scene.add_light(seen(form, radiance)).unwrap();
        let whole_sky = LightForm::Sun {
            direction: Vec3::X,
            angle: std::f32::consts::TAU,
        };
        let sun = add(&mut scene, whole_sky, Vec3::X);
        let center = dvec3(2.0, 0.0, 0.0);
        let lamp = LightForm::Ball {
            center,
            radius: 0.5,
        };
        let lamp = add(&mut scene, lamp, Vec3::Y);
        for (far, ball_in_sight) in [(f32::MAX, true), (4.5, false)] {
            camera.far = far;
            let mut picture = renderer.new_picture(size, camera).unwrap();
            picture.set_bounces(0);
            renderer.finish(&mut scene, &mut picture, 1).unwrap();
            let (mut on_ball, mut on_lamp) = (0, 0);
            for hit in picture.read_first_hits().unwrap() {
                match hit.seen {
                    Some(Seen::Object(_)) => on_ball += 1,
                    Some(Seen::Light(light)) if light == lamp => {
                        on_lamp += 1;
                        assert!(hit.depth < 6.0);
                    }
                    seen => {
                        assert_eq!((seen, hit.depth), (Some(Seen::Light(sun)), f32::MAX));
                    }
                }
            }
            assert_eq!((on_ball > 50, on_lamp > 10), (ball_in_sight, ball_in_sight));
            let corner = picture.read_color().unwrap()[0];
            assert_eq!(corner, Vec3::X, "{search:?}, far {far}");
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
        let mut renderer = renderer(search);
        let mut scene = scene_with(&renderer, &mesh, None, color, DAffine3::IDENTITY);
        for (form, area) in lamps {
            // All light that leaves the lamp, spread over the ball.
            let average = 10.0 * PI * area / (4.0 * PI);
            let light = unseen(form, Vec3::splat(10.0));
            let light = scene.add_light(light).unwrap();
            for bounces in [0, 1, 3, 12] {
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
            scene.remove_light(light).unwrap();
        }
    }
}
