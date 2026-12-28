//! Prints what is in a USD file, the way a renderer gets it. One line for each thing, in
//! columns with tabs in between.
//!
//!     cargo run --release -p n3-hydra --example list -- FILE [--frame N]
//!
//! `proof/list_usd.py` prints the same without Hydra and without this crate, and
//! `proof/compare.py` compares the two.

use std::collections::BTreeSet;
use std::io::{self, BufWriter, Write};
use std::process::ExitCode;

use glam::{DAffine3, DVec3, Vec3};
use n3_hydra::{NamedValues, Projection, Scene, Shape, Stage, Values};
use n3_render::LightForm;

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("{error}");
            ExitCode::FAILURE
        }
    }
}

fn run() -> Result<(), Box<dyn std::error::Error>> {
    let mut file = None;
    let mut frame = None;
    let mut arguments = lexopt::Parser::from_env();
    while let Some(argument) = arguments.next()? {
        match argument {
            lexopt::Arg::Value(value) if file.is_none() => file = Some(value),
            lexopt::Arg::Long("frame") => {
                frame = Some(arguments.value()?.to_string_lossy().parse()?)
            }
            _ => return Err(argument.unexpected().into()),
        }
    }
    // The other program does not smooth.
    let mut stage = Stage::open(file.ok_or("Which file? Name one USD file.")?)?.with_cages();
    if let Some(frame) = frame {
        stage.show_frame(frame);
    }
    print(&stage.read()?, &mut BufWriter::new(io::stdout().lock()))?;
    Ok(())
}

fn print(scene: &Scene, out: &mut impl Write) -> io::Result<()> {
    writeln!(
        out,
        "# object\tpath\ttriangles\tlowest corner\thighest corner\tmirrored\tarea\tvolume\tnormals\tcolors\tmaterial\tnormals without close ones"
    )?;
    let facts: Vec<Facts> = scene.shapes.iter().map(Facts::new).collect();
    for (index, object) in scene.objects.iter().enumerate() {
        let facts = &facts[object.shape as usize];
        let [low, high] = world_box(&facts.points, object.to_world);
        if let Some(curves) = &scene.shapes[object.shape as usize].curves {
            // Centerline bounds above include every point. Check thickness
            // independently, before the object's scale changes it.
            let radii = curves.radii.iter().map(|&r| 2. * f64::from(r));
            writeln!(
                out,
                "curves\t{}\t{}\t{}\t{}\t{}\t{}",
                scene.object_path(index),
                curves.counts.len(),
                curves.radii.len(),
                number(radii.clone().fold(f64::INFINITY, f64::min)),
                number(radii.clone().fold(0., f64::max)),
                number(radii.sum())
            )?;
        }
        let material = object
            .material
            .map(|index| &scene.materials[index as usize]);
        // A material that is shown counts instead of the thing's own colors.
        let colors = match (material, object.color) {
            (Some(material), _) if material.is_shown() => "-".into(),
            (_, Some(color)) => everywhere(color),
            (_, None) => facts.colors.clone(),
        };
        writeln!(
            out,
            "object\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}",
            scene.object_path(index),
            scene.shapes[object.shape as usize].triangles.len(),
            numbers(low),
            numbers(high),
            object.mirrored,
            number(facts.area),
            number(facts.volume),
            facts.normals,
            colors,
            material.map_or("-", |material| &material.path),
            facts.distinct_normals,
        )?;
    }

    writeln!(
        out,
        "# a light\tpath\tits form\tradiance\tseen by camera\tbeam: axis\tcone\tsoftness\tfocus\tfocus tint"
    )?;
    for n3_hydra::Light { path, light } in &scene.lights {
        let vector = |v: Vec3| numbers(v.as_dvec3());
        let (kind, form) = match light.form {
            LightForm::Rectangle { center, right, up } => (
                "rectangle",
                format!("{}\t{}\t{}", numbers(center), vector(right), vector(up)),
            ),
            LightForm::Disk { center, right, up } => {
                // The widths of an ellipse can be named in any order and turned around, and
                // for a round disk any two will do. All that matters is in these numbers.
                let square = |a: DVec3| [a * a, a * DVec3::new(a.y, a.z, a.x)];
                let [a, b] = [right, up].map(|v| square(v.as_dvec3()));
                let faces = up.cross(right).normalize();
                (
                    "disk",
                    format!(
                        "{}\t{}\t{} {}",
                        numbers(center),
                        vector(faces),
                        numbers(a[0] + b[0]),
                        numbers(a[1] + b[1])
                    ),
                )
            }
            LightForm::Ball { center, radius } => (
                "ball",
                format!("{}\t{}", numbers(center), number(radius.into())),
            ),
            LightForm::Tube {
                center,
                along,
                radius,
            } => (
                "tube",
                format!(
                    "{}\t{}\t{}",
                    numbers(center),
                    vector(along),
                    number(radius.into())
                ),
            ),
            LightForm::Sun { direction, angle } => (
                "sun",
                format!("{}\t{}", vector(direction), number(angle.into())),
            ),
            LightForm::Dome { to_world, .. } => {
                let axes = [to_world.x_axis, to_world.y_axis, to_world.z_axis];
                ("dome", axes.map(vector).join("\t"))
            }
        };
        let beam = light.beam.map_or("-\t-\t-\t-\t-".into(), |beam| {
            let [cone, softness, focus] =
                [beam.cone, beam.softness, beam.focus].map(|v| number(v.into()));
            let (axis, tint) = (vector(beam.axis), vector(beam.focus_tint));
            format!("{axis}\t{cone}\t{softness}\t{focus}\t{tint}")
        });
        writeln!(
            out,
            "{kind}\t{path}\t{form}\t{}\t{}\t{beam}",
            vector(light.radiance),
            light.seen_by_camera
        )?;
    }
    writeln!(
        out,
        "# dome\tpath\tX axis\tY axis\tradiance\tseen by camera\thas a picture"
    )?;
    for dome in &scene.dome_lights {
        let [x, y] = [dome.to_world.matrix3.x_axis, dome.to_world.matrix3.y_axis]
            .map(|axis| numbers(axis.normalize()));
        writeln!(
            out,
            "dome\t{}\t{x}\t{y}\t{}\t{}\t{}",
            dome.path,
            numbers(dome.radiance.as_dvec3()),
            dome.seen_by_camera,
            dome.has_picture()
        )?;
    }
    writeln!(
        out,
        "# camera\tpath\tcenter\tX axis\tY axis\tprojection\tlower left\tupper right\tnear\tfar\texposure\topening\tfocus"
    )?;
    for camera in &scene.cameras {
        let [x, y] = [
            camera.to_world.matrix3.x_axis,
            camera.to_world.matrix3.y_axis,
        ]
        .map(numbers);
        let [low, high] = [camera.window_low, camera.window_high]
            .map(|v| format!("{} {}", number(v.x.into()), number(v.y.into())));
        let projection = match camera.projection {
            Projection::Perspective => "perspective",
            Projection::Orthographic => "orthographic",
        };
        let (opening, focus) = camera
            .lens
            .map_or((0.0, 0.0), |lens| (lens.radius, lens.focus));
        let ends = [camera.near, camera.far, camera.exposure, opening, focus];
        let [near, far, exposure, opening, focus] = ends.map(|v| number(v.into()));
        let center = numbers(camera.to_world.translation);
        writeln!(
            out,
            "camera\t{}\t{center}\t{x}\t{y}\t{projection}\t{low}\t{high}\t{near}\t{far}\t{exposure}\t{opening}\t{focus}",
            camera.path
        )?;
    }
    writeln!(out, "# picture\tsettings\tcamera\twidth\theight")?;
    if let Some(settings) = &scene.settings {
        let camera = settings
            .camera
            .map_or("-", |camera| &scene.cameras[camera].path);
        writeln!(
            out,
            "picture\t{}\t{camera}\t{}\t{}",
            settings.path, settings.picture.x, settings.picture.y
        )?;
    }
    writeln!(out, "# missing\tpath\twhat")?;
    for missing in &scene.missing {
        writeln!(
            out,
            "missing\t{}\t{}",
            missing.path,
            missing.what.replace(['\n', '\t'], " ")
        )?;
    }
    out.flush()
}

/// What can be said about a shape without knowing how its polygons were cut.
struct Facts {
    /// Mesh vertices in use, or samples along a strand's centerline.
    points: Vec<DVec3>,
    /// In the shape's own unit.
    area: f64,
    /// How much it encloses in its own unit. Positive when the outside is outside. For an
    /// open surface, what lies between it and the middle of its box.
    volume: f64,
    normals: String,
    /// The same, but [close ones](SAME) count as one.
    distinct_normals: String,
    colors: String,
}

impl Facts {
    fn new(shape: &Shape) -> Self {
        if shape.curves.is_some() {
            let colors = match shape.named("displayColor") {
                Some(NamedValues::Three(Values::Everywhere(value))) => everywhere(*value),
                Some(NamedValues::Three(Values::Points(values))) => format!(
                    "{} {}",
                    values.len(),
                    numbers(values.iter().map(|v| v.as_dvec3()).sum())
                ),
                _ => "-".into(),
            };
            return Self {
                points: shape.points.iter().map(|p| p.as_dvec3()).collect(),
                area: 0.,
                volume: 0.,
                normals: "-".into(),
                distinct_normals: "-".into(),
                colors,
            };
        }
        let used: BTreeSet<u32> = shape.triangles.iter().flatten().copied().collect();
        let points: Vec<DVec3> = used
            .iter()
            .map(|&point| shape.points[point as usize].as_dvec3())
            .collect();
        let [low, high] = world_box(&points, DAffine3::IDENTITY);
        let middle = (low + high) / 2.0;
        let (mut area, mut volume) = (0.0, 0.0);
        for triangle in &shape.triangles {
            let [a, b, c] = triangle.map(|point| shape.points[point as usize].as_dvec3() - middle);
            let across = (b - a).cross(c - a);
            area += across.length() / 2.0;
            volume += across.dot(a) / 6.0;
        }
        // Points as seen from the middle, at most one away from it.
        let largest = (high - middle).max_element();
        let place = |point: u32| (shape.points[point as usize].as_dvec3() - middle) / largest;
        let colors = match shape.named("displayColor") {
            Some(NamedValues::Three(colors)) => Some(colors),
            _ => None,
        };
        let normals = shape.normals.as_ref();
        let summary = |values, same| summary(&shape.triangles, values, place, same);
        Self {
            area,
            volume,
            normals: summary(normals, None),
            distinct_normals: summary(normals, Some(SAME)),
            colors: summary(colors, None),
            points,
        }
    }
}

/// The same normal of a point comes out a little different at two corners when a skeleton moves
/// it, but not as much as this.
const SAME: f32 = 1e-4;

/// Sums up which values belong to which points. A value counts once for each point that
/// has it, however many triangles meet there. Those of a point that are as close as `same` can
/// count as one.
fn summary(
    triangles: &[[u32; 3]],
    values: Option<&Values<Vec3>>,
    place: impl Fn(u32) -> DVec3,
    same: Option<f32>,
) -> String {
    let mut pairs = BTreeSet::new();
    for (index, triangle) in triangles.iter().enumerate() {
        for (corner, &point) in triangle.iter().enumerate() {
            let value = match values {
                None => return "-".into(),
                Some(Values::Everywhere(value)) => return everywhere(*value),
                Some(Values::Triangles(values)) => values[index],
                Some(Values::Points(values)) => values[point as usize],
                Some(Values::Corners(values)) => values[index][corner],
            };
            pairs.insert((point, value.to_array().map(f32::to_bits)));
        }
    }
    let mut kept: Vec<(u32, Vec3)> = Vec::new();
    for (point, value) in pairs {
        let value = Vec3::from_array(value.map(f32::from_bits));
        let of_point = kept.iter().rev().take_while(|(other, _)| *other == point);
        let is_close =
            |other: Vec3| same.is_some_and(|same| (value - other).abs().max_element() <= same);
        if !of_point.map(|(_, other)| *other).any(is_close) {
            kept.push((point, value));
        }
    }
    let (mut sum, mut twist) = (DVec3::ZERO, DVec3::ZERO);
    for &(point, value) in &kept {
        sum += value.as_dvec3();
        twist += place(point).cross(value.as_dvec3());
    }
    format!("{} {} {}", kept.len(), numbers(sum), numbers(twist))
}

fn everywhere(value: Vec3) -> String {
    format!("all {}", numbers(value.as_dvec3()))
}

fn world_box(points: &[DVec3], to_world: DAffine3) -> [DVec3; 2] {
    points
        .iter()
        .map(|&point| to_world.transform_point3(point))
        .fold(
            [DVec3::INFINITY, DVec3::NEG_INFINITY],
            |[low, high], point| [low.min(point), high.max(point)],
        )
}

fn numbers(vector: DVec3) -> String {
    vector.to_array().map(number).join(" ")
}

/// Nine digits, which is more than single precision has.
fn number(value: f64) -> String {
    if value.abs() < 1e-12 {
        return "0".into();
    }
    let decimals = (8 - value.abs().log10().floor() as i32).max(0) as usize;
    let text = format!("{value:.decimals$}");
    if text.contains('.') {
        text.trim_end_matches('0').trim_end_matches('.').into()
    } else {
        text
    }
}
