//! How bright a light is, how large, and what about it is not shown.

use glam::{DAffine3, Vec3};

use crate::bridge;
use crate::scene::{DomeLight, RectLight};
use crate::units::{RIGHT_ANGLE, affine};

/// What a light gives off towards everyone who can see it, in nits. An intensity of one
/// is one nit, and everything else multiplies it.
fn radiance(light: &bridge::Light) -> Vec3 {
    let mut radiance = Vec3::from_array(light.color) * light.intensity * light.exposure.exp2();
    if light.use_temperature {
        radiance *= Vec3::from_array(bridge::color_of_temperature(light.temperature));
    }
    radiance
}

const NOT_NUMBERS: &str = "Its brightness or size is not a number.";

/// `meters` is the length of the file's unit.
pub fn rect(
    path: String,
    light: &bridge::Light,
    to_world: DAffine3,
    meters: f64,
) -> Result<RectLight, &'static str> {
    if light.width * light.height == 0.0 {
        return Err("It has no size, so it gives no light.");
    }
    let mut right = to_world.matrix3.x_axis * f64::from(light.width);
    let up = to_world.matrix3.y_axis * f64::from(light.height);
    // Only matters for a skewed light, which is reported. This keeps its area.
    let up = up.reject_from(right);
    let shines_to = -to_world.matrix3.z_axis;
    if up.cross(right).dot(shines_to) < 0.0 {
        // The transform is a mirror. The other way around, the rectangle covers the same place.
        right = -right;
    }

    let mut radiance = radiance(light);
    if light.normalize {
        // The area counts in the file's own unit, whatever its length is.
        radiance /= (right.length() * up.length() / (meters * meters)) as f32;
    }
    let (right, up) = (right.as_vec3(), up.as_vec3());
    if ![right, up, radiance]
        .iter()
        .all(|numbers| numbers.is_finite())
    {
        return Err(NOT_NUMBERS);
    }
    Ok(RectLight {
        path,
        center: to_world.translation,
        right,
        up,
        radiance,
        seen_by_camera: light.seen_by_camera,
    })
}

pub fn dome(
    path: String,
    light: &bridge::Light,
    to_world: DAffine3,
) -> Result<DomeLight, &'static str> {
    // A dome has no size, so `normalize` means nothing.
    let radiance = radiance(light);
    if !radiance.is_finite() {
        return Err(NOT_NUMBERS);
    }
    Ok(DomeLight {
        path,
        to_world: to_world * affine(&light.dome_matrix)?,
        radiance,
        seen_by_camera: light.seen_by_camera,
    })
}

/// What a rectangle or dome light has that is not handed over.
pub fn missing(light: &bridge::Light, to_world: DAffine3) -> Vec<&'static str> {
    let (x, y) = (
        to_world.matrix3.x_axis.normalize(),
        to_world.matrix3.y_axis.normalize(),
    );
    [
        (
            x.dot(y).abs() > RIGHT_ANGLE,
            "It is skewed. A rectangle of the same area is shown instead.",
        ),
        (
            !light.texture.is_empty(),
            "It shines with a picture. It has one color instead.",
        ),
        (
            !light.ies_profile.is_empty(),
            "It has a light profile, which is not used.",
        ),
        (
            // A soft cone starts to fade before its angle, so it narrows the light even at 90 degrees.
            light.cone_angle < 90.0 || light.cone_softness > 0.0 || light.focus != 0.0,
            "It is narrowed to a cone or focused, which is not shown.",
        ),
        (
            light.diffuse != 1.0 || light.specular != 1.0,
            "It is brighter or darker in reflections, which is not shown.",
        ),
        (!light.casts_shadows, "It should cast no shadows, but does."),
        (
            light.changes_shadows,
            "Its shadows have a color or an end, which is not shown.",
        ),
        (
            light.links_objects,
            "It should light or shade only some objects, but does so for all.",
        ),
        (
            light.filters > 0,
            "It has light filters, which are not used.",
        ),
        (light.portals > 0, "It has portals, which are not used."),
    ]
    .into_iter()
    .filter_map(|(found, what)| found.then_some(what))
    .collect()
}

#[cfg(test)]
mod tests {
    use glam::{DMat3, DQuat, DVec3, dvec3, vec3};

    use super::*;

    fn light() -> bridge::Light {
        bridge::Light {
            color: [1.0, 0.5, 0.25],
            intensity: 8.0,
            width: 2.0,
            height: 3.0,
            cone_angle: 90.0,
            diffuse: 1.0,
            specular: 1.0,
            casts_shadows: true,
            ..Default::default()
        }
    }

    #[test]
    fn everything_multiplies_the_radiance() {
        let mut light = light();
        assert_eq!(radiance(&light), vec3(8.0, 4.0, 2.0));
        light.exposure = -2.0;
        assert_eq!(radiance(&light), vec3(2.0, 1.0, 0.5));
        // The temperature only counts when it is switched on. It keeps the brightness.
        light.color = [1.0; 3];
        light.temperature = 3000.0;
        assert_eq!(radiance(&light), Vec3::splat(2.0));
        light.use_temperature = true;
        let warm = radiance(&light);
        assert!(warm.x > warm.y && warm.y > warm.z);
        assert!((warm.dot(vec3(0.2126, 0.7152, 0.0722)) - 2.0).abs() < 1e-3);
    }

    #[test]
    fn normalize_divides_by_the_area_in_the_files_unit() {
        let mut light = light();
        light.color = [1.0; 3];
        light.normalize = true;
        // Two by three units, stretched to eight by six. A unit is a centimeter.
        let stretch = DAffine3::from_scale(dvec3(4.0, 2.0, 1.0));
        let rect = rect(
            "/Light".into(),
            &light,
            DAffine3::from_scale(DVec3::splat(0.01)) * stretch,
            0.01,
        )
        .unwrap();
        assert!(rect.radiance.abs_diff_eq(Vec3::splat(8.0 / 48.0), 1e-7));
        assert!(rect.right.abs_diff_eq(vec3(0.08, 0.0, 0.0), 1e-8));
        assert!(rect.up.abs_diff_eq(vec3(0.0, 0.06, 0.0), 1e-8));
        let dome = dome(
            "/Dome".into(),
            &bridge::Light {
                dome_matrix: IDENTITY,
                ..light
            },
            stretch,
        )
        .unwrap();
        assert_eq!(dome.radiance, Vec3::splat(8.0));
    }

    const IDENTITY: [f64; 16] = [
        1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0,
    ];

    #[test]
    fn it_shines_along_minus_z_even_in_a_mirror() {
        let turn = DAffine3::from_quat(DQuat::from_rotation_x(0.5));
        for mirror in [
            dvec3(1.0, 1.0, 1.0),
            dvec3(-1.0, 1.0, 1.0),
            dvec3(1.0, -1.0, 1.0),
            dvec3(1.0, 1.0, -1.0),
        ] {
            let to_world = turn * DAffine3::from_scale(mirror);
            let rect = rect("/Light".into(), &light(), to_world, 1.0).unwrap();
            let shines_to = rect.up.cross(rect.right).normalize().as_dvec3();
            assert!(
                shines_to.abs_diff_eq(to_world.transform_vector3(DVec3::NEG_Z), 1e-6),
                "{mirror}"
            );
        }
    }

    #[test]
    fn a_light_needs_a_size_and_a_brightness() {
        let refused = |change: fn(&mut bridge::Light)| {
            let mut light = light();
            change(&mut light);
            rect("/Light".into(), &light, DAffine3::IDENTITY, 1.0).unwrap_err()
        };
        assert_eq!(
            refused(|light| light.width = 0.0),
            "It has no size, so it gives no light."
        );
        assert_eq!(refused(|light| light.height = f32::NAN), NOT_NUMBERS);
        // Two to the power of a thousand.
        assert_eq!(refused(|light| light.exposure = 1000.0), NOT_NUMBERS);
    }

    #[test]
    fn a_skewed_light_keeps_its_area() {
        let skew = DAffine3::from_mat3(DMat3::from_cols(DVec3::X, dvec3(0.5, 1.0, 0.0), DVec3::Z));
        let rect = rect("/Light".into(), &light(), skew, 1.0).unwrap();
        assert_eq!(
            (rect.right, rect.up),
            (vec3(2.0, 0.0, 0.0), vec3(0.0, 3.0, 0.0))
        );
        assert_eq!(missing(&light(), skew).len(), 1);
        assert_eq!(missing(&light(), DAffine3::IDENTITY), [""; 0]);
    }
}
