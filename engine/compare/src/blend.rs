//! Offline evidence from the same public adapter and drawing path as a comparison.
//! Inspection, drawing and page layout run separately so that a failed draw leaves
//! the scene inventory and any other renderer's pictures intact.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::fs;
use std::path::Path;
use std::time::Instant;

use n3_hydra::{Scene, Stage};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::ours::{OpenScene, patiently};
use crate::{Cycles, OurError, Ours, Picture, Request, sheet};

#[derive(Deserialize)]
struct Job {
    frames: Vec<i32>,
    size: [u32; 2],
    samples: u32,
    bounces: u32,
    usd_camera: Option<String>,
    #[serde(default)]
    mask_paths: BTreeMap<String, BTreeSet<String>>,
    #[serde(default)]
    camera_hidden_lights: BTreeSet<String>,
}

/// Perform one step of `just engine blend`. The job and all outputs are in the same folder.
pub fn run_blend(path: &Path) -> Result<(), OurError> {
    let dir = path.parent().ok_or("the job needs a directory")?;
    let job: Job = serde_json::from_slice(&fs::read(dir.join("job.json"))?)?;
    if job.frames.is_empty() || job.samples == 0 || job.size.contains(&0) {
        return Err("empty frame list, picture or sample count".into());
    }
    match path.file_name().and_then(|n| n.to_str()) {
        Some("inventory") => {
            let mut stage = Stage::open(dir.join("scene.usdc"))?;
            for frame in job.frames {
                stage.show_frame(frame.into());
                let report = inventory(&stage.read()?);
                fs::write(
                    dir.join(format!("read-{frame}.json")),
                    serde_json::to_vec_pretty(&report)?,
                )?;
            }
            Ok(())
        }
        Some("picture") => draw(dir, job),
        Some("sheet") => sheet::blend::write(dir),
        _ => Err("unknown Blender qualification step".into()),
    }
}

#[derive(Default)]
struct Surface {
    pieces: usize,
    shapes: BTreeSet<u32>,
    bindings: BTreeSet<String>,
    copies: BTreeSet<u32>,
}

/// Meshes split by material give several objects. Count instancer indices once,
/// independently of how many submeshes or materials each copy has.
fn inventory(scene: &Scene) -> Value {
    let mut surfaces: BTreeMap<String, Surface> = BTreeMap::new();
    for (i, object) in scene.objects.iter().enumerate() {
        let name = scene.object_path(i);
        let instance = name
            .split_once('[')
            .and_then(|(path, rest)| Some((path, rest.split_once(']')?.0.parse::<u32>().ok()?)));
        let path = instance.map_or(name.as_str(), |(path, _)| path);
        let surface = surfaces.entry(path.into()).or_default();
        surface.pieces += 1;
        if let Some((_, copy)) = instance {
            surface.copies.insert(copy);
        }
        surface.shapes.insert(object.shape);
        if let Some(m) = object.material {
            surface
                .bindings
                .insert(scene.materials[m as usize].path.clone());
        }
    }
    let mut rows = BTreeMap::new();
    for (path, part) in surfaces {
        let shapes = part.shapes.iter().map(|&i| &scene.shapes[i as usize]);
        rows.insert(
            path,
            json!({
                "objects": part.pieces, "instance_indices": part.copies.len(),
                "unique_shapes": part.shapes.len(), "materials": part.bindings,
                "points": shapes.clone().map(|s| s.points.len()).sum::<usize>(),
                "triangles": shapes.clone().map(|s| s.triangles.len()).sum::<usize>(),
                "with_normals": shapes.filter(|s| s.normals.is_some()).count(),
            }),
        );
    }
    let shaders: BTreeMap<_, _> = scene
        .materials
        .iter()
        .map(|m| (&m.path, m.surface_shader()))
        .collect();
    let mut missing: BTreeMap<_, Vec<_>> = BTreeMap::new();
    for note in &scene.missing {
        missing.entry(&note.path).or_default().push(&note.what);
    }
    json!({
        "surfaces": rows, "material_shaders": shaders, "diagnostics": missing,
        "objects": scene.objects.len(), "shapes": scene.shapes.len(),
        "cameras": scene.cameras.iter().map(|c| (&c.path, json!({
            "position_y_up_m": c.to_world.translation.to_array(), "exposure": c.exposure,
            "window_low": c.window_low.to_array(), "window_high": c.window_high.to_array(),
        }))).collect::<BTreeMap<_,_>>(),
        "lights": scene.lights.iter().map(|l| &l.path).collect::<Vec<_>>(),
        "skies": scene.dome_lights.iter().map(|l| &l.path).collect::<Vec<_>>(),
    })
}

fn draw(dir: &Path, job: Job) -> Result<(), OurError> {
    let mut request = Request::new(dir.join("scene.usdc"));
    request.camera = job.usd_camera;
    request.frame = Some(job.frames[0].into());
    request.size = Some(job.size);
    request.bounces = job.bounces;
    request.samples = job.samples;
    let mut view = Cycles::pinned()?.open(&request)?;
    let start = Instant::now();
    let mut ours = Ours::open()?;
    let mut scene = OpenScene::new(&ours, &view)?;
    for (index, frame) in job.frames.into_iter().enumerate() {
        if index > 0 {
            view.frame = frame.into();
            scene.show_frame(view.frame)?;
        }
        let (mut picture, seconds) = ours.finish(&mut scene, &view)?;
        let colors = scene.exposed(&picture)?;
        let elapsed = start.elapsed().as_secs_f64();
        colors.write(&dir.join(format!("n3-{frame}.exr")))?;
        let mut hits = HashMap::new();
        let first = picture.read_first_hits()?;
        for hit in &first {
            if let Some(seen) = hit.seen {
                *hits.entry(seen).or_insert(0_u32) += 1;
            }
        }
        let mut pixels = BTreeMap::new();
        for (&seen, &count) in &hits {
            *pixels.entry(scene.path(seen)).or_insert(0_u32) += count;
        }
        let report = json!({
            "frame": frame, "camera": view.camera, "size": view.size,
            "samples": view.samples, "bounces": view.bounces, "draw_seconds": seconds,
            "elapsed_through_rgb_readback_seconds": elapsed, "visible_pixels": pixels,
            "diagnostics": scene.leaves_out(),
        });
        fs::write(
            dir.join(format!("picture-{frame}.json")),
            serde_json::to_vec_pretty(&report)?,
        )?;
        for (name, paths) in &job.mask_paths {
            let visible: HashSet<_> = hits
                .keys()
                .copied()
                .filter(|&seen| paths.contains(&scene.path(seen)))
                .collect();
            let mask = first
                .iter()
                .map(|hit| hit.seen.is_some_and(|s| visible.contains(&s)));
            compare_mask(dir, name, &colors, mask)?;
        }

        // An extra picture, never the USD comparison. Only hide lights that the
        // Blender camera could not see and that a primary ray actually struck.
        if !job.camera_hidden_lights.is_empty() {
            let lights: Vec<_> = hits
                .keys()
                .copied()
                .filter(|&s| {
                    matches!(s, n3_render::Seen::Light(_))
                        && job.camera_hidden_lights.contains(&scene.path(s))
                })
                .collect();
            let before: BTreeMap<_, _> =
                lights.iter().map(|&s| (scene.path(s), hits[&s])).collect();
            picture.leave_out(&lights);
            patiently(|| {
                ours.renderer
                    .finish(&mut scene.scene, &mut picture, view.samples)
            })?;
            if picture.broken_samples() > 0 {
                return Err("broken samples in the camera visibility control".into());
            }
            scene
                .exposed(&picture)?
                .write(&dir.join("camera-only.exr"))?;
            let after = picture
                .read_first_hits()?
                .iter()
                .filter(|hit| hit.seen.is_some_and(|s| lights.contains(&s)))
                .count();
            fs::write(
                dir.join("camera-only.json"),
                serde_json::to_vec_pretty(&json!({
                    "hidden_light_hits_before": before, "hidden_light_hits_after": after,
                }))?,
            )?;
        }
    }
    Ok(())
}

/// Compare the same named meshes, before any lens distortion from the compositor.
/// White means both, amber only Blender and blue only N3.
fn compare_mask(
    dir: &Path,
    name: &str,
    n3: &Picture,
    hits: impl Iterator<Item = bool>,
) -> Result<(), OurError> {
    let matte = Picture::read(&dir.join(format!("{name}.exr")))?;
    let source = Picture::read(&dir.join("raw.exr"))?;
    if matte.size() != n3.size() || source.size() != n3.size() {
        return Err("the silhouette and picture sizes differ".into());
    }
    let mut counts = [0_u32; 4];
    let mut blender = [0_f64; 3];
    let mut ours = [0_f64; 3];
    let mut overlay = Vec::new();
    for (i, hit) in hits.enumerate() {
        // A majority-coverage Cryptomatte pixel vs the renderer's center sample.
        let code = usize::from(matte.pixels()[i][0] > 0.5) + 2 * usize::from(hit);
        counts[code] += 1;
        if code == 3 {
            for c in 0..3 {
                blender[c] += f64::from(source.pixels()[i][c]);
                ours[c] += f64::from(n3.pixels()[i][c]);
            }
        }
        overlay.push([[0.; 3], [1., 0.34, 0.], [0., 0.35, 1.], [1.; 3]][code]);
    }
    let [_, a, b, both] = counts;
    let union = a + b + both;
    let mean = |color: [f64; 3]| (both > 0).then(|| color.map(|x| x / f64::from(both)));
    let numbers = json!({
        "blender_only": a, "n3_only": b, "intersection": both, "union": union,
        "intersection_over_union": (union>0).then(|| f64::from(both)/f64::from(union)),
        "blender_mean_rgb_in_intersection": mean(blender), "n3_mean_rgb_in_intersection": mean(ours),
    });
    Picture::new(n3.size(), overlay)?.write(&dir.join(format!("{name}-overlap.exr")))?;
    fs::write(
        dir.join(format!("{name}-overlap.json")),
        serde_json::to_vec_pretty(&numbers)?,
    )?;
    Ok(())
}
