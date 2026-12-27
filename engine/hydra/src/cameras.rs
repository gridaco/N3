//! Where a camera is, and what is in its picture.

use std::collections::HashMap;

use glam::{DAffine3, dvec2};

use crate::bridge;
use crate::scene::{Camera, Lens, Projection};
use crate::things::{Things, Visit};
use crate::units::Frame;

/// The cameras of a scene, kept up to date.
pub struct Cameras {
    /// How long the file's unit is.
    meters: f64,
    /// By where Hydra keeps them.
    all: HashMap<String, Filmed>,
    list: Vec<Camera>,
    /// The list does not have the latest ones.
    has_changed: bool,
}

struct Filmed {
    camera: bridge::Camera,
    copies: Vec<(usize, Camera)>,
}

impl Cameras {
    pub fn new(meters: f64) -> Self {
        Self {
            meters,
            all: HashMap::new(),
            list: Vec::new(),
            has_changed: false,
        }
    }

    /// Reads a camera again if it is out of date.
    pub fn refresh(&mut self, visit: &Visit, missing: &mut Vec<String>) {
        self.has_changed = true;
        let path = &visit.prim.path;
        let known = self.all.remove(path).map(|known| known.camera);
        let read = match known.filter(|_| !visit.about.camera) {
            Some(known) => Ok(known),
            None => visit.hydra.camera(path),
        };
        let lens = match read {
            Ok(lens) => lens,
            Err(error) => {
                missing.push(format!("It cannot be read and is left out: {error}."));
                return;
            }
        };
        for (_, to_world) in visit.found.places().take(1) {
            let what = self::missing(&lens, to_world);
            missing.extend(what.into_iter().map(str::to_owned));
        }
        let copies = visit
            .found
            .each(|path, to_world| camera(path, &lens, to_world, self.meters));
        let copies = copies.unwrap_or_else(|what| {
            missing.push(what);
            Vec::new()
        });
        let filmed = Filmed {
            camera: lens,
            copies,
        };
        self.all.insert(path.clone(), filmed);
    }

    pub fn remove(&mut self, path: &str) {
        self.has_changed |= self.all.remove(path).is_some();
    }

    /// Makes the list again if there is anything new.
    pub fn collect(&mut self, things: &Things) {
        if !std::mem::take(&mut self.has_changed) {
            return;
        }
        let mut all: Vec<_> = self.all.iter().collect();
        all.sort_by_cached_key(|(path, _)| things.order(path));
        let copies = all.into_iter().flat_map(|(_, filmed)| &filmed.copies);
        self.list = copies.map(|(_, camera)| camera.clone()).collect();
    }

    pub fn list(&self) -> &[Camera] {
        &self.list
    }
}

/// `to_world` leads from the camera to the renderer's world, and `meters` is how long the
/// file's unit is.
///
/// USD gives a camera's lengths in that unit, however large the camera is: many files make
/// everything a hundred times larger, and mean ten centimeters where they say 10.
pub fn camera(
    path: String,
    camera: &bridge::Camera,
    to_world: DAffine3,
    meters: f64,
) -> Result<Camera, &'static str> {
    let lens = if camera.orthographic {
        1.0
    } else {
        camera.focal_length
    };
    if [camera.horizontal_aperture, camera.vertical_aperture, lens]
        .iter()
        .any(|&length| length <= 0.0)
    {
        return Err("It has no opening or no focal length, so it has no picture.");
    }
    let frame = Frame::new(to_world);
    let half = dvec2(
        camera.horizontal_aperture.into(),
        camera.vertical_aperture.into(),
    ) / 2.0;
    let center = dvec2(
        camera.horizontal_offset.into(),
        camera.vertical_offset.into(),
    );
    let (projection, size) = if camera.orthographic {
        (Projection::Orthographic, meters)
    } else {
        (
            Projection::Perspective,
            1.0 / f64::from(camera.focal_length),
        )
    };
    // One that is mirrored has left and right swapped.
    let size = dvec2(size * frame.stretch.x.signum(), size);
    let window_low = ((center - half) * size).as_vec2();
    let window_high = ((center + half) * size).as_vec2();
    let in_meters = |length: f32| (f64::from(length) * meters) as f32;
    let (near, far) = (in_meters(camera.near), in_meters(camera.far));
    let lens = Lens {
        radius: in_meters(camera.focal_length / (2.0 * camera.f_stop)),
        focus: in_meters(camera.focus_distance),
    };
    // Both are zero for a camera that does not say how it blurs.
    let is_lens = !camera.orthographic && camera.f_stop > 0.0 && camera.focus_distance > 0.0;
    if !(window_low.is_finite()
        && window_high.is_finite()
        && near.is_finite()
        && !far.is_nan()
        && camera.exposure.is_finite()
        && camera.shutter_open.is_finite()
        && camera.shutter_close.is_finite()
        && (!is_lens || lens.radius.is_finite()))
    {
        return Err("Something about it is not a number.");
    }
    Ok(Camera {
        path,
        to_world: frame.to_world,
        projection,
        window_low,
        window_high,
        near,
        // Files may say that there is no end.
        far: far.min(f32::MAX),
        exposure: camera.exposure,
        lens: is_lens.then_some(lens),
        shutter: [camera.shutter_open, camera.shutter_close],
    })
}

/// What a camera has that is not handed over.
pub fn missing(camera: &bridge::Camera, to_world: DAffine3) -> Vec<&'static str> {
    [
        (
            Frame::new(to_world).skewed,
            "It is skewed, which is not shown.",
        ),
        (
            camera.orthographic && camera.f_stop > 0.0 && camera.focus_distance > 0.0,
            "It blurs what is out of focus, which a flat view does not do.",
        ),
        (camera.shutter_close > camera.shutter_open, Camera::SHARP),
        (
            camera.clipping_planes > 0,
            "It has clipping planes, which are not used.",
        ),
        (
            !matches!(camera.lens_distortion.as_str(), "" | "standard"),
            "Its lens distorts, which is not shown.",
        ),
    ]
    .into_iter()
    .filter_map(|(found, what)| found.then_some(what))
    .collect()
}

/// What the scene's render settings ask for that is not handed over.
pub fn missing_settings(settings: &bridge::RenderSettings) -> Vec<&'static str> {
    [
        (
            settings.conform != "expandAperture",
            "It asks for another way to fit the camera to the picture, which is not used.",
        ),
        (
            settings.pixel_aspect_ratio != 1.0,
            "It asks for pixels that are not square, which is not done.",
        ),
        (
            settings.data_window != [0.0, 0.0, 1.0, 1.0],
            "It asks for a part of the picture. All of it is shown.",
        ),
        (
            settings.products > 0,
            "It lists what to save, which is not used.",
        ),
        (
            settings.purposes != ["default", "render"],
            "It asks for other purposes than `default` and `render`, which are shown.",
        ),
        (
            settings.material_purposes != ["full", ""],
            "It prefers other materials than the full ones, which are used.",
        ),
        (
            !matches!(settings.color_space.as_str(), "" | "lin_rec709_scene"),
            "It asks for calculations in another color space.",
        ),
    ]
    .into_iter()
    .filter_map(|(found, what)| found.then_some(what))
    .collect()
}

#[cfg(test)]
mod tests {
    use glam::{DQuat, DVec3, dvec3, vec2};

    use super::*;

    /// A common lens on a full frame that is sharp everywhere, in a file whose unit is a meter.
    fn lens() -> bridge::Camera {
        bridge::Camera {
            horizontal_aperture: 0.036,
            vertical_aperture: 0.024,
            focal_length: 0.05,
            near: 0.1,
            far: 100.0,
            exposure: 1.0,
            ..Default::default()
        }
    }

    #[test]
    fn the_window_is_the_aperture_by_the_focal_length() {
        let place =
            DAffine3::from_rotation_translation(DQuat::from_rotation_y(1.0), dvec3(1.0, 2.0, 3.0));
        // To the right and up, and with two stops more light.
        let lens = bridge::Camera {
            horizontal_offset: 0.01,
            vertical_offset: 0.005,
            exposure: 4.0,
            ..lens()
        };
        let seen = camera("/Camera".into(), &lens, place, 1.0).unwrap();
        assert!(seen.to_world.abs_diff_eq(place, 1e-12));
        let (low, high) = (vec2(0.2 - 0.36, 0.1 - 0.24), vec2(0.2 + 0.36, 0.1 + 0.24));
        assert!(seen.window_low.abs_diff_eq(low, 1e-6));
        assert!(seen.window_high.abs_diff_eq(high, 1e-6));
        assert_eq!((seen.near, seen.far, seen.exposure), (0.1, 100.0, 4.0));
    }

    #[test]
    fn the_unit_only_changes_distances() {
        let same_in_centimeters = bridge::Camera {
            horizontal_aperture: 3.6,
            vertical_aperture: 2.4,
            focal_length: 5.0,
            near: 10.0,
            far: 10000.0,
            f_stop: 2.0,
            focus_distance: 300.0,
            ..lens()
        };
        let meters = bridge::Camera {
            f_stop: 2.0,
            focus_distance: 3.0,
            ..lens()
        };
        let same = camera("/Camera".into(), &meters, DAffine3::IDENTITY, 1.0).unwrap();
        // How large the camera itself is changes nothing. Blender writes files in centimeters
        // with everything a hundred times larger, so that a meter is a meter again.
        for larger in [1.0, 100.0] {
            let place = DAffine3::from_scale(DVec3::splat(0.01 * larger));
            let seen = camera("/Camera".into(), &same_in_centimeters, place, 0.01).unwrap();
            assert_eq!(seen.to_world, same.to_world);
            assert!(seen.window_high.abs_diff_eq(same.window_high, 1e-6));
            assert!((seen.near - same.near).abs() < 1e-7 && (seen.far - same.far).abs() < 1e-4);
            let [seen, same] = [&seen, &same].map(|camera| camera.lens.unwrap());
            assert!((seen.radius - same.radius).abs() < 1e-8);
            assert!((seen.focus - same.focus).abs() < 1e-6);
        }
    }

    #[test]
    fn the_f_number_says_how_wide_the_lens_opens() {
        let with = |f_stop, focus_distance, orthographic| {
            let lens = bridge::Camera {
                f_stop,
                focus_distance,
                orthographic,
                ..lens()
            };
            let missing = missing(&lens, DAffine3::IDENTITY);
            let camera = camera("/Camera".into(), &lens, DAffine3::IDENTITY, 1.0).unwrap();
            (camera.lens, missing.len())
        };
        // Half of 50 millimeters divided by 2.
        let lens = Lens {
            radius: 0.0125,
            focus: 3.0,
        };
        assert_eq!(with(2.0, 3.0, false), (Some(lens), 0));
        // This is how a file says that everything is sharp.
        assert_eq!(with(0.0, 3.0, false), (None, 0));
        assert_eq!(with(2.0, 0.0, false), (None, 0));
        assert_eq!(with(2.0, 3.0, true), (None, 1));
    }

    #[test]
    fn an_orthographic_window_is_in_meters() {
        let flat = bridge::Camera {
            orthographic: true,
            horizontal_aperture: 200.0,
            vertical_aperture: 100.0,
            ..lens()
        };
        for larger in [1.0, 100.0] {
            let place = DAffine3::from_scale(DVec3::splat(0.01 * larger));
            let seen = camera("/Camera".into(), &flat, place, 0.01).unwrap();
            assert_eq!(
                (seen.window_low, seen.window_high),
                (vec2(-1.0, -0.5), vec2(1.0, 0.5))
            );
        }
    }

    #[test]
    fn a_camera_needs_a_lens_and_an_opening() {
        let with = |change: fn(&mut bridge::Camera)| {
            let mut lens = lens();
            change(&mut lens);
            camera("/Camera".into(), &lens, DAffine3::IDENTITY, 1.0)
        };
        let blind = Err("It has no opening or no focal length, so it has no picture.");
        assert_eq!(with(|lens| lens.vertical_aperture = 0.0), blind);
        assert_eq!(with(|lens| lens.focal_length = 0.0), blind);
        let flat = with(|lens| (lens.focal_length, lens.orthographic) = (0.0, true));
        assert!(flat.is_ok(), "it needs no lens");
        assert_eq!(
            with(|lens| lens.focal_length = f32::NAN),
            Err("Something about it is not a number.")
        );
        let endless = with(|lens| lens.far = f32::INFINITY).unwrap();
        assert_eq!(endless.far, f32::MAX);
    }

    #[test]
    fn a_mirrored_camera_swaps_left_and_right() {
        let lens = bridge::Camera {
            f_stop: 2.0,
            focus_distance: 3.0,
            ..lens()
        };
        let mirror = DAffine3::from_scale(dvec3(-1.0, 1.0, 1.0));
        let seen = camera("/Camera".into(), &lens, mirror, 1.0).unwrap();
        assert!(seen.window_low.abs_diff_eq(vec2(0.36, -0.24), 1e-6));
        assert!(seen.window_high.abs_diff_eq(vec2(-0.36, 0.24), 1e-6));
        let same = camera("/Camera".into(), &lens, DAffine3::IDENTITY, 1.0).unwrap();
        assert_eq!(seen.lens, same.lens);
    }
}
