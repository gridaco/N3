//! How the interface looks. All of it is gray, because colors next to a picture change
//! how the picture's own colors look.

use std::sync::Arc;

use egui::epaint::text::Tag;
use egui::{Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Stroke};
use egui::{RichText, TextStyle, vec2};

/// Behind everything, and around the picture.
pub const BACKGROUND: Color32 = Color32::from_gray(23);
/// The part of a bar that is done.
pub const DONE: Color32 = Color32::from_gray(80);
/// The line around what is selected.
pub const SELECTED: Color32 = Color32::from_rgb(61, 132, 219);

const TEXT: Color32 = Color32::from_gray(235);
const WEAK_TEXT: Color32 = Color32::from_gray(150);
const BORDER: Color32 = Color32::from_gray(56);
const FIELD: Color32 = Color32::from_gray(38);
const TOUCHED: Color32 = Color32::from_gray(52);

const SEMIBOLD: &str = "semibold";

pub fn install(context: &egui::Context) {
    context.set_fonts(fonts());
    context.set_theme(egui::Theme::Dark);
    context.options_mut(|options| {
        options.zoom_with_keyboard = false;
        options.input_options.max_click_dist = 4.;
    });
    context.all_styles_mut(|style| {
        style.spacing.item_spacing = vec2(8.0, 6.0);
        style.spacing.button_padding = vec2(8.0, 4.0);
        style.spacing.interact_size.y = 24.0;
        for (kind, font) in [
            (TextStyle::Body, FontId::proportional(13.0)),
            (TextStyle::Button, FontId::proportional(13.0)),
            (TextStyle::Small, FontId::proportional(11.0)),
        ] {
            style.text_styles.insert(kind, font);
        }
        let visuals = &mut style.visuals;
        visuals.panel_fill = BACKGROUND;
        visuals.window_fill = BACKGROUND;
        visuals.window_stroke = Stroke::new(1.0, BORDER);
        visuals.extreme_bg_color = FIELD;
        visuals.weak_text_color = Some(WEAK_TEXT);
        visuals.selection.bg_fill = SELECTED.gamma_multiply(0.5);
        visuals.selection.stroke = Stroke::new(1.0, TEXT);
        let widgets = &mut visuals.widgets;
        widgets.noninteractive.bg_stroke = Stroke::new(1.0, BORDER);
        widgets.noninteractive.fg_stroke.color = TEXT;
        for (widget, fill) in [
            (&mut widgets.inactive, FIELD),
            (&mut widgets.open, FIELD),
            (&mut widgets.hovered, TOUCHED),
            (&mut widgets.active, TOUCHED),
        ] {
            widget.bg_fill = fill;
            widget.weak_bg_fill = fill;
            widget.bg_stroke = Stroke::NONE;
            widget.fg_stroke.color = TEXT;
            widget.corner_radius = CornerRadius::same(5);
            widget.expansion = 0.0;
        }
    });
}

/// The title of a part of the interface.
pub fn title(text: &str) -> RichText {
    RichText::new(text).family(FontFamily::Name(SEMIBOLD.into()))
}

/// One font in two weights.
fn fonts() -> FontDefinitions {
    let mut fonts = FontDefinitions::empty();
    let weights = [
        ("regular", 400.0, FontFamily::Proportional),
        (SEMIBOLD, 600.0, FontFamily::Name(SEMIBOLD.into())),
    ];
    for (name, weight, family) in weights {
        let bytes = include_bytes!("../../../assets/fonts/inter/InterVariable.ttf");
        let mut data = FontData::from_static(bytes);
        data.tweak.coords.push(Tag::new(b"wght"), weight);
        fonts.font_data.insert(name.to_owned(), Arc::new(data));
        fonts.families.insert(family, vec![name.to_owned()]);
    }
    let regular = vec!["regular".to_owned()];
    fonts.families.insert(FontFamily::Monospace, regular);
    fonts
}
