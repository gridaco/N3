use super::artwork::camera;
use super::holes::sheet;
use super::materials::add;
use super::*;

#[test]
fn source_points_share_first_hit_depth_and_nearest_pick_order() {
    for search in searches() {
        let mut renderer = renderer(search);
        let mut scene = renderer.new_scene().unwrap();
        let plate = add(
            &mut scene,
            &sheet(),
            Material::default(),
            DAffine3::IDENTITY,
        );
        assert_eq!(scene.object_count(), 1);
        assert_eq!(scene.triangle_count(plate), Some(2));
        let mut picture = renderer.new_picture(uvec2(128, 128), camera()).unwrap();
        renderer.finish(&mut scene, &mut picture, 1).unwrap();
        let edition = picture.edition();
        // The first point sits behind the plate. Points two and three
        // project onto the first one, point four sits on the silhouette.
        let points = [
            Vec3::NEG_Z,
            Vec3::ZERO,
            Vec3::Z,
            vec3(1., 1., -1.),
            vec3(3., 3., 0.),
            3. * Vec3::Z,
        ];
        let mut mesh = renderer.inspect_mesh(&points, &[vec![0, 1, 2, 3]]).unwrap();
        mesh.project(&picture, DAffine3::IDENTITY).unwrap();
        let map = mesh.points(&picture).unwrap();
        assert_eq!(map.within(Vec2::ZERO, Vec2::ONE, false), [1, 2]);
        assert_eq!(map.within(Vec2::ZERO, Vec2::ONE, true), [0, 1, 2, 3]);
        assert!(map.at(4).is_none());
        for through in [false, true] {
            assert_eq!(
                map.nearest(Vec2::splat(0.5), Vec2::splat(0.1), through),
                Some(2)
            );
        }
        let (corner, front) = map.at(3).unwrap();
        assert!(!front);
        assert_eq!(map.nearest(corner, Vec2::splat(0.1), false), None);
        assert_eq!(map.nearest(corner, Vec2::splat(0.1), true), Some(3));
        assert!(mesh.select(&[true; 5], &[]).is_err());
        assert!(mesh.select(&[true; 6], &[[0, 1, 6]]).is_err());
        assert!(renderer.inspect_mesh(&points, &[vec![6, 1, 2]]).is_err());
        assert_eq!(picture.edition(), edition);
        picture.show_only(&[]);
        renderer.finish(&mut scene, &mut picture, 1).unwrap();
        assert!(mesh.points(&picture).is_err());
        mesh.project(&picture, DAffine3::IDENTITY).unwrap();
        let map = mesh.points(&picture).unwrap();
        assert_eq!(map.within(Vec2::ZERO, Vec2::ONE, false), [0, 1, 2, 3]);
    }
}

#[test]
fn through_bounds_respect_roles_isolation_and_camera_clipping() {
    use crate::{Projection, Rays, Role, Seen};
    let renderer = renderer(searches().into_iter().next().unwrap());
    let mut scene = renderer.new_scene().unwrap();
    let mut insert = |x, z| {
        add(
            &mut scene,
            &sheet(),
            Material::default(),
            DAffine3::from_translation(DVec3::new(x, 0., z)),
        )
    };
    let front = insert(0., 0.);
    let back = insert(0., -1.);
    let side = insert(1.75, 0.);
    let invisible = insert(0., 1.);
    let _behind = insert(0., 3.);
    let _far = insert(0., -4.);
    scene
        .set_role(
            invisible,
            Role {
                seen_by: Rays::MATTE,
                ..Default::default()
            },
        )
        .unwrap();
    for projection in [Projection::Parallel, Projection::Perspective] {
        let mut view = camera();
        view.projection = projection;
        view.far = 4.;
        let mut picture = renderer.new_picture(uvec2(64, 64), view).unwrap();
        let pick = |p: &Picture| {
            p.objects_in(&scene, Vec2::splat(0.45), Vec2::splat(0.55))
                .collect::<Vec<_>>()
        };
        let both = pick(&picture);
        assert_eq!(both.len(), 2);
        assert!(both.contains(&front) && both.contains(&back));
        assert!(
            picture
                .objects_in(&scene, Vec2::ZERO, Vec2::ONE)
                .any(|id| id == side)
        );
        picture.show_only(&[Seen::Object(back)]);
        assert_eq!(pick(&picture), [back]);
        picture.leave_out(&[Seen::Object(back)]);
        assert_eq!(pick(&picture), [front]);
    }
}
