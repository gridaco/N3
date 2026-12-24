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

    /// The matrices of MaterialX for these are written down in `cmlib_ng.mtlx`.
    #[test]
    fn the_words_of_materialx_are_known() {
        close(
            converted([1.0, 0.0, 0.0], "acescg"),
            [1.705, -0.130, -0.024],
        );
        close(
            converted([0.0, 1.0, 0.0], "lin_displayp3"),
            [-0.225, 1.042, -0.079],
        );
        close(
            converted([1.0, 0.0, 0.0], "lin_adobergb"),
            [1.398, 0.0, 0.0],
        );
        close(converted([0.5; 3], "adobergb"), [0.2177; 3]);
        close(converted([0.5; 3], "g22_rec709"), [0.2176; 3]);
        close(converted([0.5; 3], "rec709_display"), [0.1895; 3]);
        close(converted([0.5; 3], "srgb_texture"), [0.214; 3]);
        assert_eq!(converted([0.5; 3], "none"), [0.5; 3]);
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
