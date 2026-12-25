//! What the shapes of a scene bring along for their materials, by name.

use crate::bridge::{self, Primvars};
use crate::color;
use crate::scene::{NamedValues, Values};

/// The name of a shape's own color. Things without a material show it.
pub const DISPLAY_COLOR: &str = "displayColor";
/// How solid a shape is, for things without a material.
pub const DISPLAY_OPACITY: &str = "displayOpacity";

/// What to call values in a message.
pub fn called(name: &str) -> String {
    match name {
        DISPLAY_COLOR => "colors".to_owned(),
        _ => format!("values called `{name}`"),
    }
}

/// Values as the file spreads them, with colors as linear Rec. 709. The spread is empty when
/// there are none, or none that can be used, which `missing` then says.
pub fn read(primvars: &Primvars, name: &str, missing: &mut Vec<String>) -> bridge::Values {
    let called = called(name);
    let mut values = match primvars.values(name) {
        Ok(values) => values,
        Err(error) => {
            missing.push(format!("Its {called} are not used: {error}."));
            return bridge::Values::default();
        }
    };
    if values.numbers.iter().any(|number| !number.is_finite()) {
        missing.push(format!(
            "Some of its {called} are not numbers. They are not used."
        ));
        return bridge::Values::default();
    }
    let made_linear = match values.width {
        3 => color::make_linear(&mut values.numbers, &values.color_space),
        // The fourth number of a color says how solid it is.
        4 if !values.color_space.is_empty() => {
            let numbers = values.numbers.as_chunks_mut::<4>().0;
            let mut colors: Vec<_> = numbers.iter().map(|&[r, g, b, _]| [r, g, b]).collect();
            let done = color::make_linear(colors.as_flattened_mut(), &values.color_space);
            for (all, color) in numbers.iter_mut().zip(colors) {
                all[..3].copy_from_slice(&color);
            }
            done
        }
        _ => Ok(()),
    };
    missing.extend(made_linear.err());
    values
}

/// For things without faces and points that values could belong to.
pub fn everywhere(
    kind: &str,
    name: &str,
    given: &bridge::Values,
    missing: &mut Vec<String>,
) -> Option<NamedValues> {
    if given.spread.is_empty() {
        return None;
    }
    let (called, count) = (called(name), given.numbers.len() / given.width.max(1));
    if given.spread != "constant" {
        missing.push(format!(
            "Its {called} change along the surface, which a `{kind}` cannot show yet."
        ));
        return None;
    }
    if count != 1 {
        missing.push(format!(
            "It has {count} {called}, but needs 1. They are not used."
        ));
        return None;
    }
    let numbers = &given.numbers;
    Some(match given.width {
        1 => NamedValues::One(Values::Everywhere(numbers[0])),
        2 => NamedValues::Two(Values::Everywhere(glam::Vec2::from_slice(numbers))),
        3 => NamedValues::Three(Values::Everywhere(glam::Vec3::from_slice(numbers))),
        _ => NamedValues::Four(Values::Everywhere(glam::Vec4::from_slice(numbers))),
    })
}
