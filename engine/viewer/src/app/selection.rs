//! Selections belong to stage paths. A live picture only knows the current parts.

use std::sync::Arc;

use egui::{Color32, Response, Stroke, StrokeKind};
use glam::DVec2;
use n3_render::{Bounds, Seen};

use super::{App, NextExposure, Selected, View, World, place_in};
use crate::Error;
use crate::hands::Marquee;
use crate::inspector::{geometry, prim_path};
use crate::view::Navigation;

#[derive(Debug)]
pub(super) struct Local {
    paths: Vec<String>,
    pub parts: Arc<[Seen]>,
    bounds: Option<Bounds>,
    view: View,
    nav: Navigation,
    camera: Option<String>,
    needs_distance: bool,
    camera_exposure: f32,
    exposure: f32,
    next_exposure: Option<NextExposure>,
}

impl Local {
    pub fn follow(&mut self, world: &World) {
        let (parts, spans) = geometry(world, &self.paths);
        self.parts = parts.into();
        self.bounds = spans.into_iter().reduce(Bounds::and);
    }
}

#[derive(Debug, Default)]
pub(crate) struct Hover {
    pub path: Option<String>,
    pub row: Option<String>,
    pub parts: Vec<Seen>,
    /// Only the first hit matters. A new light sample at the same pose
    /// cannot change it, so staying still needs no readback.
    last: Option<(u64, DVec2)>,
}

impl Hover {
    pub fn prim(&self) -> Option<&str> {
        self.path.as_deref().map(prim_path)
    }

    fn set(&mut self, world: &World, path: Option<String>) -> bool {
        if path == self.path {
            return false;
        }
        self.parts = path.as_deref().map(|p| world.parts(p)).unwrap_or_default();
        self.path = path;
        true
    }
}

#[derive(Debug, Clone, Copy)]
pub(super) enum Pick {
    Box(Marquee),
    All,
    Next { back: bool },
}

impl App {
    pub(super) fn fitting_bounds(&self) -> Option<Bounds> {
        match &self.local {
            Some(local) => local.bounds,
            None => self.world.as_ref()?.scene.bounds(),
        }
    }

    pub(super) fn local_view(&mut self) {
        if let Some(local) = self.local.take() {
            self.view = local.view;
            let (duration, restore) = (self.nav.duration_ms, self.nav.restore);
            self.nav = local.nav;
            self.nav.duration_ms = duration;
            self.nav.restore = restore;
            self.camera = local.camera;
            self.needs_distance = local.needs_distance;
            self.camera_exposure = local.camera_exposure;
            self.exposure = local.exposure;
            self.next_exposure = local.next_exposure;
        } else {
            let Some(selected) = &self.selected else {
                return;
            };
            let (paths, parts) = match &self.vertices {
                Some(mesh) => (vec![mesh.source.path.clone()], mesh.parts.clone()),
                None => (selected.paths.clone(), selected.parts.clone()),
            };
            let Some(bounds) = self
                .world
                .as_ref()
                .and_then(|w| crate::inspector::bounds(w, &parts))
            else {
                return;
            };
            self.nav.finish(&mut self.view);
            self.local = Some(Local {
                paths,
                parts: parts.into(),
                bounds: Some(bounds),
                view: self.view,
                nav: self.nav,
                camera: self.camera.clone(),
                needs_distance: self.needs_distance,
                camera_exposure: self.camera_exposure,
                exposure: self.exposure,
                next_exposure: self.next_exposure,
            });
            self.next_exposure = None;
            self.view.show(bounds, self.size());
            self.detach();
        }
        self.asked = None;
        self.hover = Hover::default();
    }

    pub(crate) fn choose_prim(&mut self, path: Option<String>, toggle: bool, reveal: bool) {
        let mut paths = Vec::new();
        if toggle {
            let Some(path) = path else {
                return;
            };
            if let Some(selected) = self.selected.take() {
                paths = selected.paths;
            }
            if let Some(i) = paths.iter().position(|p| *p == path) {
                paths.remove(i);
            } else {
                paths.push(path);
            }
        } else {
            paths.extend(path);
        }
        self.choose_paths(paths, reveal);
    }

    fn choose_paths(&mut self, paths: Vec<String>, reveal: bool) {
        let Some(world) = &self.world else {
            return;
        };
        self.vertices = None;
        self.notice = None;
        self.selected = (!paths.is_empty()).then(|| Selected::many(world, paths));
        if let Some(selected) = &self.selected {
            if reveal {
                self.tree.reveal(world.stage(), selected.prim_path());
            }
            self.browsing = false;
        }
    }

    pub(super) fn select(&mut self, place: DVec2, toggle: bool) -> Result<(), Error> {
        let (Some(canvas), Some(world)) = (&self.canvas, &self.world) else {
            return Ok(());
        };
        let view = self.viewport_rect();
        if let Some(mesh) = &mut self.vertices {
            if let Some(picture) = canvas.best() {
                let point = mesh.nearest(picture, place, view, self.xray)?;
                mesh.click(point, toggle)?;
            }
            return Ok(());
        }
        let Some(hit) = canvas.first_hit(place)? else {
            return Ok(());
        };
        self.choose_prim(hit.seen.and_then(|seen| world.thing(seen)), toggle, true);
        Ok(())
    }

    pub(super) fn pick(&mut self, what: Pick) -> Result<(), Error> {
        let Some(world) = &self.world else {
            return Ok(());
        };
        let Some(picture) = self.canvas.as_ref().and_then(|c| c.best()) else {
            return Ok(());
        };
        let view = self.viewport_rect();
        if let Some(mesh) = &mut self.vertices {
            return mesh.pick(picture, view, what, self.xray);
        }
        let rect = match what {
            Pick::Box(area) => area.rect.intersect(view),
            _ => view,
        };
        let at = |p| place_in(view, p) * picture.size().as_dvec2();
        let mut visible = match picture.read_visible(
            at(rect.min).floor().as_uvec2(),
            at(rect.max).ceil().as_uvec2(),
        ) {
            Err(n3_render::Error::NotDrawnYet) => return Ok(()),
            other => other?,
        };
        if self.xray {
            let [low, high] = [rect.min, rect.max].map(|p| place_in(view, p).as_vec2());
            visible.extend(
                picture
                    .objects_in(&world.scene, low, high)
                    .map(Seen::Object),
            );
        }
        let mut paths: Vec<_> = visible
            .into_iter()
            .filter_map(|id| world.thing(id))
            .collect();
        paths.sort_unstable();
        paths.dedup();
        match what {
            Pick::Next { back } => {
                let count = paths.len();
                if count == 0 {
                    return Ok(());
                }
                let current = self
                    .selected
                    .as_ref()
                    .and_then(|sel| paths.binary_search(&sel.path).ok());
                let i = match (back, current) {
                    (true, Some(i)) => (i + count - 1) % count,
                    (false, Some(i)) => (i + 1) % count,
                    (true, None) => count - 1,
                    (false, None) => 0,
                };
                self.choose_prim(Some(paths.swap_remove(i)), false, true);
            }
            Pick::Box(Marquee { add: true, .. }) if self.selected.is_some() => {
                let mut old = self.selected.take().unwrap().paths;
                let known: std::collections::HashSet<_> = old.iter().collect();
                paths.retain(|p| !known.contains(p));
                old.extend(paths);
                self.choose_paths(old, true);
            }
            _ => self.choose_paths(paths, true),
        }
        Ok(())
    }

    pub(super) fn feedback(&mut self, picture: &Response) -> Result<(), Error> {
        let ctx = &picture.ctx;
        if let Some(area) = self.hands.marquee {
            let painter = ctx
                .layer_painter(picture.layer_id)
                .with_clip_rect(picture.rect);
            painter.rect_filled(
                area.rect,
                0.,
                Color32::from_rgba_unmultiplied(80, 159, 255, 32),
            );
            painter.rect_stroke(
                area.rect,
                0.,
                Stroke::new(1., Color32::from_rgb(140, 195, 255)),
                StrokeKind::Inside,
            );
        }
        let (Some(canvas), Some(world)) = (&self.canvas, &self.world) else {
            return Ok(());
        };
        let busy = self.hands.engaged()
            || self.nav.moving()
            || self.plays()
            || self.keys.showing_pie()
            || self.is_rendering()
            || egui::Popup::is_any_open(ctx)
            || ctx.input(|i| !i.focused || i.pointer.any_down());
        if let Some(mesh) = &mut self.vertices {
            let over = if !busy
                && let Some(at) = picture.hover_pos()
                && let Some(shown) = canvas.best()
            {
                mesh.nearest(shown, place_in(picture.rect, at), picture.rect, self.xray)?
            } else {
                None
            };
            if mesh.hover != over {
                mesh.hover = over;
                ctx.request_repaint();
            }
            return Ok(());
        }
        let mut over_picture = false;
        let hover = if busy {
            None
        } else if let Some(path) = self.hover.row.take() {
            self.hover.last = None;
            Some(path)
        } else if let Some(at) = picture.hover_pos()
            && let Some(edition) = canvas.edition()
        {
            over_picture = true;
            let place = place_in(picture.rect, at);
            if self.hover.last == Some((edition, place)) {
                return Ok(());
            }
            if let Some(hit) = canvas.first_hit(place)? {
                self.hover.last = Some((edition, place));
                hit.seen.and_then(|id| world.thing(id))
            } else {
                None
            }
        } else {
            None
        };
        if !over_picture {
            self.hover.last = None;
        }
        if self.hover.set(world, hover) {
            ctx.request_repaint();
        }
        Ok(())
    }
}
