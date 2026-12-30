//! One composed mesh, in one copy, at one time. Selection never writes to USD.

use std::collections::BTreeSet;

use egui::{Rect, Ui};
use glam::{DAffine3, DVec2, DVec3, Vec2};
use n3_hydra::SourceMesh;
use n3_render::{Bounds, Inspection, Picture, Renderer, Seen};

use super::selection::Pick;
use super::{App, World, place_in};
use crate::Error;

#[derive(Debug)]
pub(super) struct Vertices {
    pub source: SourceMesh,
    pub parts: Vec<Seen>,
    paths: Vec<String>,
    pub to_world: DAffine3,
    pub surface: Inspection,
    pub selected: Vec<u32>,
    pub active: Option<u32>,
    pub hover: Option<u32>,
    pub span: Option<Bounds>,
    triangles: usize,
    polygons: usize,
    frame: Option<f64>,
}

impl Vertices {
    fn open(
        world: &World,
        renderer: &mut Renderer,
        owner: &str,
        choice: Option<&str>,
    ) -> Result<Self, String> {
        // Expand only a picked object or small group. Inspecting the root
        // of a forest should never format paths for every leaf instance.
        let parts = world.parts(owner);
        if parts.len() > 4096 {
            if owner.contains('[')
                && let Some(first) = parts.first().and_then(|&id| world.surface(id))
                && first.matches('[').count() > 1
            {
                return Err("This copy contains nested point instancers. Its source points cannot be matched reliably.".into());
            }
            return Err("Choose a mesh or a single instance inside this group.".into());
        }
        let paths: BTreeSet<_> = parts
            .into_iter()
            .filter(|id| matches!(id, Seen::Object(_)))
            .filter_map(|id| world.surface(id))
            .collect();
        let paths: Vec<_> = paths.into_iter().collect();
        let path = choice
            .or_else(|| paths.first().map(String::as_str))
            .ok_or("This prim has no visible surface at the current time.")?;
        if !paths.iter().any(|p| p == path) {
            return Err("The inspected surface is no longer present.".into());
        }
        let source = world.stage().source_mesh(path).map_err(|e| e.to_string())?;
        let (parts, to_world, triangles) = placement(world, path)?;
        let surface = renderer
            .inspect_mesh(&source.points, &source.faces)
            .map_err(|e| e.to_string())?;
        Ok(Self {
            polygons: source.faces.iter().filter(|f| !f.is_empty()).count(),
            source,
            parts,
            paths,
            to_world,
            triangles,
            surface,
            selected: Vec::new(),
            active: None,
            hover: None,
            span: None,
            frame: world.frame(),
        })
    }

    pub fn follow(
        &mut self,
        world: &World,
        renderer: &mut Renderer,
        changed: bool,
    ) -> Result<(), String> {
        if self.frame == world.frame() && !changed {
            return Ok(());
        }
        let path = &self.source.path;
        let source = world.stage().source_mesh(path).map_err(|e| e.to_string())?;
        if !self.source.corresponds(&source) {
            return Err("Mesh topology or instance identity changed. Vertex selection cleared. Inspect the new mesh with Enter.".into());
        }
        (self.parts, self.to_world, self.triangles) = placement(world, path)?;
        let rebuilt = self.source.points != source.points;
        if rebuilt {
            self.surface = renderer
                .inspect_mesh(&source.points, &source.faces)
                .map_err(|e| e.to_string())?;
        }
        self.source = source;
        self.frame = world.frame();
        self.hover = None;
        if rebuilt {
            self.upload().map_err(|e| e.to_string())?;
        }
        self.measure();
        Ok(())
    }

    pub fn position(&self, index: u32) -> DVec3 {
        self.to_world
            .transform_point3(self.source.points[index as usize].as_dvec3())
    }

    fn measure(&mut self) {
        self.span = self
            .selected
            .iter()
            .map(|&index| {
                let point = self.position(index);
                Bounds {
                    low: point,
                    high: point,
                }
            })
            .reduce(Bounds::and);
    }

    fn upload(&mut self) -> Result<(), Error> {
        let mut flags = vec![false; self.source.points.len()];
        for &index in &self.selected {
            flags[index as usize] = true;
        }
        // Test the whole authored polygon before even looking at its
        // tessellation. Three corners of a quad never color a triangle.
        let complete: Vec<bool> = self
            .source
            .faces
            .iter()
            .map(|face| !face.is_empty() && face.iter().all(|&p| flags[p as usize]))
            .collect();
        let triangles: Vec<_> = self
            .source
            .fill
            .iter()
            .filter_map(|&(face, triangle)| complete[face as usize].then_some(triangle))
            .collect();
        self.surface.select(&flags, &triangles)?;
        Ok(())
    }

    pub fn update(&mut self, indices: Vec<u32>, active: Option<u32>) -> Result<(), Error> {
        if self.selected != indices {
            self.selected = indices;
            self.measure();
            self.upload()?;
        }
        self.active = active.or_else(|| self.selected.last().copied());
        Ok(())
    }

    pub fn nearest(
        &mut self,
        picture: &Picture,
        at: DVec2,
        view: Rect,
        through: bool,
    ) -> Result<Option<u32>, Error> {
        let radius = Vec2::new(8. / view.width(), 8. / view.height());
        match self.surface.points(picture) {
            Ok(map) => Ok(map.nearest(at.as_vec2(), radius, through)),
            Err(n3_render::Error::NotDrawnYet) => Ok(None),
            Err(e) => Err(e.into()),
        }
    }

    pub fn click(&mut self, point: Option<u32>, toggle: bool) -> Result<(), Error> {
        if !toggle {
            return self.update(point.into_iter().collect(), point);
        }
        let Some(point) = point else { return Ok(()) };
        let mut selected = self.selected.clone();
        let active = match selected.binary_search(&point) {
            Ok(i) => {
                selected.remove(i);
                None
            }
            Err(i) => {
                selected.insert(i, point);
                Some(point)
            }
        };
        self.update(selected, active)
    }

    pub fn pick(
        &mut self,
        picture: &Picture,
        view: Rect,
        what: Pick,
        through: bool,
    ) -> Result<(), Error> {
        let map = match self.surface.points(picture) {
            Ok(map) => map,
            Err(n3_render::Error::NotDrawnYet) => return Ok(()),
            Err(e) => return Err(e.into()),
        };
        let region = match what {
            Pick::Box(area) => area.rect,
            _ => view,
        };
        let [low, high] = [region.min, region.max].map(|p| place_in(view, p).as_vec2());
        let mut indices = map.within(low, high, through);
        match what {
            Pick::Box(area) if area.add => {
                indices.extend(&self.selected);
                indices.sort_unstable();
                indices.dedup();
            }
            Pick::Next { back } => {
                if indices.is_empty() {
                    return Ok(());
                }
                let next = if back {
                    let end = self
                        .active
                        .map_or(0, |active| indices.partition_point(|&i| i < active));
                    indices[(end + indices.len() - 1) % indices.len()]
                } else {
                    let start = self
                        .active
                        .map_or(0, |active| indices.partition_point(|&i| i <= active));
                    indices[start % indices.len()]
                };
                return self.click(Some(next), false);
            }
            _ => {}
        }
        self.update(indices, None)
    }
}

/// A material split keeps the same mesh space in all its parts.
fn placement(world: &World, path: &str) -> Result<(Vec<Seen>, DAffine3, usize), String> {
    let parts: Vec<_> = world
        .parts(path)
        .into_iter()
        .filter(|&p| world.surface(p).as_deref() == Some(path))
        .collect();
    let mut transforms = parts.iter().filter_map(|&part| {
        let Seen::Object(id) = part else { return None };
        Some(world.scene.object(id)?.to_world)
    });
    let transform = transforms.next().ok_or(
        "This mesh is hidden or no longer has a displayed surface. Vertex selection cleared.",
    )?;
    if transforms.any(|m| m != transform) {
        return Err("The parts of this mesh have different transforms.".into());
    }
    let triangles = parts
        .iter()
        .filter_map(|&part| match part {
            Seen::Object(id) => world.scene.triangle_count(id),
            Seen::Light(_) => None,
        })
        .sum();
    Ok((parts, transform, triangles))
}

impl App {
    pub(super) fn toggle_vertices(&mut self) {
        self.notice = None;
        if self.vertices.take().is_none() {
            self.inspect_path(None);
        }
    }

    fn inspect_path(&mut self, choice: Option<&str>) {
        let (Some(world), Some(selected)) = (&self.world, &self.selected) else {
            return;
        };
        match Vertices::open(world, &mut self.renderer, &selected.path, choice) {
            Ok(mesh) => {
                if self
                    .local
                    .as_ref()
                    .is_some_and(|local| !mesh.parts.iter().any(|id| local.parts.contains(id)))
                {
                    self.notice = Some("Leave Local View to inspect this mesh.".into());
                    return;
                }
                self.hover = Default::default();
                self.vertices = Some(mesh);
                self.notice = None;
            }
            Err(why) => self.notice = Some(why),
        }
    }

    pub(crate) fn vertex_panel(&mut self, ui: &mut Ui) {
        let inspecting = self.vertices.is_some();
        if !inspecting
            && !self
                .selected
                .as_ref()
                .is_some_and(|s| s.parts.iter().any(|p| matches!(p, Seen::Object(_))))
        {
            if let Some(why) = &self.notice {
                ui.weak(why);
            }
            return;
        }
        ui.horizontal(|ui| {
            let label = if inspecting {
                "Exit vertices"
            } else {
                "Inspect vertices"
            };
            if ui
                .button(label)
                .on_hover_text("Enter · Inspect the active mesh")
                .clicked()
            {
                self.toggle_vertices();
            }
            if self.vertices.is_some() {
                ui.checkbox(&mut self.xray, "X-ray")
                    .on_hover_text("Option+Z · Include hidden points");
            }
        });
        if let Some(why) = &self.notice {
            ui.colored_label(ui.visuals().warn_fg_color, why);
        }
        let Some(mesh) = &self.vertices else {
            return;
        };
        let mut next = None;
        if mesh.paths.len() > 1 {
            let short = |path: &str| {
                path.rsplit_once(']')
                    .map_or(path, |(_, p)| p)
                    .trim_start_matches('/')
                    .to_owned()
            };
            egui::ComboBox::from_id_salt("source part")
                .width(ui.available_width())
                .selected_text(short(&mesh.source.path))
                .show_ui(ui, |ui| {
                    for path in &mesh.paths {
                        if ui
                            .selectable_label(*path == mesh.source.path, short(path))
                            .on_hover_text(path)
                            .clicked()
                        {
                            next = Some(path.clone());
                        }
                    }
                });
        }
        ui.label(
            egui::RichText::new(format!(
                "{} of {} vertices selected",
                mesh.selected.len(),
                mesh.source.points.len()
            ))
            .strong(),
        );
        ui.weak(format!(
            "{} polygons · {} display triangles",
            mesh.polygons, mesh.triangles
        ));
        if mesh.source.smoothing != "none" {
            ui.weak(format!("Source cage · {}", mesh.source.smoothing));
        }
        ui.add(
            egui::Label::new(format!("Source · {}", mesh.source.prim))
                .wrap()
                .selectable(true),
        );
        if let Some(index) = mesh.hover.or(mesh.active) {
            let p = mesh.position(index);
            let title = if mesh.hover.is_some() {
                "Hover"
            } else {
                "Active"
            };
            ui.label(format!("{title} · #{index}"));
            ui.label(format!("{:.5}, {:.5}, {:.5} m", p.x, p.y, p.z));
        }
        if !mesh.selected.is_empty() {
            ui.weak("Point index · local XYZ in stage units");
            egui::ScrollArea::vertical()
                .id_salt("point index")
                .max_height(107.)
                .show_rows(ui, 17., mesh.selected.len(), |ui, range| {
                    for i in range {
                        let id = mesh.selected[i];
                        let p = mesh.source.points[id as usize];
                        let values = format!("#{id}   {:.5}  {:.5}  {:.5}", p.x, p.y, p.z);
                        ui.add(
                            egui::Label::new(egui::RichText::new(values).small())
                                .truncate()
                                .selectable(true),
                        );
                    }
                });
        }
        ui.weak("Shift-click to toggle · Enter to exit");
        if let Some(path) = next {
            self.inspect_path(Some(&path));
        }
    }
}
