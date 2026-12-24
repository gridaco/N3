//! How bright a light is, what it looks like, and what about it is not shown.

use std::f64::consts::{PI, TAU};

use glam::{DAffine3, DMat3, DVec3, Mat3, Vec3};
use n3_render as render;
use n3_render::LightForm;

use crate::bridge;
use crate::scene::DomeLight;
use crate::units::{Frame, RIGHT_ANGLE, affine};

const NO_SIZE: &str = "It has no size, so it gives no light.";
const NOT_NUMBERS: &str = "Its brightness, size or beam is not a number.";

/// In meters or radians. USD has lights without a size that still give light: points, lines
/// and parallel light. They get this one, which nobody can tell from none.
const TINY: f64 = 1e-5;

/// Lights that have a place or a direction.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Rectangle,
    Disk,
    Sphere,
    Cylinder,
    Distant,
}

/// A light, and what is shown instead when it cannot look the way it should. `meters` is
/// the length of the file's unit.
pub fn placed(
    kind: Kind,
    light: &bridge::Light,
    to_world: DAffine3,
    meters: f64,
) -> Result<(render::Light, Option<&'static str>), &'static str> {
    let angle = light.angle.clamp(0.0, 360.0);
    let sizes: &[f32] = match kind {
        Kind::Rectangle => &[light.width, light.height],
        Kind::Disk | Kind::Sphere => &[light.radius],
        Kind::Cylinder => &[light.length, light.radius],
        Kind::Distant => &[angle],
    };
    let has_size = !sizes.contains(&0.0);
    if !has_size && !light.normalize && kind != Kind::Distant {
        return Err(NO_SIZE);
    }

    let DMat3 {
        x_axis: x,
        y_axis: y,
        z_axis: z,
    } = to_world.matrix3;
    let center = to_world.translation;
    let stretched = |axis: DVec3, size: f32| match size {
        0.0 => axis.normalize() * TINY,
        size => axis * f64::from(size),
    };
    // An area counts in the file's own unit, whatever its length is.
    let in_units = |(form, area, instead)| (form, area / (meters * meters), instead);
    let (form, size, instead) = match kind {
        Kind::Rectangle => in_units(rectangle(
            center,
            stretched(x, light.width),
            stretched(y, light.height),
            -z,
        )),
        Kind::Disk => in_units(disk(
            center,
            stretched(x, light.radius),
            stretched(y, light.radius),
            -z,
        )),
        Kind::Sphere => in_units(ball(
            center,
            [x, y, z].map(|axis| stretched(axis, light.radius)),
        )),
        Kind::Cylinder => in_units(tube(
            center,
            stretched(x, light.length),
            [y, z].map(|axis| stretched(axis, light.radius)),
        )),
        Kind::Distant => sun(-z, angle),
    };
    let mut radiance = radiance(light).as_dvec3();
    if light.normalize || !has_size {
        radiance /= size;
    }
    let light = render::Light {
        form,
        radiance: radiance.as_vec3(),
        beam: beam(light, -z),
        // Seen by chance, it would be a pixel as bright as all of the light.
        seen_by_camera: light.seen_by_camera && has_size,
    };
    if !is_finite(&light) {
        return Err(NOT_NUMBERS);
    }
    Ok((light, instead))
}

/// What a light gives off towards everyone who can see it, in nits. An intensity of one
/// is one nit, and everything else multiplies it.
fn radiance(light: &bridge::Light) -> Vec3 {
    let mut radiance = Vec3::from_array(light.color) * light.intensity * light.exposure.exp2();
    if light.use_temperature {
        radiance *= Vec3::from_array(bridge::color_of_temperature(light.temperature));
    }
    radiance
}

/// Whether a light is not as bright in some directions as in others.
pub fn has_beam(light: &bridge::Light) -> bool {
    beam(light, DVec3::NEG_Z).is_some()
}

/// What the `ShapingAPI` does to a light, where numbers out of range count as USD says.
fn beam(light: &bridge::Light, axis: DVec3) -> Option<render::Beam> {
    let cone = light.cone_angle.clamp(0.0, 180.0);
    let softness = light.cone_softness.clamp(0.0, 1.0);
    let focus = if light.focus < 0.0 { 0.0 } else { light.focus };
    if (cone, softness, focus) == (180.0, 0.0, 0.0) {
        return None;
    }
    Some(render::Beam {
        axis: axis.normalize().as_vec3(),
        cone: f64::from(cone).to_radians() as f32,
        softness,
        focus,
        focus_tint: Vec3::from_array(light.focus_tint),
    })
}

// Every form comes with what `normalize` divides by, and with what is shown instead when it
// is not quite the one in the file.
type Shown = (LightForm, f64, Option<&'static str>);

fn rectangle(center: DVec3, right: DVec3, up: DVec3, shines_to: DVec3) -> Shown {
    let instead = is_skewed(right, up)
        .then_some("It is skewed. A rectangle of the same area is shown instead.");
    // Only matters for a skewed light. This keeps its area.
    let up = up.reject_from(right);
    let form = LightForm::Rectangle {
        center,
        right: facing(right, up, shines_to).as_vec3(),
        up: up.as_vec3(),
    };
    (form, right.length() * up.length(), instead)
}

/// `x` and `y` are half as long as the disk is wide.
fn disk(center: DVec3, x: DVec3, y: DVec3, shines_to: DVec3) -> Shown {
    let [x, y] = ellipse(x, y);
    let form = LightForm::Disk {
        center,
        right: 2.0 * facing(x, y, shines_to).as_vec3(),
        up: 2.0 * y.as_vec3(),
    };
    (form, PI * x.length() * y.length(), None)
}

/// `axes` are as long as the sphere's radius, and all the same unless it is squeezed.
fn ball(center: DVec3, [x, y, z]: [DVec3; 3]) -> Shown {
    let is_round = is_round(x, y) && is_round(y, z) && is_round(z, x);
    // Knud Thomsen's formula for the surface of an ellipsoid, at most 1.2% off. OpenUSD's own
    // renderer uses it too.
    let squares = [x.cross(y), y.cross(z), z.cross(x)].map(|side| side.length().powf(1.6));
    let square = (squares.iter().sum::<f64>() / 3.0).powf(1.0 / 1.6);
    let form = LightForm::Ball {
        center,
        radius: square.sqrt() as f32,
    };
    let instead = (!is_round)
        .then_some("It is stretched to an egg. A ball with as much surface is shown instead.");
    (form, 4.0 * PI * square, instead)
}

/// `across` are as long as the cylinder's radius.
fn tube(center: DVec3, along: DVec3, across: [DVec3; 2]) -> Shown {
    let [y, z] = across;
    let is_round = is_round(y, z) && !is_skewed(along, y) && !is_skewed(along, z);
    let [a, b] = across.map(|axis| axis.reject_from(along));
    let [a, b] = ellipse(a, b).map(DVec3::length);
    // Ramanujan's second formula for the way around an ellipse.
    let h = 3.0 * ((a - b) / (a + b)).powi(2);
    let around = PI * (a + b) * (1.0 + h / (10.0 + (4.0 - h).sqrt()));
    let form = LightForm::Tube {
        center,
        along: along.as_vec3(),
        radius: (around / TAU) as f32,
    };
    let instead = (!is_round)
        .then_some("It is squeezed or skewed. A tube with as much surface is shown instead.");
    (form, around * along.length(), instead)
}

/// `width` is in degrees.
fn sun(direction: DVec3, width: f32) -> Shown {
    let angle = match width {
        0.0 => TINY,
        width => f64::from(width).to_radians(),
    };
    let square = (angle / 2.0).sin().powi(2);
    let size = PI * if angle <= PI { square } else { 2.0 - square };
    let form = LightForm::Sun {
        direction: direction.normalize().as_vec3(),
        angle: angle as f32,
    };
    (form, size, None)
}

/// `right`, turned around if the light would shine to the wrong side, which happens in a
/// mirror. The other way around, it covers the same place.
fn facing(right: DVec3, up: DVec3, shines_to: DVec3) -> DVec3 {
    right * up.cross(right).dot(shines_to).signum()
}

/// The longest and the shortest radius of what a transform makes of a circle. `x` and `y`
/// are where it puts two radii that were at a right angle.
fn ellipse(x: DVec3, y: DVec3) -> [DVec3; 2] {
    let turn = 0.5 * (2.0 * x.dot(y)).atan2(x.length_squared() - y.length_squared());
    let (sine, cosine) = turn.sin_cos();
    [cosine * x + sine * y, cosine * y - sine * x]
}

fn is_skewed(a: DVec3, b: DVec3) -> bool {
    a.dot(b).abs() > RIGHT_ANGLE * a.length() * b.length()
}

/// Whether a circle along two axes is still a circle. Files round lengths like angles.
fn is_round(a: DVec3, b: DVec3) -> bool {
    !is_skewed(a, b) && (a.length() - b.length()).abs() <= RIGHT_ANGLE * a.length()
}

fn is_finite(light: &render::Light) -> bool {
    let has_form = match light.form {
        LightForm::Rectangle { right, up, .. } | LightForm::Disk { right, up, .. } => {
            right.is_finite() && up.is_finite()
        }
        LightForm::Ball { radius, .. } => radius.is_finite(),
        LightForm::Tube { along, radius, .. } => along.is_finite() && radius.is_finite(),
        LightForm::Sun { angle, .. } => angle.is_finite(),
        LightForm::Dome { .. } => true,
    };
    let has_beam = light.beam.is_none_or(|beam| {
        let numbers = [beam.cone, beam.softness, beam.focus];
        numbers.iter().all(|number| number.is_finite()) && beam.focus_tint.is_finite()
    });
    has_form && has_beam && light.radiance.is_finite()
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
        picture: None,
    })
}

/// How the picture of a dome is turned and mirrored. Also says whether this is all that
/// happens to it, because a sky that is stretched or skewed cannot be shown.
pub fn turn_of_sky(to_world: DAffine3) -> (Mat3, bool) {
    let frame = Frame::new(to_world);
    let [x, y, z] = frame.stretch.abs().to_array();
    let is_even = [y, z]
        .iter()
        .all(|size| (size - x).abs() <= RIGHT_ANGLE * x);
    let mirror = DMat3::from_diagonal(DVec3::new(frame.stretch.x.signum(), 1.0, 1.0));
    let turn = frame.to_world.matrix3 * mirror;
    (turn.as_mat3(), is_even && !frame.skewed)
}

/// What a light has that is not handed over, whatever its kind.
pub fn missing(light: &bridge::Light) -> Vec<&'static str> {
    [
        (
            !light.ies_profile.is_empty(),
            "It has a light profile, which is not used.",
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
mod tests;
