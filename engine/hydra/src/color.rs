//! Colors as linear Rec. 709.

use crate::bridge;

/// The colors of a shape or of copies, still spread as the file says. The second part says
/// what about them is not shown.
pub fn display(
    hydra: &bridge::Scene,
    path: &str,
) -> Result<(bridge::Values, Vec<String>), cxx::Exception> {
    let mut missing = Vec::new();
    let mut colors = hydra.triples(path, "displayColor")?;
    if let Err(what) = make_linear(&mut colors.numbers, &colors.color_space) {
        missing.push(what);
    }
    if colors.numbers.iter().any(|number| !number.is_finite()) {
        missing.push("Some of its colors are not numbers. They are not used.".to_owned());
        colors = bridge::Values::default();
    }
    let count = colors.numbers.len() / 3;
    if colors.spread == "constant" && count != 1 {
        missing.push(format!(
            "It has {count} colors, but needs 1. They are not used."
        ));
        colors = bridge::Values::default();
    }
    if hydra
        .singles(path, "displayOpacity")?
        .numbers
        .iter()
        .any(|&opacity| opacity < 1.0)
    {
        missing.push("It is partly see-through. It is shown solid.".to_owned());
    }
    Ok((colors, missing))
}

/// Changes colors to linear Rec. 709, which is also what USD takes them for when nobody
/// says anything. In an unknown color space they stay as they are, and this says so.
pub fn make_linear(numbers: &mut [f32], space: &str) -> Result<(), String> {
    if space.is_empty() || bridge::make_linear_rec709(numbers, space) {
        Ok(())
    } else {
        Err(format!(
            "Its color space `{space}` is unknown. The colors are used as linear Rec. 709."
        ))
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
