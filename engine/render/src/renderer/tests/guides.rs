//! What pictures know about their pixels besides the light.

use std::time::Duration;

use glam::DVec2;

use super::holes::sheet;
use super::inside::Block;
use super::lights::{change, seen};
use super::materials::{add, made_of};
use super::*;
use crate::openpbr::known::cases;
use crate::renderer::steps::{SOURCES, Sources};
use crate::{Error, Guide, Guides, LightForm, ObjectId, OpenPbr, Setting, Step};

/// Eight by eight pixels.
const SIZE: UVec2 = uvec2(8, 8);

/// One meter ahead, the picture shows two by two meters. It looks along −Z from here.
fn camera(eye: DVec3) -> Camera {
    let to_world = DAffine3::from_translation(eye);
    Camera::centered(to_world, Projection::Perspective, 1.0, 1.0)
}

/// It looks through the middles of its pixels only.
fn picture(renderer: &Renderer, camera: Camera, guides: Guides) -> Picture {
    let mut picture = renderer.new_picture(SIZE, camera).unwrap();
    picture.set_guides(guides).unwrap();
    picture.set_place_in_pixel(Some(Vec2::ZERO));
    picture
}

fn index(pixel: UVec2) -> usize {
    (pixel.y * SIZE.x + pixel.x) as usize
}

fn moved(by: DVec3) -> DAffine3 {
    DAffine3::from_translation(by)
}

fn metal(color: Vec3, roughness: f32) -> Material {
    made_of(OpenPbr {
        base_metalness: 1.0,
        base_color: color,
        specular_roughness: roughness,
        ..Default::default()
    })
}

/// Colors and normals are those of what is there, however much light it gets.
#[test]
fn guides_know_what_is_there() {
    for search in searches() {
        for guides in [Guides::Still, Guides::Moving] {
            let mut renderer = renderer(search);
            let mut scene = renderer.new_scene().unwrap();
            scene.set_sky(Sky::even(vec3(0.0, 0.5, 7.0))).unwrap();
            let color = vec3(0.8, 0.4, 0.2);
            for (place, color) in [
                (dvec3(1.0, 0.0, -1.0), color),
                (dvec3(-1.5, -1.5, -1.0), Vec3::ZERO),
            ] {
                add(&mut scene, &sheet(), Material::matte(color), moved(place));
            }
            let in_front = LightForm::Rectangle {
                center: dvec3(-0.5, 0.5, 0.5),
                right: -0.5 * Vec3::X,
                up: 0.5 * Vec3::Y,
            };
            let light = seen(in_front, vec3(3.0, 0.3, 0.0));
            scene.add_light(light).unwrap();

            let mut picture = picture(&renderer, camera(DVec3::Z), guides);
            renderer.finish(&mut scene, &mut picture, 4).unwrap();
            // The lamp, the sky, the sheet with a color and the black one.
            let pixels = [uvec2(0, 0), uvec2(7, 0), uvec2(4, 4), uvec2(0, 7)].map(index);
            let read = |guide| {
                let values = picture.read_guide(guide).unwrap();
                pixels.map(|pixel| values[pixel])
            };
            let colors = [vec3(1.0, 0.3, 0.0), vec3(0.0, 0.5, 1.0), color, Vec3::ZERO];
            assert_eq!(read(Guide::SurfaceColor), colors);
            let normals = [Vec3::ZERO, Vec3::ZERO, Vec3::Z, Vec3::Z];
            assert_eq!(read(Guide::Normal), normals);
            if guides == Guides::Moving {
                let depths = read(Guide::Depth).map(|depth| depth.x);
                assert_eq!(depths, [0.5, 1e33, 2.0, 2.0]);
                assert_eq!(read(Guide::Roughness)[2..], [Vec3::ONE; 2]);
                assert_eq!(read(Guide::MirrorColor), [Vec3::ZERO; 4]);
            }
        }
    }
}

/// The camera stands between a mirror and a wall behind its back.
#[test]
fn mirrors_and_windows_hand_on_to_what_is_seen_in_them() {
    let (gold, blue) = (vec3(1.0, 0.8, 0.4), vec3(0.2, 0.3, 0.9));
    let clear = |is_thin| {
        made_of(OpenPbr {
            transmission_weight: 1.0,
            specular_roughness: 0.0,
            geometry_thin_walled: is_thin,
            ..Default::default()
        })
    };
    // The wall is behind the camera, or behind a pane without an inside or a block of glass.
    let bright = gold.element_sum() / 3.0;
    let cases = [
        (sheet(), metal(gold, 0.0), 3.0, gold * blue, bright),
        (sheet(), clear(true), -3.0, 0.92 * blue, 0.92),
        (cube(), clear(false), -3.0, 0.92 * blue, 0.92),
    ];
    for search in searches() {
        for (mesh, glass, wall, color, share) in cases.clone() {
            let mut renderer = renderer(search);
            let mut scene = renderer.new_scene().unwrap();
            let front = add(&mut scene, &mesh, glass, moved(-DVec3::Z));
            let wall = moved(dvec3(0.0, 0.0, wall)) * DAffine3::from_scale(DVec3::splat(50.0));
            add(&mut scene, &sheet(), Material::matte(blue), wall);

            let mut still = picture(&renderer, camera(DVec3::Z), Guides::Still);
            renderer.finish(&mut scene, &mut still, 256).unwrap();
            // The wall faces the light that comes to the camera in the end.
            let normal = share * vec3(0.0, 0.0, if wall.translation.z > 0.0 { -1.0 } else { 1.0 });
            let middle = index(uvec2(4, 4));
            for (guide, right) in [(Guide::SurfaceColor, color), (Guide::Normal, normal)] {
                let ours = still.read_guide(guide).unwrap()[middle];
                assert!(
                    ours.abs_diff_eq(right, 0.02),
                    "{guide:?}: {ours}, not {right}"
                );
            }

            // Ordinary motion guides describe the first surface.
            let mut moving = picture(&renderer, camera(DVec3::Z), Guides::Moving);
            renderer.finish(&mut scene, &mut moving, 1).unwrap();
            let read = |guide| moving.read_guide(guide).unwrap()[middle];
            assert_eq!(read(Guide::SurfaceColor), Vec3::ZERO);
            assert!(read(Guide::Normal).abs_diff_eq(Vec3::Z, 1e-6));
            assert!(read(Guide::Roughness).x < 0.01);
            let depth = if mesh == cube() { 1.5 } else { 2.0 };
            assert_eq!(read(Guide::Depth).x, depth);
            let mirrored = read(Guide::MirrorColor);
            let right = if share == 0.92 { Vec3::ONE } else { gold };
            assert!(mirrored.abs_diff_eq(right, 0.01), "{mirrored}, not {right}");

            // With optical guides only color goes on. Use the same sample count
            // and Fresnel tolerance as the still, including total internal reflection.
            moving.use_optical_guides(true);
            renderer.finish(&mut scene, &mut moving, 256).unwrap();
            let read = |guide| moving.read_guide(guide).unwrap()[middle];
            let through = read(Guide::SurfaceColor);
            assert!(through.abs_diff_eq(color, 0.02), "{through} vs {color}");
            assert_eq!(read(Guide::Depth).x, depth);
            assert!(read(Guide::Normal).abs_diff_eq(Vec3::Z, 1e-6));
            assert!(read(Guide::Roughness).x < 0.01);
            assert_eq!(read(Guide::Motion), Vec3::ZERO);
            let hit = moving.read_first_hits().unwrap()[middle];
            assert_eq!(hit.seen, Some(crate::Seen::Object(front)));
            assert_eq!(hit.depth, depth);
        }
    }
}

/// What shines counts with the color that the mirror gives it.
#[test]
fn mirrors_show_the_color_of_the_sky() {
    let gold = vec3(1.0, 0.8, 0.4);
    let mut renderer = renderer(RaySearch::Software);
    let mut scene = renderer.new_scene().unwrap();
    scene.set_sky(Sky::even(vec3(0.5, 7.0, 0.2))).unwrap();
    add(&mut scene, &sheet(), metal(gold, 0.0), moved(-DVec3::Z));
    let mut picture = picture(&renderer, camera(DVec3::Z), Guides::Still);
    renderer.finish(&mut scene, &mut picture, 4).unwrap();
    let color = picture.read_guide(Guide::SurfaceColor).unwrap()[index(uvec2(4, 4))];
    let right = gold * vec3(0.5, 1.0, 0.2);
    assert!(color.abs_diff_eq(right, 0.01), "{color}, not {right}");
}

/// Bumps are details that a noise remover should not take away.
#[test]
fn bumps_show_in_the_normals() {
    let mut renderer = renderer(RaySearch::Software);
    let leaning = vec3(0.3, -0.2, 1.0).normalize();
    for mut material in [Material::matte(Vec3::ONE), Material::default()] {
        let normal = material.network.add(Step::color(leaning));
        material.network.set(Setting::Normal, normal);
        let mut scene = renderer.new_scene().unwrap();
        add(&mut scene, &sheet(), material, moved(-DVec3::Z));
        for guides in [Guides::Still, Guides::Moving] {
            let mut picture = picture(&renderer, camera(DVec3::Z), guides);
            renderer.finish(&mut scene, &mut picture, 1).unwrap();
            let normal = picture.read_guide(Guide::Normal).unwrap()[index(uvec2(4, 4))];
            assert!(normal.abs_diff_eq(leaning, 1e-3), "{normal}, not {leaning}");
        }
    }
}

/// In rough metal nobody can see anything else. This one is just as rough as it takes, because
/// light would meet the bumps of rougher metal twice.
#[test]
fn rough_metal_shows_itself() {
    let color = vec3(1.0, 0.8, 0.4);
    let mut renderer = renderer(RaySearch::Software);
    for guides in [Guides::Still, Guides::Moving] {
        let mut scene = renderer.new_scene().unwrap();
        scene.set_sky(Sky::even(Vec3::ONE)).unwrap();
        let in_front = moved(dvec3(0.0, 0.0, -1.0));
        add(&mut scene, &sheet(), metal(color, 0.4), in_front);
        let mut picture = picture(&renderer, camera(DVec3::Z), guides);
        renderer.finish(&mut scene, &mut picture, 1).unwrap();
        let read = |guide| picture.read_guide(guide).unwrap()[index(uvec2(4, 4))];
        assert!(read(Guide::SurfaceColor).abs_diff_eq(color, 0.01));
        assert!(read(Guide::Normal).abs_diff_eq(Vec3::Z, 1e-6));
        if guides == Guides::Moving {
            assert_eq!(read(Guide::MirrorColor), Vec3::ZERO);
            assert!((read(Guide::Roughness).x - 0.4).abs() < 1e-3);
        }
    }
}

/// Its own light counts like its color, up to what a white surface has.
#[test]
fn what_glows_has_the_color_of_its_light() {
    let mut renderer = renderer(RaySearch::Software);
    for (guides, luminance) in [
        (Guides::Still, 0.5),
        (Guides::Moving, 0.5),
        (Guides::Still, 9.0),
    ] {
        let mut material = Material::matte(vec3(0.2, 0.1, 0.0));
        material.settings.emission_luminance = luminance;
        material.settings.emission_color = vec3(0.0, 0.5, 1.0);
        let mut scene = renderer.new_scene().unwrap();
        add(&mut scene, &sheet(), material, moved(-DVec3::Z));
        let mut picture = picture(&renderer, camera(DVec3::Z), guides);
        renderer.finish(&mut scene, &mut picture, 2).unwrap();
        let color = picture.read_guide(Guide::SurfaceColor).unwrap()[index(uvec2(4, 4))];
        let right = if luminance == 0.5 {
            vec3(0.2, 0.35, 0.5)
        } else {
            vec3(0.2, 1.0, 1.0)
        };
        assert!(color.abs_diff_eq(right, 1e-6), "{color}, not {right}");
    }
}

/// A smooth coat is a mirror, but most of the light comes from what is below it.
#[test]
fn a_coat_covers_what_it_covers() {
    let red = vec3(0.9, 0.2, 0.1);
    let mut material = Material::matte(red);
    material.settings.coat_weight = 1.0;
    material.settings.coat_roughness = 0.0;
    material.settings.coat_darkening = 0.0;
    let mut renderer = renderer(RaySearch::Software);
    let mut scene = renderer.new_scene().unwrap();
    add(&mut scene, &sheet(), material, moved(-DVec3::Z));
    let mut picture = picture(&renderer, camera(DVec3::Z), Guides::Moving);
    renderer.finish(&mut scene, &mut picture, 1).unwrap();
    let read = |guide| picture.read_guide(guide).unwrap()[index(uvec2(4, 4))];
    // Of glass that light bends by 1.6.
    let mirrored = (0.6_f32 / 2.6).powi(2);
    let (color, mirror_color) = (read(Guide::SurfaceColor), read(Guide::MirrorColor));
    assert!(
        mirror_color.abs_diff_eq(Vec3::splat(mirrored), 0.003),
        "{mirror_color}"
    );
    assert!(color.abs_diff_eq((1.0 - mirrored) * red, 0.02), "{color}");
    let share = color.element_sum() / (color + mirror_color).element_sum();
    assert!((read(Guide::Roughness).x - share).abs() < 0.01);
}

/// The part of the light that a surface sends on is known from its settings, or nearly so. Under
/// a white sky, its picture shows the same.
#[test]
fn colors_are_as_bright_as_the_material() {
    let mut renderer = renderer(RaySearch::Software);
    let mut scene = renderer.new_scene().unwrap();
    scene.set_sky(Sky::even(Vec3::ONE)).unwrap();
    let id = add(
        &mut scene,
        &sheet(),
        Material::default(),
        moved(DVec3::ZERO),
    );
    let id = scene.object(id).unwrap().material;
    let mut off = std::collections::BTreeMap::<_, Vec<f32>>::new();
    for (name, case) in cases() {
        let settings = OpenPbr {
            emission_luminance: 0.0,
            ..case.question.settings()
        };
        let has_inside = settings.transmission_weight > 0.0 || settings.subsurface_weight > 0.0;
        if has_inside && !settings.geometry_thin_walled {
            continue;
        }
        scene.set_material(id, made_of(settings)).unwrap();
        for tilt in [0.0, 60.0_f64] {
            let turn = DAffine3::from_rotation_x(-tilt.to_radians());
            let to_world = turn * DAffine3::from_translation(DVec3::Z);
            let camera = Camera::centered(to_world, Projection::Parallel, 0.01, 1.0);
            let mut picture = renderer.new_picture(uvec2(64, 64), camera).unwrap();
            picture.set_guides(Guides::Moving).unwrap();
            picture.set_bounces(1);
            renderer.finish(&mut scene, &mut picture, 4).unwrap();
            let mean = |colors: Vec<Vec3>| colors.iter().sum::<Vec3>() / colors.len() as f32;
            let light = mean(picture.read_color().unwrap());
            let [even, sharp] = [Guide::SurfaceColor, Guide::MirrorColor]
                .map(|guide| mean(picture.read_guide(guide).unwrap()));
            let error = (even + sharp - light).abs().max_element();
            off.entry(name).or_default().push(error);
        }
    }
    assert_eq!(off.len(), 7);
    for (name, errors) in off {
        let worst = errors.iter().copied().fold(0.0, f32::max);
        let mean = errors.iter().sum::<f32>() / errors.len() as f32;
        // Rough surfaces mirror less at flat angles than this knows.
        assert!(
            worst < 0.14 && mean < 0.05,
            "{name}: {worst}, {mean} on average"
        );
    }
}

/// Whoever cleans a picture can treat skin like something matte: guides know nothing of the way that
/// light takes below it.
#[test]
fn skin_has_the_guides_of_something_matte() {
    let mut renderer = renderer(RaySearch::Software);
    let mut scene = renderer.new_scene().unwrap();
    let id = add(
        &mut scene,
        &sheet(),
        Material::default(),
        moved(DVec3::ZERO),
    );
    let id = scene.object(id).unwrap().material;
    let turn = DAffine3::from_rotation_x(-60.0_f64.to_radians());
    let to_world = turn * DAffine3::from_translation(DVec3::Z);
    let camera = Camera::centered(to_world, Projection::Parallel, 0.01, 1.0);
    let mut kinds = std::collections::BTreeSet::new();
    for (name, case) in cases() {
        let settings = case.question.settings();
        if settings.subsurface_weight == 0.0 || settings.geometry_thin_walled {
            continue;
        }
        kinds.insert(name);
        let mut guides = |subsurface_radius| {
            let settings = OpenPbr {
                subsurface_radius,
                ..settings
            };
            scene.set_material(id, made_of(settings)).unwrap();
            let mut picture = renderer.new_picture(uvec2(8, 8), camera).unwrap();
            picture.set_guides(Guides::Moving).unwrap();
            picture.set_bounces(0);
            renderer.finish(&mut scene, &mut picture, 1).unwrap();
            [
                Guide::SurfaceColor,
                Guide::MirrorColor,
                Guide::Normal,
                Guide::Roughness,
            ]
            .map(|guide| picture.read_guide(guide).unwrap())
            .concat()
        };
        let (skin, matte) = (guides(0.1), guides(0.0));
        let mut both = skin.iter().zip(&matte);
        assert!(
            both.all(|(skin, matte)| skin.abs_diff_eq(*matte, 1e-4)),
            "{name}: {skin:?}, not {matte:?}"
        );
    }
    assert!(!kinds.is_empty());
}

/// What a camera sees in a picture of a certain size.
#[derive(Clone, Copy)]
struct View {
    camera: Camera,
    size: UVec2,
}

impl View {
    /// Where a place in the world is, in pixels from the upper left corner.
    fn place_of(&self, place: DVec3) -> DVec2 {
        let camera = &self.camera;
        let seen = camera.to_world.inverse().transform_point3(place);
        let on_window = match camera.projection {
            Projection::Perspective => seen.truncate() / -seen.z,
            Projection::Parallel => seen.truncate(),
        };
        let [low, high] = self.window();
        let share = (on_window - low) / (high - low);
        DVec2::new(share.x, 1.0 - share.y) * self.size.as_dvec2()
    }

    /// The place in the world that is seen there, at a depth.
    fn place_at(&self, pixel: DVec2, depth: f64) -> DVec3 {
        let share = pixel / self.size.as_dvec2();
        let [low, high] = self.window();
        let on_window = low + (high - low) * DVec2::new(share.x, 1.0 - share.y);
        let place = match self.camera.projection {
            Projection::Perspective => depth * on_window,
            Projection::Parallel => on_window,
        };
        let to_world = &self.camera.to_world;
        to_world.transform_point3(place.extend(-depth))
    }

    fn window(&self) -> [DVec2; 2] {
        [self.camera.window_low, self.camera.window_high].map(|corner| corner.as_dvec2())
    }
}

/// A box in front of a wall, with some sky around them. All of it can move.
struct Moves {
    renderer: Renderer,
    scene: Scene,
    cube: ObjectId,
    wall: ObjectId,
}

impl Moves {
    /// They can be told apart by their color.
    const CUBE: f32 = 0.25;
    const WALL: f32 = 0.5;

    fn new(search: RaySearch) -> Self {
        let renderer = renderer(search);
        let mut scene = renderer.new_scene().unwrap();
        scene.set_sky(Sky::even(Vec3::ONE)).unwrap();
        let [cube_color, wall_color] =
            [Self::CUBE, Self::WALL].map(|gray| Material::matte(Vec3::splat(gray)));
        let behind = moved(dvec3(1.0, 0.0, -3.0)) * DAffine3::from_scale(DVec3::splat(3.0));
        let wall = add(&mut scene, &sheet(), wall_color, behind);
        let cube = add(&mut scene, &cube(), cube_color, moved(DVec3::ZERO));
        Self {
            renderer,
            scene,
            cube,
            wall,
        }
    }

    fn picture(&self, camera: Camera, size: UVec2) -> Picture {
        let mut picture = self.renderer.new_picture(size, camera).unwrap();
        picture.set_guides(Guides::Moving).unwrap();
        picture.set_place_in_pixel(Some(Vec2::ZERO));
        picture
    }

    fn place(&mut self, id: ObjectId, to_world: DAffine3) {
        let object = Object {
            to_world,
            ..*self.scene.object(id).unwrap()
        };
        self.scene.set_object(id, object).unwrap();
    }

    fn draw(&mut self, picture: &mut Picture) {
        self.renderer.finish(&mut self.scene, picture, 1).unwrap();
    }

    /// Compares every pixel with what follows from the places of camera and box in the picture
    /// before. Returns how many pixels show the box, the wall and the sky.
    fn check(&self, picture: &Picture, before: (View, DAffine3)) -> [u32; 3] {
        let (view_before, cube_before) = before;
        let size = picture.size();
        let camera = *picture.camera();
        let view = View { camera, size };
        let to_cube = self.scene.object(self.cube).unwrap().to_world.inverse();
        let read = |guide| picture.read_guide(guide).unwrap();
        let (colors, depths) = (read(Guide::SurfaceColor), read(Guide::Depth));
        let mut count = [0; 3];
        for (i, motion) in read(Guide::Motion).into_iter().enumerate() {
            let pixel = uvec2(i as u32 % size.x, i as u32 / size.x).as_dvec2() + 0.5;
            let pixel = pixel + picture.place_in_pixel().unwrap().as_dvec2();
            let is_sky = colors[i].x == 1.0;
            // The sky is so far away that it moves only when the camera turns.
            let depth = if is_sky { 1e12 } else { f64::from(depths[i].x) };
            let now = view.place_at(pixel, depth);
            let is_cube = colors[i].x == Self::CUBE;
            let then = if is_cube {
                cube_before.transform_point3(to_cube.transform_point3(now))
            } else {
                now
            };
            let mut right = view_before.place_of(then) - pixel;
            if is_sky && camera.projection == Projection::Parallel {
                // Then every pixel shows the same place of the sky.
                right = DVec2::ZERO;
            }
            let ours = motion.truncate().as_dvec2();
            assert!(ours.abs_diff_eq(right, 2e-3), "{i}: {ours}, not {right}");
            count[if is_sky { 2 } else { usize::from(!is_cube) }] += 1;
        }
        count
    }
}

/// Every pixel knows where the same place was in the picture before.
#[test]
fn motion_leads_to_the_same_place_in_the_picture_before() {
    let size = uvec2(32, 32);
    let turned = DAffine3::from_rotation_y(0.2) * DAffine3::from_rotation_x(-0.1);
    let straight = camera(dvec3(0.0, 0.0, 2.0));
    let aside = Camera {
        to_world: moved(dvec3(0.3, -0.2, 2.5)) * turned,
        ..straight
    };
    // What is straight ahead is not in the middle, and left is right.
    let odd = Camera {
        window_low: vec2(1.2, -0.7),
        window_high: vec2(-0.9, 1.0),
        ..aside
    };
    let parallel = |camera: Camera| Camera {
        projection: Projection::Parallel,
        window_low: 4.0 * camera.window_low,
        window_high: 4.0 * camera.window_high,
        ..camera
    };
    let cameras = [
        [straight, straight],
        [straight, aside],
        [aside, odd],
        [parallel(straight), parallel(aside)],
    ];
    for search in searches() {
        // Far away from the origin, small numbers have to do as well.
        for away in [DVec3::ZERO, dvec3(4e5, -3e5, 2e5)].map(moved) {
            for pair in cameras {
                let mut moves = Moves::new(search);
                let (cube, wall) = (moves.cube, moves.wall);
                let place = moves.scene.object(wall).unwrap().to_world;
                moves.place(wall, away * place);
                let places = [
                    away,
                    away * moved(dvec3(0.25, -0.1, 0.4)) * turned,
                    away * moved(dvec3(0.5, 0.1, 0.2)) * DAffine3::from_scale(DVec3::splat(1.3)),
                ];
                let [first, second] = pair.map(|camera| Camera {
                    to_world: away * camera.to_world,
                    ..camera
                });
                let mut picture = moves.picture(first, size);
                moves.place(cube, places[0]);
                moves.draw(&mut picture);
                for (i, now) in [second, first].into_iter().enumerate() {
                    let camera = *picture.camera();
                    moves.place(cube, places[i + 1]);
                    picture.set_camera(now);
                    // Where the lines of sight are in their pixels is no motion.
                    picture.set_place_in_pixel(Some(i as f32 * vec2(0.3, -0.2)));
                    moves.draw(&mut picture);
                    let count = moves.check(&picture, (View { camera, size }, places[i]));
                    assert!(count.iter().all(|pixels| *pixels > 10), "{count:?}");
                }
            }
        }
    }
}

/// How a sheet with so many squares on each side is bent, and where it is.
#[derive(Clone, Copy)]
struct Pose {
    squares: u32,
    bend: f32,
    to_world: DAffine3,
}

impl Pose {
    fn points(&self) -> Vec<Vec3> {
        let side = self.squares + 1;
        let points = (0..side * side).map(|number| {
            let place = |at: u32| at as f32 / self.squares as f32 - 0.5;
            let (x, y) = (place(number % side), place(number / side));
            let (sin, cos) = (3.0 * x + 2.0 * y).sin_cos();
            vec3(x + 0.1 * self.bend * cos, y, self.bend * sin)
        });
        points.collect()
    }

    /// Each square has two, and there are two ways to cut it.
    fn triangles(&self, the_other_way: bool) -> Vec<[u32; 3]> {
        let side = self.squares + 1;
        let squares = (0..self.squares * self.squares).flat_map(|number| {
            let a = number / self.squares * side + number % self.squares;
            let [b, c, d] = [a + 1, a + side + 1, a + side];
            if the_other_way {
                [[a, b, d], [b, c, d]]
            } else {
                [[a, b, c], [a, c, d]]
            }
        });
        squares.collect()
    }

    /// What was at the same place of the sheet as what a ray meets now. Tests one triangle after
    /// the other.
    fn before(&self, now: &Pose, triangles: &[[u32; 3]], from: DVec3, to: DVec3) -> Option<DVec3> {
        let [now_at, before_at] = [now, self].map(|pose| {
            let points = pose.points().into_iter();
            let points = points.map(|point| pose.to_world.transform_point3(point.as_dvec3()));
            points.collect::<Vec<_>>()
        });
        let mut nearest = (f64::INFINITY, None);
        for triangle in triangles {
            let [a, b, c] = triangle.map(|corner| now_at[corner as usize]);
            let [ab, ac, way] = [b - a, c - a, to - from];
            let across = way.cross(ac);
            let one_by = ab.dot(across).recip();
            let v = (from - a).dot(across) * one_by;
            let along = (from - a).cross(ab);
            let w = way.dot(along) * one_by;
            let distance = ac.dot(along) * one_by;
            let is_met = v.min(w).min(1.0 - v - w) >= 0.0 && distance > 0.0;
            if is_met && distance < nearest.0 {
                let [a, b, c] = triangle.map(|corner| before_at[corner as usize]);
                nearest = (distance, Some(a + v * (b - a) + w * (c - a)));
            }
        }
        nearest.1
    }
}

/// A sheet that bends has another motion at every place.
#[test]
fn what_bends_knows_where_each_of_its_places_was() {
    let size = uvec2(32, 32);
    let mut renderer = renderer(RaySearch::Software);
    let mut scene = renderer.new_scene().unwrap();
    scene.set_sky(Sky::even(Vec3::ONE)).unwrap();
    let pose = |squares, bend, step| Pose {
        squares,
        bend,
        to_world: moved(dvec3(0.1 * step, -0.05 * step, 0.0)) * DAffine3::from_rotation_z(step),
    };
    let set = |scene: &mut Scene, id, triangles: &[[u32; 3]], pose: &Pose| {
        let object: Object = *scene.object(id).unwrap();
        let shape = Shape {
            points: &pose.points(),
            triangles,
            normals: None,
            named: &[],
        };
        scene.set_shape(object.shape, &shape).unwrap();
        let to_world = pose.to_world;
        scene.set_object(id, Object { to_world, ..object }).unwrap();
    };
    let gray = || Material::matte(Vec3::splat(0.5));
    let id = add(&mut scene, &sheet(), gray(), DAffine3::IDENTITY);
    let mut before = pose(6, 0.0, 0.0);
    set(&mut scene, id, &before.triangles(false), &before);
    let first = camera(0.7 * DVec3::Z);
    let mut picture = renderer.new_picture(size, first).unwrap();
    picture.set_guides(Guides::Moving).unwrap();
    picture.set_place_in_pixel(Some(Vec2::ZERO));
    renderer.finish(&mut scene, &mut picture, 1).unwrap();

    for (step, (squares, bend, the_other_way)) in [
        (6, 0.2, false),
        // Bent so much that somebody cuts the squares the other way.
        (6, -0.3, true),
        (6, -0.3, true),
        // Now with other points. Only the motion of the object counts.
        (9, 0.3, false),
        (9, 0.1, false),
    ]
    .into_iter()
    .enumerate()
    {
        let step = step as f64 + 1.0;
        let now = pose(squares, bend, 0.05 * step);
        let triangles = now.triangles(the_other_way);
        // Nobody has seen this one.
        let unseen = pose(squares, 5.0 * bend, 0.0);
        set(&mut scene, id, &triangles, &unseen);
        set(&mut scene, id, &triangles, &now);
        // These would like to have the room of the old points.
        for _ in 0..3 {
            add(
                &mut scene,
                &(unseen.points(), triangles.clone()),
                gray(),
                moved(9.0 * DVec3::Z),
            );
        }
        let camera_before = *picture.camera();
        picture.set_camera(camera(dvec3(0.02 * step, 0.0, 0.7)));
        renderer.finish(&mut scene, &mut picture, 1).unwrap();

        let [view, view_before] =
            [*picture.camera(), camera_before].map(|camera| View { camera, size });
        if before.squares != now.squares {
            before = Pose {
                to_world: before.to_world,
                ..now
            };
        }
        let mut met = 0;
        for (i, motion) in picture
            .read_guide(Guide::Motion)
            .unwrap()
            .iter()
            .enumerate()
        {
            let pixel = uvec2(i as u32 % size.x, i as u32 / size.x).as_dvec2() + 0.5;
            let [from, to] = [0.0, 1.0].map(|depth| view.place_at(pixel, depth));
            if let Some(then) = before.before(&now, &triangles, from, to) {
                let right = view_before.place_of(then) - pixel;
                let ours = motion.truncate().as_dvec2();
                assert!(
                    ours.abs_diff_eq(right, 2e-3),
                    "step {step}, {i}: {ours}, not {right}"
                );
                met += 1;
            }
        }
        assert!(met > 300, "{met}");
        before = now;
    }
}

/// Numbers that should be equal are often only close to each other, but not here.
#[test]
fn what_stands_still_has_no_motion_at_all() {
    for search in searches() {
        let mut moves = Moves::new(search);
        let turned = moved(dvec3(0.1, 0.2, 0.3)) * DAffine3::from_rotation_y(0.7);
        moves.place(moves.cube, turned);
        let mut picture = moves.picture(camera(2.0 * DVec3::Z), uvec2(32, 32));
        for step in 0..3 {
            // Something has to change, or it stays the same picture.
            let gray = Sky::even(Vec3::splat(step as f32));
            moves.scene.set_sky(gray).unwrap();
            moves.draw(&mut picture);
            let motions = picture.read_guide(Guide::Motion).unwrap();
            assert_eq!(largest_error(&motions, Vec3::ZERO), 0.0);
        }
    }
}

/// It may have the place in the scene's tables that something else had before.
#[test]
fn what_is_new_has_always_been_there() {
    let mut moves = Moves::new(RaySearch::Software);
    let mut picture = moves.picture(camera(2.0 * DVec3::Z), uvec2(32, 32));
    moves.draw(&mut picture);
    let old = *moves.scene.object(moves.cube).unwrap();
    moves.scene.remove_object(moves.cube).unwrap();
    // The tables have had no room for all of these.
    for i in 0..100 {
        let to_world = moved(dvec3(0.02 * f64::from(i) - 1.0, 0.0, 0.0));
        moves.scene.add_object(Object { to_world, ..old }).unwrap();
    }
    for gray in [0.5, 0.6] {
        moves.scene.set_sky(Sky::even(Vec3::splat(gray))).unwrap();
        moves.draw(&mut picture);
        let motions = picture.read_guide(Guide::Motion).unwrap();
        assert_eq!(largest_error(&motions, Vec3::ZERO), 0.0);
    }
}

/// The card counts all places from an origin that follows the camera when it goes far away.
#[test]
fn a_long_way_changes_nothing() {
    let mut moves = Moves::new(RaySearch::Software);
    let size = uvec2(32, 32);
    let near = camera(2.0 * DVec3::Z);
    let mut picture = moves.picture(near, size);
    moves.draw(&mut picture);
    let far = Camera {
        to_world: moved(150.0 * DVec3::Z),
        window_low: 0.02 * near.window_low,
        window_high: 0.02 * near.window_high,
        ..near
    };
    picture.set_camera(far);
    // The wall and the sky were there before, and this box is new.
    let cube = *moves.scene.object(moves.cube).unwrap();
    moves.scene.remove_object(moves.cube).unwrap();
    moves.cube = moves.scene.add_object(cube).unwrap();
    moves.draw(&mut picture);
    let view = View { camera: near, size };
    let count = moves.check(&picture, (view, cube.to_world));
    assert!(count.iter().all(|pixels| *pixels > 10), "{count:?}");
}

/// Nobody has seen what was half drawn when the world changed again.
#[test]
fn motion_starts_at_the_last_whole_picture() {
    let mut moves = Moves::new(RaySearch::Software);
    let size = uvec2(64, 32);
    let first = camera(2.0 * DVec3::Z);
    let mut picture = moves.picture(first, size);
    moves.draw(&mut picture);
    for step in 1..=3 {
        let step = f64::from(step);
        moves.place(moves.cube, moved(dvec3(0.1 * step, 0.0, 0.0)));
        picture.set_camera(camera(dvec3(0.0, 0.1 * step, 2.0)));
        let Moves {
            renderer, scene, ..
        } = &mut moves;
        // One slice, and the picture needs two.
        let advanced = renderer.advance(scene, &mut picture, Duration::ZERO);
        advanced.unwrap();
        assert_eq!(picture.samples(), 0);
    }
    moves.draw(&mut picture);
    let view = View {
        camera: first,
        size,
    };
    moves.check(&picture, (view, moved(DVec3::ZERO)));
}

/// After the card was restarted, nobody knows what was in the picture before.
#[test]
fn what_got_lost_is_no_picture_before() {
    let mut moves = Moves::new(RaySearch::Software);
    let mut picture = moves.picture(camera(2.0 * DVec3::Z), uvec2(32, 32));
    moves.draw(&mut picture);
    picture.lose_a_slice();
    picture.set_camera(camera(3.0 * DVec3::Z));
    let error = moves.renderer.finish(&mut moves.scene, &mut picture, 1);
    assert!(matches!(error, Err(Error::LostWork)), "{error:?}");
    picture.set_camera(camera(4.0 * DVec3::Z));
    moves.draw(&mut picture);
    let motions = picture.read_guide(Guide::Motion).unwrap();
    assert_eq!(largest_error(&motions, Vec3::ZERO), 0.0);
}

/// What was behind the camera had no place in the picture before.
#[test]
fn what_was_behind_the_camera_comes_from_far_outside() {
    let mut moves = Moves::new(RaySearch::Software);
    let mut picture = moves.picture(camera(-2.0 * DVec3::Z), uvec2(32, 32));
    moves.draw(&mut picture);
    picture.set_camera(camera(2.0 * DVec3::Z));
    moves.draw(&mut picture);
    let motions = picture.read_guide(Guide::Motion).unwrap();
    let on_cube = motions[16 * 32 + 16];
    assert!(on_cube.truncate().max_element() < -20_000.0, "{on_cube}");

    // Now the front of the box was not behind it, but almost.
    picture.set_camera(camera(0.500_001 * DVec3::Z));
    moves.draw(&mut picture);
    picture.set_camera(camera(2.0 * DVec3::Z));
    moves.draw(&mut picture);
    let motions = picture.read_guide(Guide::Motion).unwrap();
    let farthest = largest_error(&motions, Vec3::ZERO);
    assert!((20_000.0..=65_504.0).contains(&farthest), "{farthest}");
}

/// A single one would stay in the picture forever.
#[test]
fn what_is_no_number_does_not_count() {
    let mut renderer = renderer(RaySearch::Software);
    let right = "note_surface(path, index, surface, traits, hit.distance)";
    assert_eq!(SOURCES.shade.matches(right).count(), 1);
    // The second sample does not know how far away it is.
    let wrong = "note_surface(path, index, surface, traits, \
        select(hit.distance, bitcast<f32>(0x7fc00000u + index), slice.sample == 1u))";
    let shade = &SOURCES.shade.replace(right, wrong);
    change(&mut renderer, Sources { shade, ..SOURCES });
    let mut scene = renderer.new_scene().unwrap();
    add(
        &mut scene,
        &sheet(),
        Material::matte(Vec3::ONE),
        moved(-DVec3::Z),
    );
    let mut picture = picture(&renderer, camera(DVec3::Z), Guides::Moving);
    renderer.finish(&mut scene, &mut picture, 4).unwrap();
    let depth = picture.read_guide(Guide::Depth).unwrap()[index(uvec2(4, 4))];
    assert_eq!(depth.x, 0.75 * 2.0);
}

/// Noise removers have to know where a picture has looked, up to a part of a pixel.
#[test]
fn a_picture_looks_where_it_is_told() {
    let mut renderer = renderer(RaySearch::Software);
    let mut scene = renderer.new_scene().unwrap();
    // Its left and its upper edge go through the middles of pixels.
    let to_world = moved(dvec3(1.125, -1.125, 0.0));
    add(&mut scene, &sheet(), Material::matte(Vec3::ONE), to_world);
    let mut picture = picture(&renderer, camera(DVec3::Z), Guides::Still);
    let mut color_at = |place| {
        picture.set_place_in_pixel(place);
        renderer.finish(&mut scene, &mut picture, 16).unwrap();
        let colors = picture.read_guide(Guide::SurfaceColor).unwrap();
        [uvec2(4, 6), uvec2(6, 4)].map(|pixel| colors[index(pixel)].x)
    };
    // In the lower right of the pixels is more of it.
    assert_eq!(color_at(Some(vec2(0.1, 0.1))), [1.0, 1.0]);
    assert_eq!(color_at(Some(vec2(-0.1, 0.1))), [0.0, 1.0]);
    assert_eq!(color_at(Some(vec2(0.1, -0.1))), [1.0, 0.0]);
    // Without a place, they see both.
    let both = color_at(None);
    assert!(
        both.iter().all(|color| (color - 0.5).abs() < 0.1),
        "{both:?}"
    );
}

/// A mirror in focus reflects the opening of the lens toward a ball two
/// meters away. At that distance a radius of 0.04 covers a disc of radius
/// 0.08. A lamp one fourth as wide fills one sixteenth of it. Two equal
/// discs a radius apart share two 120 degree sectors less two triangles.
#[test]
fn a_small_lamp_in_a_mirror_covers_part_of_the_aperture() {
    let mut renderer = renderer(RaySearch::Software);
    let mut camera = camera(DVec3::Z);
    camera.lens = Some(crate::Lens {
        radius: 0.04,
        focus: 1.0,
    });
    let light = vec3(1.0, 4.0, 16.0);
    let overlap = 2.0 / 3.0 - 3.0_f32.sqrt() / (2.0 * std::f32::consts::PI);
    for (offset, radius, fraction) in [
        (0.0, 0.02, 1.0 / 16.0),
        (0.08, 0.08, overlap),
        (0.14, 0.02, 0.0),
    ] {
        let mut scene = renderer.new_scene().unwrap();
        add(
            &mut scene,
            &sheet(),
            metal(Vec3::ONE, 0.0),
            DAffine3::IDENTITY,
        );
        let ball = LightForm::Ball {
            center: dvec3(offset, 0.0, 2.0),
            radius,
        };
        scene.add_light(seen(ball, light)).unwrap();
        let mut moving = picture(&renderer, camera, Guides::Moving);
        moving.set_place_in_pixel(Some(Vec2::splat(-0.5)));
        moving.use_optical_guides(true);
        let at = index(uvec2(4, 4));
        renderer.finish(&mut scene, &mut moving, 1).unwrap();
        let seen = moving.read_color().unwrap()[at] / light;
        // The test treats the sphere as a planar disc. At 0.04 radians
        // that costs less than 0.002, including the offset of the ray.
        assert!(
            seen.abs_diff_eq(Vec3::splat(fraction), 0.002),
            "{offset}: {seen} instead of {fraction}"
        );
        add(
            &mut scene,
            &sheet(),
            Material::matte(Vec3::ZERO),
            moved(1.5 * DVec3::Z),
        );
        moving.start_over();
        renderer.finish(&mut scene, &mut moving, 1).unwrap();
        assert_eq!(moving.read_color().unwrap()[at], Vec3::ZERO);
    }
}

/// The lens stays on the camera. A motion filter asking for a sharp input
/// sees one side of a straight edge. The ordinary picture integrates both.
#[test]
fn only_the_optical_input_uses_a_pinhole() {
    let mut renderer = renderer(RaySearch::Software);
    let mut scene = renderer.new_scene().unwrap();
    let wall = moved(dvec3(1.125, 0.0, 0.0));
    let id = add(&mut scene, &sheet(), Material::matte(Vec3::ONE), wall);
    let mut lens = camera(DVec3::Z);
    lens.lens = Some(crate::Lens {
        radius: 0.3,
        focus: 2.0,
    });
    let middle = index(uvec2(4, 4));
    let mut moving = picture(&renderer, lens, Guides::Moving);
    // Just inside the edge. A radius of 0.15 at the wall easily straddles it.
    moving.set_place_in_pixel(Some(vec2(0.01, 0.0)));
    moving.use_optical_guides(true);
    renderer.finish(&mut scene, &mut moving, 32).unwrap();
    assert_eq!(moving.camera(), &lens);
    assert_eq!(
        moving.read_guide(Guide::SurfaceColor).unwrap()[middle],
        Vec3::ONE
    );
    assert_eq!(
        moving.read_first_hits().unwrap()[middle].seen,
        Some(crate::Seen::Object(id))
    );

    moving.use_optical_guides(false);
    assert_eq!(moving.samples(), 0);
    renderer.finish(&mut scene, &mut moving, 64).unwrap();
    let gray = moving.read_guide(Guide::SurfaceColor).unwrap()[middle];
    // The edge bisects the aperture to within a few percent. Allow the same
    // sampling error as in a_picture_looks_where_it_is_told.
    assert!(gray.abs_diff_eq(Vec3::splat(0.5), 0.1), "{gray:?}");
}

/// Looking straight into a glass half space backed by black. Even a single
/// sample knows the reflection, ((1.5 - 1) / (1.5 + 1))² = 4%. The occasional
/// mirror path must not add that sky a second time. A wall behind the camera
/// hides it from the reflection as well.
#[test]
fn a_clear_front_reflects_the_sky_once_and_only_when_visible() {
    let mut renderer = renderer(RaySearch::Software);
    let mut scene = renderer.new_scene().unwrap();
    let sky = vec3(1.0, 3.0, 0.5);
    scene.set_sky(Sky::even(sky)).unwrap();
    let camera = Camera::centered(moved(DVec3::Z), Projection::Parallel, 0.5, 1.0);
    let mut moving = picture(&renderer, camera, Guides::Moving);
    moving.use_optical_guides(true);
    let glass = made_of(OpenPbr {
        transmission_weight: 1.0,
        specular_roughness: 0.0,
        specular_ior: 1.5,
        ..Default::default()
    });
    add(&mut scene, &sheet(), glass, DAffine3::IDENTITY);
    let black = Material::matte(Vec3::ZERO);
    add(&mut scene, &sheet(), black.clone(), moved(-DVec3::Z));
    for blocked in [false, true] {
        if blocked {
            add(&mut scene, &sheet(), black.clone(), moved(2.0 * DVec3::Z));
            moving.start_over();
        }
        let expected = if blocked { Vec3::ZERO } else { sky * 0.04 };
        for samples in [1, 64] {
            renderer.finish(&mut scene, &mut moving, samples).unwrap();
            for light in moving.read_color().unwrap() {
                assert!(
                    light.abs_diff_eq(expected, 0.0002),
                    "{blocked}, {samples}, {light}"
                );
            }
            assert!(
                moving
                    .read_guide(Guide::Motion)
                    .unwrap()
                    .iter()
                    .all(|v| v.z == 0.0)
            );
        }
    }
}

/// The reflection that the first interface reports exactly and the paths that
/// enter a lossless block must together return the entire sky. This also checks
/// paths that reflect again inside the block.
#[test]
fn clear_glass_disappears_in_even_light() {
    let mut renderer = renderer(RaySearch::Software);
    let mut scene = renderer.new_scene().unwrap();
    let sky = vec3(1.0, 3.0, 0.5);
    scene.set_sky(Sky::even(sky)).unwrap();
    let glass = made_of(OpenPbr {
        transmission_weight: 1.0,
        specular_roughness: 0.0,
        specular_ior: 1.5,
        ..Default::default()
    });
    add(&mut scene, &cube(), glass, moved(-DVec3::Z));
    let parallel = Camera::centered(moved(DVec3::Z), Projection::Parallel, 0.25, 1.0);
    let mut lens = Camera::centered(moved(DVec3::Z), Projection::Perspective, 0.1, 1.0);
    lens.lens = Some(crate::Lens {
        radius: 0.04,
        focus: 1.5,
    });
    for camera in [parallel, lens] {
        let mut moving = picture(&renderer, camera, Guides::Moving);
        moving.use_optical_guides(true);
        renderer.finish(&mut scene, &mut moving, 64).unwrap();
        let light = moving.read_color().unwrap();
        let returned = light.iter().sum::<Vec3>() / light.len() as f32 / sky;
        // Near normal incidence the 4% reflection can take the place of
        // transmission. Five standard errors in 64 x 64 paths are 0.0154.
        assert!(
            returned.abs_diff_eq(Vec3::ONE, 0.016),
            "{camera:?}: {returned}"
        );
    }
}

/// The color of fog is the part of the light that is not lost when it turns there.
#[test]
fn fog_has_the_color_of_its_light() {
    let color = vec3(0.9, 0.6, 0.2);
    let fog = Block {
        scattering: 20.0 * color,
        ..Block::around(DVec3::ZERO, DVec3::splat(10.0), 20.0 * (1.0 - color))
    };
    let mut renderer = renderer(RaySearch::Software);
    let mut scene = renderer.new_scene().unwrap();
    scene.set_sky(Sky::even(Vec3::ONE)).unwrap();
    fog.add_to(&mut scene, fog.settings());
    for guides in [Guides::Still, Guides::Moving] {
        let mut picture = picture(&renderer, camera(DVec3::ZERO), guides);
        renderer.finish(&mut scene, &mut picture, 4).unwrap();
        let colors = picture.read_guide(Guide::SurfaceColor).unwrap();
        let is_right = |ours: &Vec3| ours.abs_diff_eq(color, 0.01);
        assert!(colors.iter().all(is_right), "{guides:?}: {colors:?}");
    }
}

/// Somebody who does not want them gets the same picture, bit by bit.
#[test]
fn guides_change_nothing_else() {
    let mut renderer = renderer(RaySearch::Software);
    let mut scene = renderer.new_scene().unwrap();
    scene.set_sky(Sky::even(vec3(0.3, 0.5, 0.7))).unwrap();
    let (_, coated) = cases().filter(|(name, _)| *name == "coat").nth(3).unwrap();
    let coated = made_of(coated.question.settings());
    let in_front = moved(dvec3(0.7, 0.2, -0.5));
    add(&mut scene, &sheet(), coated, in_front);
    let white = Material::matte(Vec3::ONE);
    add(&mut scene, &cube(), white, moved(-DVec3::Z));
    // The first thing that the camera sees may touch another one.
    let pane = OpenPbr {
        transmission_weight: 1.0,
        geometry_thin_walled: true,
        ..Default::default()
    };
    let on_white = moved(dvec3(-0.7, 0.2, -0.5));
    add(&mut scene, &sheet(), made_of(pane), on_white);
    let mut picture = renderer.new_picture(SIZE, camera(DVec3::Z)).unwrap();
    let colors = [Guides::None, Guides::Still, Guides::Moving, Guides::None].map(|guides| {
        picture.set_guides(guides).unwrap();
        assert_eq!(picture.guides(), guides);
        renderer.finish(&mut scene, &mut picture, 8).unwrap();
        if guides != Guides::None {
            let normals = picture.read_guide(Guide::Normal).unwrap();
            assert_eq!(normals[index(uvec2(3, 4))], Vec3::Z);
        }
        picture.read_color().unwrap()
    });
    assert!(colors.iter().all(|other| *other == colors[0]));
}

/// The picture that was there stays, and still draws.
#[test]
fn guides_without_room_are_refused() {
    let gpu = open_gpu(|limits| wgpu::Limits {
        max_buffer_size: 1 << 25,
        max_storage_buffer_binding_size: 1 << 25,
        ..limits
    });
    let mut renderer = Renderer::new(&gpu.device, &gpu.queue, RaySearch::Software).unwrap();
    let mut scene = renderer.new_scene().unwrap();
    scene.set_sky(Sky::even(Vec3::ONE)).unwrap();
    let size = uvec2(1024, 1024);
    let mut picture = renderer.new_picture(size, camera(DVec3::ZERO)).unwrap();
    picture.set_guides(Guides::Still).unwrap();
    let error = picture.set_guides(Guides::Moving).unwrap_err();
    assert!(matches!(error, Error::OutOfMemory { .. }), "{error}");
    assert_eq!(picture.guides(), Guides::Still);
    renderer.finish(&mut scene, &mut picture, 1).unwrap();
    assert_eq!(
        largest_error(&picture.read_color().unwrap(), Vec3::ONE),
        0.0
    );
}
