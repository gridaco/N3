//! Which numbers the graphics card can count with.

use glam::DAffine3;

/// The largest number in a transform, a shape or a camera. When a ray goes from the camera
/// into the space of a shape, three of them are multiplied, and that still fits into the
/// card's single precision.
const LARGEST: f64 = 1e12;

/// Nothing that is infinite or not a number, and nothing too large.
pub(crate) fn all_fit(numbers: impl IntoIterator<Item = f64>) -> bool {
    numbers.into_iter().all(|number| number.abs() <= LARGEST)
}

/// Whether the card can take things to where this puts them, and rays back.
pub(crate) fn is_usable(to_world: &DAffine3) -> bool {
    // In the precision the card works with.
    let volume = to_world.matrix3.as_mat3().determinant();
    let back = to_world.matrix3.inverse();
    volume.is_normal() && all_fit(to_world.to_cols_array()) && all_fit(back.to_cols_array())
}

#[cfg(test)]
mod tests {
    use glam::{DVec3, dvec3};

    use super::*;

    #[test]
    fn what_cannot_be_undone_is_not_usable() {
        for size in [
            DVec3::ONE,
            dvec3(-1e-6, 1.0, 1e9),
            // From the size of an atom to the way to Jupiter.
            DVec3::splat(1e-10),
            DVec3::splat(7.8e11),
        ] {
            assert!(is_usable(&DAffine3::from_scale(size)), "{size}");
        }
        for size in [
            dvec3(1.0, 0.0, 1.0),
            // This has a volume, but none that the card can count with.
            DVec3::splat(1e-13),
            // The volume is fine, but the way back is too long.
            dvec3(1e-13, 1e12, 1.0),
            DVec3::splat(1e13),
            DVec3::NAN,
        ] {
            assert!(!is_usable(&DAffine3::from_scale(size)), "{size}");
        }
        for place in [1e13, f64::INFINITY, f64::NAN] {
            let away = DAffine3::from_translation(dvec3(0.0, place, 0.0));
            assert!(!is_usable(&away), "{place}");
        }
    }
}
