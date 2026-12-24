//! Lamps with something in front of them, behind them or around them.

use super::floor::{FloorPicture, Off, floor};
use super::lights::{seen, unseen};
use super::*;
use crate::LightForm;
use crate::scene::known::{Spot, covers, distance_to, outline, received, spots};

/// How high the ceiling is.
const HEIGHT: f64 = 2.5;

/// A matte square, facing up and down.
fn put_square(scene: &mut Scene, center: DVec3, side: f32, color: Vec3) {
    let half = 0.5 * side;
    let points = [(-1.0, -1.0), (-1.0, 1.0), (1.0, 1.0), (1.0, -1.0)];
    let shape = scene
        .add_shape(&Shape {
            points: &points.map(|(x, z)| half * vec3(x, 0.0, z)),
            triangles: &[[0, 1, 2], [0, 2, 3]],
            normals: None,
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
            to_world: DAffine3::from_translation(center),
        })
        .unwrap();
}

/// The card counts from where the first camera was, and the farther away that is, the
/// coarser its numbers are.
fn look_from_afar(renderer: &mut Renderer, scene: &mut Scene) {
    let shot = Shot {
        eye: dvec3(1.0, HEIGHT + 70.0, 1.0),
        target: DVec3::ZERO,
        half_width: 0.1,
        size: uvec2(8, 8),
    };
    shot.draw(renderer, scene, 0, 1);
}

/// Lamps in a ceiling: flat ones just below it or exactly in it, and round ones that are
/// half in it.
fn lamps_in_the_ceiling() -> Vec<LightForm> {
    let mut lamps = Vec::new();
    for gap in [0.0, 1e-6, 1e-5, 1e-4, 1e-3] {
        let center = dvec3(0.1, HEIGHT - gap, -0.2);
        let (right, up) = (0.8 * Vec3::Z, 1.2 * Vec3::X);
        lamps.push(LightForm::Rectangle { center, right, up });
        lamps.push(LightForm::Disk { center, right, up });
    }
    let center = dvec3(0.1, HEIGHT, -0.2);
    lamps.push(LightForm::Ball {
        center,
        radius: 0.4,
    });
    lamps.push(LightForm::Tube {
        center,
        along: 1.5 * Vec3::X,
        radius: 0.2,
    });
    lamps
}

/// A look at the floor from below the ceiling.
fn room_shot() -> Shot {
    Shot {
        eye: dvec3(0.0, 1.5, 2.0),
        target: dvec3(0.0, 0.0, 0.3),
        half_width: 0.6,
        size: uvec2(128, 96),
    }
}

/// A ceiling behind a lamp takes nothing away from the floor, however close it is.
#[test]
fn a_lamp_in_the_ceiling_lights_the_floor() {
    let shot = room_shot();
    for form in lamps_in_the_ceiling() {
        // The upper half of a round lamp is hidden.
        let spots: Vec<_> = spots(&form, 64)
            .into_iter()
            .filter(|spot| spot.place.y <= HEIGHT)
            .collect();
        let right = FloorPicture::new(&shot, |point| {
            let arrives: f64 = spots.iter().map(|spot| spot.gives(point, DVec3::Y)).sum();
            Vec3::splat(arrives as f32 / PI)
        });
        for search in searches() {
            let mut renderer = renderer(search);
            for from_afar in [false, true] {
                let mut scene =
                    scene_with(&renderer, &floor(), None, Vec3::ONE, DAffine3::IDENTITY);
                put_square(&mut scene, HEIGHT * DVec3::Y, 100.0, Vec3::ZERO);
                scene.add_light(unseen(form, Vec3::ONE)).unwrap();
                if from_afar {
                    look_from_afar(&mut renderer, &mut scene);
                }
                let (colors, _) = shot.draw(&mut renderer, &mut scene, 0, 256);
                let off = right.compare(&colors);
                let limits = Off {
                    total: 0.001,
                    typical: 0.003,
                    worst: 0.02,
                };
                assert!(
                    off.within(&limits),
                    "{search:?}, from afar {from_afar}, {form:?}: {off:?}"
                );
            }
        }
    }
}

/// The camera sees all of a lamp that lies in the ceiling. The ceiling around it stays
/// dark, because flat lamps shine away from it.
#[test]
fn a_lamp_in_the_ceiling_is_seen() {
    let shot = Shot {
        eye: dvec3(0.7, 0.9, 1.1),
        target: dvec3(0.1, HEIGHT, -0.2),
        half_width: 0.6,
        size: uvec2(64, 48),
    };
    for search in searches() {
        let mut renderer = renderer(search);
        for from_afar in [false, true] {
            for form in lamps_in_the_ceiling() {
                let mut scene = renderer.new_scene().unwrap();
                put_square(&mut scene, HEIGHT * DVec3::Y, 100.0, Vec3::ONE);
                let id = scene.add_light(unseen(form, Vec3::ONE)).unwrap();
                if from_afar {
                    look_from_afar(&mut renderer, &mut scene);
                }
                let name = format!("{search:?}, from afar {from_afar}, {form:?}");
                let (colors, _) = shot.draw(&mut renderer, &mut scene, 0, 16);
                if let LightForm::Rectangle { .. } | LightForm::Disk { .. } = form {
                    assert_eq!(largest_error(&colors, Vec3::ZERO), 0.0, "{name}");
                }

                scene.set_light(id, seen(form, Vec3::ONE)).unwrap();
                let (_, hits) = shot.draw(&mut renderer, &mut scene, 0, 1);
                let outline = outline(&form, shot.eye, 1000);
                for (i, hit) in hits.iter().enumerate() {
                    let ahead = shot.ahead(shot.middle_of(i));
                    // The upper half of a round lamp is hidden.
                    let to_ceiling = (HEIGHT - shot.eye.y) / ahead.y;
                    let in_sight = covers(&outline, ahead)
                        && 0.9999 * distance_to(&form, shot.eye, ahead) < to_ceiling;
                    let is_seen = hit.seen == Some(Seen::Light(id));
                    assert_eq!(is_seen, in_sight, "{name}, pixel {i}: {hit:?}");
                }
            }
        }
    }
}

/// Nothing of a lamp comes through a ceiling, even when it is just above.
#[test]
fn a_lamp_above_the_ceiling_gives_nothing() {
    let center = |gap: f64| dvec3(0.1, HEIGHT + gap, -0.2);
    let (right, up) = (2.0 * Vec3::Z, 2.0 * Vec3::X);
    let lamps = [
        LightForm::Rectangle {
            center: center(0.001),
            right,
            up,
        },
        LightForm::Disk {
            center: center(0.001),
            right,
            up,
        },
        LightForm::Ball {
            center: center(0.501),
            radius: 0.5,
        },
        LightForm::Tube {
            center: center(0.501),
            along: 2.0 * Vec3::X,
            radius: 0.5,
        },
        LightForm::Sun {
            direction: Vec3::NEG_Y,
            angle: 0.1,
        },
    ];
    let up = Shot {
        target: center(0.0),
        ..room_shot()
    };
    for search in searches() {
        let mut renderer = renderer(search);
        for form in lamps {
            let mut scene = scene_with(&renderer, &floor(), None, Vec3::ONE, DAffine3::IDENTITY);
            // Wider than the floor, or the sun would shine on its rim.
            put_square(&mut scene, HEIGHT * DVec3::Y, 110.0, Vec3::ONE);
            scene.add_light(seen(form, Vec3::ONE)).unwrap();
            for shot in [&room_shot(), &up] {
                let (colors, hits) = shot.draw(&mut renderer, &mut scene, 2, 16);
                assert_eq!(largest_error(&colors, Vec3::ZERO), 0.0, "{form:?}");
                let lamp_is_seen = |hit: &FirstHit| matches!(hit.seen, Some(Seen::Light(_)));
                assert!(!hits.iter().any(lamp_is_seen), "{form:?}");
            }
        }
    }
}

/// A lamp in a copy of a scene that is `side` times as large and has its middle elsewhere.
fn in_copy(form: LightForm, middle: DVec3, side: f32) -> LightForm {
    let at = |place: DVec3| middle + f64::from(side) * place;
    match form {
        LightForm::Rectangle { center, right, up } => LightForm::Rectangle {
            center: at(center),
            right: side * right,
            up: side * up,
        },
        LightForm::Disk { center, right, up } => LightForm::Disk {
            center: at(center),
            right: side * right,
            up: side * up,
        },
        LightForm::Ball { center, radius } => LightForm::Ball {
            center: at(center),
            radius: side * radius,
        },
        LightForm::Tube {
            center,
            along,
            radius,
        } => LightForm::Tube {
            center: at(center),
            along: side * along,
            radius: side * radius,
        },
        LightForm::Sun { .. } => form,
    }
}

/// Lamps of all forms and strengths, some large and close, above a plate that keeps light
/// from the floor. Each point of the floor receives what is known for every lamp alone. That
/// is the same for copies of the scene as small as a coin or as large as a country, and for
/// those that are far away from zero.
#[test]
fn several_lamps_and_a_plate() {
    let lamps = [
        (
            LightForm::Rectangle {
                center: dvec3(0.2, 1.2, -0.3),
                right: 3.0 * Vec3::Z,
                up: 3.0 * Vec3::X,
            },
            vec3(1.0, 0.5, 0.2),
        ),
        (
            LightForm::Disk {
                center: dvec3(0.9, 1.5, 0.6),
                right: 0.6 * Vec3::Z,
                up: vec3(0.6, -0.4, 0.0),
            },
            vec3(1.0, 30.0, 10.0),
        ),
        (
            LightForm::Ball {
                center: dvec3(-0.6, 2.0, 0.4),
                radius: 0.3,
            },
            vec3(20.0, 1.0, 5.0),
        ),
        (
            LightForm::Tube {
                center: dvec3(0.3, 1.1, -0.9),
                along: vec3(1.0, 0.0, 0.3),
                radius: 0.08,
            },
            vec3(5.0, 3.0, 15.0),
        ),
        (
            LightForm::Sun {
                direction: vec3(-0.3, -1.0, 0.1),
                angle: 0.2,
            },
            vec3(20.0, 20.0, 5.0),
        ),
    ];
    let shot = Shot {
        eye: dvec3(0.0, 0.8, 1.6),
        target: dvec3(0.0, 0.0, 0.4),
        half_width: 0.4,
        size: uvec2(128, 96),
    };
    let (height, side) = (0.9, 1.0);
    let spots: Vec<_> = lamps
        .iter()
        .flat_map(|&(form, radiance)| spots(&form, 48).into_iter().map(move |s| (s, radiance)))
        .collect();
    let right = FloorPicture::new(&shot, |point| {
        let arrives = |(spot, radiance): &(Spot, Vec3)| {
            let at_plate = point.lerp(spot.place, height / spot.place.y);
            let in_shadow = at_plate.x.abs().max(at_plate.z.abs()) < f64::from(side) / 2.0;
            if in_shadow {
                return Vec3::ZERO;
            }
            spot.gives(point, DVec3::Y) as f32 * radiance
        };
        spots.iter().map(arrives).sum::<Vec3>() / PI
    });
    for search in searches() {
        let mut renderer = renderer(search);
        for (away, size) in [
            (0.0, 1.0),
            (0.0, 0.01),
            (0.0, 1e5),
            (1e7, 1.0),
            (1e5, 100.0),
        ] {
            let middle = dvec3(away, -0.7 * away, 0.4 * away);
            let at = |place: DVec3| middle + f64::from(size) * place;
            let to_world = DAffine3::from_translation(middle)
                * DAffine3::from_scale(DVec3::splat(size.into()));
            let mut scene = scene_with(&renderer, &floor(), None, Vec3::ONE, to_world);
            put_square(&mut scene, at(height * DVec3::Y), size * side, Vec3::ZERO);
            for (form, radiance) in lamps {
                let form = in_copy(form, middle, size);
                scene.add_light(unseen(form, radiance)).unwrap();
            }
            let shot = Shot {
                eye: at(shot.eye),
                target: at(shot.target),
                ..shot
            };
            let (colors, _) = shot.draw(&mut renderer, &mut scene, 0, 256);
            let off = right.compare(&colors);
            // One of the lamps is so close that the choice between them leaves more noise.
            let limits = Off {
                total: 0.0015,
                typical: 0.03,
                worst: 0.2,
            };
            assert!(
                off.within(&limits),
                "{search:?}, {size} times as large, {away} m away: {off:?}"
            );
        }
    }
}

/// Smooth normals can point to a lamp that is below the sheet itself. Its light must not
/// come through.
#[test]
fn light_from_below_does_not_come_through_a_smooth_sheet() {
    let leaning = vec3(0.9, 0.3, 0.0).normalize();
    let below = LightForm::Rectangle {
        center: dvec3(1.5, -1.2, 0.0),
        right: 2.0 * Vec3::Y,
        up: 2.0 * Vec3::Z,
    };
    assert!(received(&below, DVec3::ZERO, leaning.as_dvec3()) > 0.1);
    for search in searches() {
        let mut renderer = renderer(search);
        let normals = Some(Values::Everywhere(leaning));
        let mut scene = scene_with(&renderer, &floor(), normals, Vec3::ONE, DAffine3::IDENTITY);
        scene.add_light(unseen(below, Vec3::ONE)).unwrap();
        let (colors, _) = room_shot().draw(&mut renderer, &mut scene, 2, 16);
        assert_eq!(largest_error(&colors, Vec3::ZERO), 0.0, "{search:?}");
    }
}
