//! Colors as linear Rec. 709.

use crate::bridge;
use crate::values::{self, DISPLAY_COLOR, DISPLAY_OPACITY};

/// The colors of a shape or of copies, still spread as the file says. The second part says
/// what about them is not shown.
pub fn display(primvars: &bridge::Primvars) -> (bridge::Values, Vec<String>) {
    let mut missing = Vec::new();
    let mut colors = values::read(primvars, DISPLAY_COLOR, &mut missing);
    let count = colors.numbers.len() / colors.width.max(1);
    if !colors.spread.is_empty() && colors.width != 3 {
        let width = colors.width;
        missing.push(format!(
            "Its colors have {width} numbers each, not 3. They are not used."
        ));
        colors = bridge::Values::default();
    } else if colors.spread == "constant" && count != 1 {
        missing.push(format!(
            "It has {count} colors, but needs 1. They are not used."
        ));
        colors = bridge::Values::default();
    }
    let opacity = values::read(primvars, DISPLAY_OPACITY, &mut Vec::new());
    if opacity.numbers.iter().any(|&opacity| opacity < 1.0) {
        missing.push("It is partly see-through. It is shown solid.".to_owned());
    }
    (colors, missing)
}

/// Changes colors to linear Rec. 709, which is also what USD takes them for when nobody
/// says anything. In an unknown color space they stay as they are, and this says so.
pub fn make_linear(numbers: &mut [f32], space: &str) -> Result<(), String> {
    if space.is_empty() || bridge::make_linear_rec709(numbers, name_in_openusd(space)) {
        Ok(())
    } else {
        Err(format!(
            "Its color space `{space}` is unknown. The colors are used as linear Rec. 709."
        ))
    }
}

/// The words of MaterialX, and older ones, for the color spaces that OpenUSD knows.
fn name_in_openusd(space: &str) -> &str {
    match space {
        "Raw" | "none" => "raw",
        "lin_rec709" | "lin_srgb" => "lin_rec709_scene",
        "sRGB" | "srgb_texture" => "srgb_rec709_scene",
        "g18_rec709" => "g18_rec709_scene",
        "g22_rec709" => "g22_rec709_scene",
        // The curve of a screen that follows Rec. 709.
        "rec709_display" => "g24_rec709_scene",
        "acescg" | "lin_ap1" => "lin_ap1_scene",
        "g22_ap1" => "g22_ap1_scene",
        "adobergb" => "g22_adobergb_scene",
        "lin_adobergb" => "lin_adobergb_scene",
        "srgb_displayp3" => "srgb_p3d65_scene",
        "lin_displayp3" => "lin_p3d65_scene",
        "lin_rec2020" => "lin_rec2020_scene",
        other => other,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn converted(color: [f32; 3], space: &str) -> [f32; 3] {
        let mut color = color;
        make_linear(&mut color, space).unwrap();
        color
    }

    fn close(found: [f32; 3], expected: [f32; 3]) {
        assert!(
            found
                .iter()
                .zip(expected)
                .all(|(a, b)| (a - b).abs() < 1e-3),
            "{found:?} instead of {expected:?}"
        );
    }

    #[test]
    fn known_spaces_are_converted() {
        assert_eq!(converted([0.1, 0.2, 0.3], ""), [0.1, 0.2, 0.3]);
        close(
            converted([0.1, 0.2, 0.3], "lin_rec709_scene"),
            [0.1, 0.2, 0.3],
        );
        // The curve of sRGB, whose middle gray is much darker as light.
        close(
            converted([0.5, 0.5, 0.5], "srgb_rec709_scene"),
            [0.214, 0.214, 0.214],
        );
        // Full red in ACEScg is stronger than any red in Rec. 709.
        close(
            converted([1.0, 0.0, 0.0], "lin_ap1_scene"),
            [1.705, -0.130, -0.024],
        );
        // Numbers that are not meant as a color stay as they are.
        assert_eq!(converted([0.1, 0.2, 0.3], "raw"), [0.1, 0.2, 0.3]);
    }

    /// The matrices and curves of MaterialX for these are written down in `cmlib_ng.mtlx`, except
    /// for Rec. 2020, which it does not have.
    #[test]
    fn the_words_of_materialx_are_known() {
        let as_it_is = [0.75, 0.25, 0.5];
        for (space, expected) in [
            ("none", as_it_is),
            ("lin_rec709", as_it_is),
            ("srgb_texture", [0.5225, 0.0509, 0.2140]),
            ("sRGB", [0.5225, 0.0509, 0.2140]),
            ("g18_rec709", [0.5958, 0.0825, 0.2872]),
            ("g22_rec709", [0.5310, 0.0474, 0.2176]),
            ("rec709_display", [0.5014, 0.0359, 0.1895]),
            ("lin_displayp3", [0.8625, 0.2290, 0.5147]),
            ("srgb_displayp3", [0.6286, 0.0310, 0.2208]),
            ("lin_adobergb", [0.9492, 0.2500, 0.5107]),
            ("adobergb", [0.7239, 0.0474, 0.2251]),
            ("lin_rec2020", [1.0620, 0.1856, 0.5206]),
            ("acescg", [1.0817, 0.1822, 0.5262]),
            ("lin_ap1", [1.0817, 0.1822, 0.5262]),
            ("g22_ap1", [0.8579, -0.0174, 0.2321]),
        ] {
            close(converted(as_it_is, space), expected);
        }
    }

    #[test]
    fn unknown_spaces_are_named() {
        let mut color = [0.1, 0.2, 0.3];
        let what = make_linear(&mut color, "crayons").unwrap_err();
        assert_eq!(
            what,
            "Its color space `crayons` is unknown. The colors are used as linear Rec. 709."
        );
        assert_eq!(color, [0.1, 0.2, 0.3]);
    }
}
