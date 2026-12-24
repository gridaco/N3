//! From the file's units and axes to meters with Y up.

use glam::{DAffine3, DMat3, DVec3};

/// Takes the file's world to ours.
pub fn to_meters_y_up(meters_per_unit: f64, up_axis: &str) -> DAffine3 {
    let turn = match up_axis {
        // A quarter turn that brings Z up. Written out, so that it is exact.
        "Z" => DMat3::from_cols(DVec3::X, DVec3::NEG_Z, DVec3::Y),
        _ => DMat3::IDENTITY,
    };
    DAffine3::from_mat3(turn * meters_per_unit)
}

const NOT_NUMBERS: &str = "Its transform holds something that is not a number.";
/// What may be left in the last column of a matrix. Programs invert matrices, for example to
/// aim a camera, and that leaves a few times 1e-16. A real perspective this weak would change
/// something a thousand units long by a millionth, which is all that single precision holds.
const ROUNDING: f64 = 1e-9;

/// Reads a matrix the way USD writes it: row by row, for row vectors.
pub fn affine(rows: &[f64; 16]) -> Result<DAffine3, &'static str> {
    // One of them is enough to spoil the last column too, so this has to come first.
    if rows.iter().any(|number| !number.is_finite()) {
        return Err(NOT_NUMBERS);
    }
    let [x, y, z, origin] = [0, 4, 8, 12].map(|start| DVec3::from_slice(&rows[start..]));
    let (last, scale) = (DVec3::new(rows[3], rows[7], rows[11]), rows[15]);
    // How large it makes things.
    let size = x.abs().max(y.abs()).max(z.abs()).max_element();
    if last.abs().max_element() > ROUNDING * size || (scale - 1.0).abs() > ROUNDING {
        return Err("Its transform adds a perspective.");
    }
    // The last number divides all the others, so this moves nothing.
    let [x, y, z, origin] = [x, y, z, origin].map(|row| row / scale);
    usable(DAffine3::from_cols(x, y, z, origin))
}

/// The other way around.
pub fn rows(transform: DAffine3) -> [f64; 16] {
    let [x, y, z, origin] = transform.to_cols_array_2d();
    let row = |[x, y, z]: [f64; 3], last| [x, y, z, last];
    let rows = [row(x, 0.0), row(y, 0.0), row(z, 0.0), row(origin, 1.0)];
    bytemuck::cast(rows)
}

/// Refuses transforms that something can be seen with, but not shown by us.
pub fn usable(transform: DAffine3) -> Result<DAffine3, &'static str> {
    let DMat3 {
        x_axis: x,
        y_axis: y,
        z_axis: z,
    } = transform.matrix3;
    if !transform.is_finite() {
        Err(NOT_NUMBERS)
    } else if shrinks_to_a_point(&transform) {
        Ok(transform)
    } else if x.cross(y).dot(z).abs() <= 1e-12 * x.length() * y.length() * z.length() {
        // Where a stretch by zero is turned afterwards, rounding leaves about 1e-16.
        Err("Its transform squashes it flat.")
    } else {
        Ok(transform)
    }
}

/// A size of zero is a common way to hide something. There is nothing to see, so nothing
/// is missing.
pub fn shrinks_to_a_point(transform: &DAffine3) -> bool {
    transform.matrix3 == DMat3::ZERO
}

/// What a transform does to the axes of a thing that cannot itself be stretched.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Frame {
    /// Turns and moves, and nothing else.
    pub to_world: DAffine3,
    /// How much longer each axis gets. X is negative when the transform is a mirror.
    pub stretch: DVec3,
    /// The axes are not at right angles, which the rest cannot express.
    pub skewed: bool,
}

impl Frame {
    /// Keeps the direction of Z, then as much as possible of Y.
    pub fn new(to_world: DAffine3) -> Self {
        let DMat3 {
            x_axis,
            y_axis,
            z_axis,
        } = to_world.matrix3;
        let z = z_axis.normalize();
        let y = y_axis.reject_from_normalized(z).normalize();
        let x = y.cross(z);
        let angles = [
            x_axis.normalize().dot(y_axis.normalize()),
            y_axis.normalize().dot(z),
            z.dot(x_axis.normalize()),
        ];
        Self {
            to_world: DAffine3::from_mat3_translation(
                DMat3::from_cols(x, y, z),
                to_world.translation,
            ),
            stretch: DVec3::new(x_axis.dot(x), y_axis.dot(y), z_axis.length()),
            skewed: angles.iter().any(|cosine| cosine.abs() > RIGHT_ANGLE),
        }
    }
}

/// Files round their matrices, so right angles are a little off. This is less than a
/// thousandth of a degree, which nobody sees.
pub const RIGHT_ANGLE: f64 = 1e-5;

#[cfg(test)]
mod tests {
    use glam::{DQuat, dvec3};

    use super::*;

    #[test]
    fn z_up_centimeters_become_y_up_meters() {
        let convert = to_meters_y_up(0.01, "Z");
        assert!(
            convert
                .transform_point3(dvec3(100.0, 200.0, 300.0))
                .abs_diff_eq(dvec3(1.0, 3.0, -2.0), 1e-15)
        );
        assert_eq!(to_meters_y_up(1.0, "Y"), DAffine3::IDENTITY);
    }

    #[test]
    fn matrices_are_read_row_by_row() {
        let rows = [
            0.0, 2.0, 0.0, 0.0, -2.0, 0.0, 0.0, 0.0, 0.0, 0.0, 2.0, 0.0, 5.0, 6.0, 7.0, 1.0,
        ];
        let matrix = affine(&rows).unwrap();
        // X goes to Y, twice as long, and then everything moves.
        assert_eq!(matrix.transform_point3(DVec3::X), dvec3(5.0, 8.0, 7.0));

        let refused = |place: usize, value| {
            let mut broken = rows;
            broken[place] = value;
            affine(&broken).unwrap_err()
        };
        assert_eq!(refused(3, 0.1), "Its transform adds a perspective.");
        assert_eq!(refused(0, f64::NAN), NOT_NUMBERS);
        assert_eq!(refused(3, f64::NAN), NOT_NUMBERS);
    }

    /// This is what OpenUSD itself gives for a camera that looks at something.
    #[test]
    fn rounding_is_no_perspective() {
        let last = 0.9999999999999998;
        let mut rows = [
            0.8, 0.0, -0.6, 0.0, -0.24, 0.915, -0.322, 0.0, 0.549, 0.402, 0.732, -0.0, 13.7, 10.07,
            18.3, last,
        ];
        let read = affine(&rows).unwrap();
        assert_eq!(read.translation, dvec3(13.7, 10.07, 18.3) / last);
        assert_eq!(read.matrix3.x_axis, dvec3(0.8, 0.0, -0.6) / last);

        rows[7] = 1e-10;
        assert!(affine(&rows).is_ok());
        for (place, value) in [(7, 1e-6), (11, -1e-6), (15, 0.999), (15, 0.0), (15, -1.0)] {
            let mut rows = rows;
            rows[place] = value;
            assert!(affine(&rows).is_err(), "{value}");
        }
        // The same small number counts for more when everything else is small, too.
        let mut tiny = rows.map(|number| number * 1e-3);
        (tiny[7], tiny[15]) = (1e-10, 1.0);
        assert!(affine(&tiny).is_err());
    }

    #[test]
    fn flat_transforms_are_refused_and_small_ones_are_not() {
        let turn = DAffine3::from_axis_angle(dvec3(1.0, 2.0, 3.0).normalize(), 1.0);
        let flat = turn * DAffine3::from_scale(dvec3(5.0, 1.0, 0.0)) * turn;
        assert_eq!(usable(flat), Err("Its transform squashes it flat."));
        assert!(
            usable(DAffine3::from_scale(DVec3::ZERO)).is_ok_and(|point| shrinks_to_a_point(&point))
        );
        let small = turn * DAffine3::from_scale(DVec3::splat(1e-9)) * turn;
        assert_eq!(usable(small), Ok(small));
    }

    #[test]
    fn a_frame_takes_a_transform_apart() {
        let turn = DQuat::from_rotation_y(0.4) * DQuat::from_rotation_x(1.1);
        let place = dvec3(1.0, 2.0, 3.0);
        let frame = Frame::new(DAffine3::from_scale_rotation_translation(
            dvec3(2.0, 3.0, 4.0),
            turn,
            place,
        ));
        assert!(
            frame
                .to_world
                .abs_diff_eq(DAffine3::from_rotation_translation(turn, place), 1e-12)
        );
        assert!(frame.stretch.abs_diff_eq(dvec3(2.0, 3.0, 4.0), 1e-12));
        assert!(!frame.skewed);
    }

    #[test]
    fn a_mirror_shows_in_x_and_the_frame_stays_right_handed() {
        for mirror in [
            dvec3(-2.0, 3.0, 4.0),
            dvec3(2.0, -3.0, 4.0),
            dvec3(2.0, 3.0, -4.0),
        ] {
            let whole = DAffine3::from_scale(mirror);
            let frame = Frame::new(whole);
            assert!(frame.to_world.matrix3.determinant() > 0.0);
            assert!(frame.stretch.abs_diff_eq(dvec3(-2.0, 3.0, 4.0), 1e-12));
            let rebuilt = frame.to_world * DAffine3::from_scale(frame.stretch);
            assert!(rebuilt.abs_diff_eq(whole, 1e-12));
        }
    }

    #[test]
    fn skew_is_noticed() {
        let skew = DAffine3::from_mat3(DMat3::from_cols(DVec3::X, dvec3(0.5, 1.0, 0.0), DVec3::Z));
        assert!(Frame::new(skew).skewed);
    }
}
