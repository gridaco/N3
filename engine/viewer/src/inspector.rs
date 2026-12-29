//! A path belongs to the stage. Object and light IDs belong to one evaluation of it.

use std::collections::HashSet;

use egui::{Button, RichText, ScrollArea, Sense, Ui, vec2};
use glam::DAffine3;
use n3_hydra::{Inspection, PrimInfo, Stage};
use n3_render::{Bounds, Seen};

use crate::world::World;

#[derive(Debug)]
pub struct Selected {
    /// Includes the copy number for a point instancer.
    pub path: String,
    /// In the order chosen. The last path drives the Inspector.
    pub paths: Vec<String>,
    pub spans: Vec<Bounds>,
    pub parts: Vec<Seen>,
    pub details: Result<Inspection, n3_hydra::Error>,
    pub transform: Result<DAffine3, n3_hydra::Error>,
    frame: Option<f64>,
}

impl Selected {
    pub fn many(world: &World, paths: Vec<String>) -> Self {
        let path = paths
            .last()
            .expect("a selection has an active prim")
            .clone();
        let prim = prim_path(&path);
        let (parts, spans) = geometry(world, &paths);
        Self {
            parts,
            spans,
            paths,
            details: world.stage().inspect(prim),
            transform: world.stage().place_of(prim),
            frame: world.frame(),
            path,
        }
    }

    pub fn prim_path(&self) -> &str {
        prim_path(&self.path)
    }

    pub fn refresh(&mut self, world: &World, changed: bool) {
        if changed {
            (self.parts, self.spans) = geometry(world, &self.paths);
        }
        // A USD attribute can animate even if nothing changes in the picture.
        if self.frame != world.frame() {
            self.frame = world.frame();
            self.details = world.stage().inspect(self.prim_path());
            self.transform = world.stage().place_of(self.prim_path());
        }
    }
}

pub fn bounds(world: &World, parts: &[Seen]) -> Option<Bounds> {
    parts
        .iter()
        .filter_map(|part| match part {
            Seen::Object(id) => world.scene.bounds_of(*id).ok(),
            Seen::Light(_) => None,
        })
        .reduce(Bounds::and)
}

pub fn geometry(world: &World, paths: &[String]) -> (Vec<Seen>, Vec<Bounds>) {
    let mut known = HashSet::new();
    let mut parts = Vec::new();
    let mut spans = Vec::new();
    for path in paths {
        let group = world.parts(path);
        spans.extend(bounds(world, &group));
        parts.extend(group.into_iter().filter(|p| known.insert(*p)));
    }
    (parts, spans)
}

/// A numbered copy is an entry in an array. The instancer is the prim we can inspect.
pub fn prim_path(path: &str) -> &str {
    path.split_once('[').map_or(path, |(prim, _)| prim)
}

#[derive(Debug)]
struct Row {
    prim: PrimInfo,
    depth: usize,
    open: bool,
}

/// Only expanded prims have rows for their children. Drawing visits the rows on screen.
#[derive(Debug, Default)]
pub struct Tree {
    rows: Vec<Row>,
    reveal: Option<usize>,
    problem: Option<String>,
}

impl Tree {
    pub fn new(stage: &Stage) -> Self {
        let mut tree = Self::default();
        tree.insert(stage, "/", 0, 0);
        if let Some(first) = tree.rows.iter().position(|row| row.prim.has_children) {
            tree.toggle(stage, first);
        }
        tree.reveal = Some(0);
        tree
    }

    fn insert(&mut self, stage: &Stage, path: &str, at: usize, depth: usize) {
        match stage.children(path) {
            Ok(children) => {
                let rows = children.into_iter().map(|prim| Row {
                    prim,
                    depth,
                    open: false,
                });
                self.rows.splice(at..at, rows);
            }
            Err(error) => self.problem = Some(error.to_string()),
        }
    }

    fn toggle(&mut self, stage: &Stage, at: usize) {
        let row = &mut self.rows[at];
        row.open = !row.open;
        let depth = row.depth;
        let next = at + 1;
        if row.open {
            let path = row.prim.path.clone();
            self.insert(stage, &path, next, depth + 1);
        } else {
            let end = self.rows[next..]
                .iter()
                .take_while(|r| r.depth > depth)
                .count();
            self.rows.drain(next..next + end);
        }
    }

    /// Open the ancestors of a pick even when nobody has visited them yet.
    pub fn reveal(&mut self, stage: &Stage, path: &str) {
        let mut start = 0;
        for (end, _) in path.match_indices('/').skip(1) {
            let Some(offset) = self.rows[start..]
                .iter()
                .position(|r| r.prim.path == path[..end])
            else {
                return;
            };
            start += offset;
            if !self.rows[start].open {
                self.toggle(stage, start);
            }
            start += 1;
        }
        self.reveal = self.rows.iter().position(|r| r.prim.path == path);
    }

    pub fn show(
        &mut self,
        ui: &mut Ui,
        stage: &Stage,
        selected: Option<&Selected>,
        hover: &mut crate::app::Hover,
    ) -> Option<String> {
        if let Some(problem) = &self.problem {
            ui.colored_label(ui.visuals().error_fg_color, problem);
        }
        if self.rows.is_empty() {
            ui.weak("No prims in this stage.");
            return None;
        }
        let height = ui.spacing().interact_size.y;
        ui.spacing_mut().item_spacing = vec2(2.0, 1.0);
        let mut list = ScrollArea::vertical()
            .id_salt("hierarchy")
            .auto_shrink([false; 2]);
        if let Some(index) = self.reveal.take() {
            let center = (index as f32 + 0.5) * (height + ui.spacing().item_spacing.y);
            list = list.vertical_scroll_offset((center - ui.available_height() / 2.0).max(0.0));
        }
        let (mut toggle, mut choice) = (None, None);
        list.show_rows(ui, height, self.rows.len(), |ui, visible| {
            for i in visible {
                let Row { prim, depth, open } = &self.rows[i];
                ui.push_id(&prim.path, |ui| {
                    ui.horizontal(|ui| {
                        ui.add_space((*depth as f32 * 12.0).min(ui.available_width() / 3.0));
                        let icon = vec2(16.0, height);
                        if prim.has_children {
                            let (_, response) = ui.allocate_exact_size(icon, Sense::click());
                            let triangle = egui::Rect::from_center_size(
                                response.rect.center(),
                                vec2(11.0, 11.0),
                            );
                            egui::collapsing_header::paint_default_icon(
                                ui,
                                if *open { 1.0 } else { 0.0 },
                                &response.clone().with_new_rect(triangle),
                            );
                            if response
                                .on_hover_text(if *open { "Collapse" } else { "Expand" })
                                .clicked()
                            {
                                toggle = Some(i);
                            }
                        } else {
                            ui.allocate_space(icon);
                        }
                        let name = prim.path.rsplit('/').next().unwrap_or(&prim.path);
                        let kind = if prim.active {
                            &prim.type_name
                        } else {
                            "Inactive"
                        };
                        let active = selected
                            .is_some_and(|s| s.paths.iter().any(|p| prim_path(p) == prim.path));
                        let kind = RichText::new(kind).small();
                        let label = Button::selectable(active, name)
                            .right_text(if active { kind } else { kind.weak() })
                            .truncate();
                        // Show the nearest collapsed ancestor of a viewport pick.
                        let over = hover.prim().is_some_and(|path| {
                            path == prim.path
                                || (!*open
                                    && path
                                        .strip_prefix(&prim.path)
                                        .is_some_and(|rest| rest.starts_with('/')))
                        });
                        let label = if !active && over {
                            label.fill(ui.visuals().widgets.hovered.bg_fill)
                        } else {
                            label
                        };
                        let size = vec2(ui.available_width(), height);
                        let response = ui.add_sized(size, label).on_hover_text(&prim.path);
                        if response.hovered() {
                            hover.row = Some(prim.path.clone());
                        }
                        if response.clicked() {
                            choice = Some(prim.path.clone());
                        }
                    })
                });
            }
        });
        if let Some(at) = toggle {
            self.toggle(stage, at);
        }
        choice
    }
}
