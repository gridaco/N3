//! Copies of things that a negative scale turns into what a mirror shows of them. Outside stays
//! outside: for normals, for glass, and for skin.

use super::floor::floor;
use super::lights::unseen;
use super::materials::{add, made_of};
use super::*;
use crate::{LightForm, OpenPbr};

/// Something with a left and a right side, and with smooth normals.
#[derive(Debug, Clone)]
struct Thing {
    points: Vec<Vec3>,
    triangles: Vec<[u32; 3]>,
    normals: Vec<Vec3>,
}

impl Thing {
    /// A cube with a small ball in one of its sides.
    fn new() -> Self {
        let (mut points, mut triangles) = cube();
        let mut normals = points.clone();
        let (others, more) = ball(24);
        let first = points.len() as u32;
        points.extend(others.iter().map(|point| 0.4 * point + vec3(0.5, 0.2, 0.1)));
        normals.extend(others);
        triangles.extend(more.into_iter().map(|corners| corners.map(|at| first + at)));
        Self {
            points,
            triangles,
            normals,
        }
    }

    /// What a mirror shows of it, as a thing of its own. Triangles turn the other way there.
    fn mirrored(&self) -> Self {
        let turned = |all: &[Vec3]| all.iter().map(|v| vec3(-v.x, v.y, v.z)).collect();
        Self {
            points: turned(&self.points),
            triangles: self.triangles.iter().map(|&[a, b, c]| [a, c, b]).collect(),
            normals: turned(&self.normals),
        }
    }

    fn put_into(&self, scene: &mut Scene, settings: OpenPbr, to_world: DAffine3) {
        let shape = scene.add_shape(&Shape {
            points: &self.points,
            triangles: &self.triangles,
            normals: Some(Values::Points(&self.normals)),
            named: &[],
        });
        let material = scene.add_material(made_of(settings)).unwrap();
        let object = Object {
            shape: shape.unwrap(),
            material,
            to_world,
        };
        scene.add_object(object).unwrap();
    }
}

/// A mirrored copy looks like the thing that a mirror shows, whatever it is made of, from outside
/// and from inside. The dice are the same, so nearly every single path is, too.
#[test]
fn mirrored_copies_are_what_a_mirror_shows() {
    let glass = OpenPbr {
        transmission_weight: 1.0,
        transmission_color: vec3(0.9, 0.5, 0.2),
        transmission_depth: 0.4,
        specular_roughness: 0.1,
        ..Default::default()
    };
    let materials = [
        ("glass", glass),
        (
            "milk",
            OpenPbr {
                transmission_scatter: vec3(0.6, 0.8, 0.9),
                transmission_scatter_anisotropy: 0.5,
                ..glass
            },
        ),
        (
            "skin",
            OpenPbr {
                subsurface_weight: 1.0,
                subsurface_color: vec3(0.8, 0.5, 0.3),
                subsurface_radius: 0.3,
                ..Default::default()
            },
        ),
        (
            "coat",
            OpenPbr {
                base_color: vec3(0.8, 0.2, 0.1),
                specular_roughness: 0.5,
                coat_weight: 1.0,
                coat_color: vec3(0.5, 0.8, 0.9),
                ..Default::default()
            },
        ),
    ];
    let lamp = LightForm::Ball {
        center: dvec3(-3.0, 4.0, 2.0),
        radius: 0.5,
    };
    let middle = dvec3(0.0, 0.8, 0.0);
    let place = DAffine3::from_translation(middle)
        * DAffine3::from_rotation_y(0.4)
        * DAffine3::from_scale(dvec3(1.4, 1.0, 1.2));
    let outside = dvec3(1.0, 2.5, 5.0);
    let inside = middle + dvec3(0.1, 0.1, 0.2);
    let thing = Thing::new();
    for search in searches() {
        let mut renderer = renderer(search);
        for (name, settings) in materials {
            for (from, eye) in [("outside", outside), ("inside", inside)] {
                let is_open = settings.transmission_weight > 0.0;
                if from == "inside" && !is_open {
                    continue;
                }
                let shot = Shot {
                    eye,
                    target: middle,
                    half_width: if from == "inside" { 1.0 } else { 0.25 },
                    size: uvec2(96, 64),
                };
                let mut draw = |thing: &Thing, to_world| {
                    let mut scene = renderer.new_scene().unwrap();
                    scene.set_sky(Sky::even(vec3(0.3, 0.4, 0.5))).unwrap();
                    scene.add_light(unseen(lamp, Vec3::splat(40.0))).unwrap();
                    let gray = Material::matte(Vec3::splat(0.5));
                    add(&mut scene, &floor(), gray, DAffine3::IDENTITY);
                    thing.put_into(&mut scene, settings, to_world);
                    shot.draw(&mut renderer, &mut scene, 6, 4).0
                };
                let mirror = DAffine3::from_scale(dvec3(-1.0, 1.0, 1.0));
                let copy = draw(&thing, place * mirror);
                let right = draw(&thing.mirrored(), place);
                let differs = |(copy, right): &(&Vec3, &Vec3)| {
                    let most = 0.01 * right.max_element();
                    !copy.abs_diff_eq(**right, most)
                };
                let count = copy.iter().zip(&right).filter(differs).count();
                let mean = |colors: &[Vec3]| colors.iter().sum::<Vec3>() / colors.len() as f32;
                let (copy, right) = (mean(&copy), mean(&right));
                println!("{name} from {from}: {count} pixels differ, {copy}, {right}");
                assert!(
                    count < shot.size.element_product() as usize / 50
                        && copy.abs_diff_eq(right, 0.003 * right.max_element()),
                    "{search:?}, {name} from {from}: {count} pixels differ, {copy}, not {right}"
                );
            }
        }
    }
}
