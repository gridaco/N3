//! Transient display choices. The picture stays live in every mode.

use egui::{Button, Ui};
use glam::{UVec2, Vec3};
use n3_render::{Grid, InspectionStyle, InspectionView, Picture, Renderer, Shading};

use super::{App, World, vertices::Vertices};
use crate::{Error, view::Axis};

mod wires;
use wires::Wires;

#[derive(Debug, Default)]
pub(super) struct Display {
    pub shading: Shading,
    pub grid: bool,
    pub edges: bool,
    pub hide_cage: bool,
    view: Option<InspectionView>,
    pub wires: Option<Wires>,
}

impl Display {
    pub fn name(&self) -> &'static str {
        match self.shading {
            Shading::Rendered => "Rendered",
            Shading::Wireframe => "Wireframe",
            Shading::Solid => "Solid",
        }
    }

    fn backdrop(&self) -> bool {
        self.grid || self.shading != Shading::Rendered
    }

    pub fn pending(&self) -> bool {
        self.wires.as_ref().is_some_and(Wires::pending)
    }

    pub fn prepare(
        &mut self,
        world: &World,
        renderer: &mut Renderer,
        picture: &Picture,
        moving: bool,
    ) -> Result<(), Error> {
        if self.backdrop() && self.view.is_none() {
            self.view = Some(renderer.inspection_view()?);
        }
        if !self.edges && self.shading != Shading::Wireframe {
            self.wires = None;
            return Ok(());
        }
        let wires = self
            .wires
            .get_or_insert_with(|| Wires::new(world, picture, moving));
        wires.advance(world, renderer, picture);
        Ok(())
    }

    pub fn active(&self) -> bool {
        self.backdrop() || self.wires.is_some()
    }

    pub fn grid(&self, plane: Option<Axis>, spacing: f32) -> Option<Grid> {
        let axes = match plane {
            Some(Axis::Front | Axis::Back) => [Vec3::X, Vec3::Y],
            Some(Axis::Left | Axis::Right) => [Vec3::Z, Vec3::Y],
            _ => [Vec3::X, Vec3::Z],
        };
        self.grid.then_some(Grid { axes, spacing })
    }

    pub fn paint(
        &self,
        picture: &Picture,
        style: InspectionStyle,
        grid: Option<Grid>,
        active: Option<&Vertices>,
        pass: &mut wgpu::RenderPass,
    ) {
        if self.backdrop()
            && let Some(view) = &self.view
        {
            view.paint(
                picture,
                style.size,
                style.pixels_per_point,
                self.shading,
                grid,
                pass,
            );
        }
        if let Some(wires) = &self.wires {
            wires.paint(picture, style, active.map(|m| m.source.path.as_str()), pass);
        }
    }

    pub fn style(&self, size: UVec2, pixels_per_point: f32, xray: bool) -> InspectionStyle {
        InspectionStyle {
            size,
            pixels_per_point,
            markers: false,
            edges: true,
            through: xray,
            rear_edges: self.shading == Shading::Wireframe,
            hover: None,
        }
    }
}

impl App {
    pub(super) fn display_choices(&mut self, ui: &mut Ui) {
        ui.set_min_width(192.);
        ui.weak("Hold Z to choose");
        for (mode, name, tip) in [
            (
                Shading::Rendered,
                "Rendered",
                "Materials and lighting from the live render",
            ),
            (
                Shading::Solid,
                "Solid",
                "Neutral light on the first visible surface",
            ),
            (
                Shading::Wireframe,
                "Wireframe",
                "Original polygon loops with quieter rear edges",
            ),
        ] {
            if ui
                .radio_value(&mut self.display.shading, mode, name)
                .on_hover_text(tip)
                .clicked()
            {
                ui.close();
            }
        }
        ui.separator();
        ui.checkbox(&mut self.display.grid, "Grid")
            .on_hover_text("At the stage origin · spacing follows display units");
        ui.checkbox(&mut self.display.edges, "Polygon edges")
            .on_hover_text("Show source outlines over Rendered and Solid");
        if self.vertices.is_some() {
            let mut cage = !self.display.hide_cage;
            if ui.checkbox(&mut cage, "Active mesh edges").changed() {
                self.display.hide_cage = !cage;
            }
        }
        if ui
            .add(Button::selectable(self.xray, "X-ray").shortcut_text("⌥Z"))
            .on_hover_text("Include covered objects and points in area selection and cycling")
            .clicked()
        {
            self.xray = !self.xray;
            ui.close();
        }
    }
}
