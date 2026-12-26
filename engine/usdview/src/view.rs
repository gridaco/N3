//! What the host looks through, in the renderer's terms.

use glam::{DAffine3, DMat3, DMat4, dvec2};
use n3_render::{Camera, Lens, Projection};

use crate::bridge::ffi::View;

impl View {
    /// `known` is the same camera as the scene has it. Only that says how much it blurs what is
    /// near and far.
    ///
    /// `None` when there is nothing to see through it.
    pub fn through(&self, known: Option<&n3_hydra::Camera>) -> Option<Camera> {
        let to_picture = matrix(&self.to_picture);
        let to_world = DAffine3::from_mat4(matrix(&self.to_camera).inverse());
        // A camera can be scaled and mirrored. Ours only turn and move, so that goes to the window.
        let axes = to_world.matrix3;
        let mirrored = axes.determinant().signum();
        let sizes = [axes.x_axis, axes.y_axis, axes.z_axis].map(|axis| axis.length());
        let turn = DMat3::from_cols(
            axes.x_axis / sizes[0] * mirrored,
            axes.y_axis / sizes[1],
            axes.z_axis / sizes[2],
        );
        let (across, ahead) = (dvec2(sizes[0] * mirrored, sizes[1]), sizes[2]);

        let (z, w) = (to_picture.z_axis, to_picture.w_axis);
        let scale = dvec2(to_picture.x_axis.x, to_picture.y_axis.y);
        let is_perspective = w.w == 0.0;
        let (projection, [low, high], [near, far]) = if is_perspective {
            let middle = z.truncate().truncate();
            (
                Projection::Perspective,
                [-1.0, 1.0].map(|side| (side + middle) / scale * across / ahead),
                [-1.0, 1.0].map(|end| w.z / (z.z + end) * ahead),
            )
        } else {
            let middle = w.truncate().truncate();
            (
                Projection::Parallel,
                [-1.0, 1.0].map(|side| (side - middle) / scale * across),
                [-1.0, 1.0].map(|end| (w.z - end) / z.z * ahead),
            )
        };
        let camera = Camera {
            to_world: DAffine3::from_mat3_translation(turn, to_world.translation),
            projection,
            window_low: low.as_vec2(),
            window_high: high.as_vec2(),
            near: near as f32,
            far: far as f32,
            lens: known.and_then(|camera| camera.lens).map(|lens| Lens {
                radius: lens.radius,
                focus: lens.focus,
            }),
        };
        let is_usable = camera.to_world.is_finite()
            && (camera.window_low.is_finite() && camera.window_high.is_finite())
            && camera.window_low.cmpne(camera.window_high).all()
            && (camera.near.is_finite() && camera.far.is_finite());
        is_usable.then_some(camera)
    }

    /// Turns how far ahead something is into the host's kind of depth, which is 0 at the camera's
    /// near end and 1 at its far end: the numbers in `(x * ahead + y) / (z * ahead + w)`.
    pub fn depth(&self) -> [f32; 4] {
        let to_picture = matrix(&self.to_picture);
        // A scaled camera measures with another length.
        let to_world = DAffine3::from_mat4(matrix(&self.to_camera).inverse());
        let size = to_world.matrix3.z_axis.length();
        let (z, w) = (to_picture.z_axis, to_picture.w_axis);
        let numbers = [
            -(z.z + z.w) / size / 2.0,
            (w.z + w.w) / 2.0,
            -z.w / size,
            w.w,
        ];
        numbers.map(|number| number as f32)
    }
}

/// The rows of a matrix for vectors on its left are the columns of one for vectors on its right.
fn matrix(rows: &[f64; 16]) -> DMat4 {
    DMat4::from_cols_array(rows)
}

#[cfg(test)]
mod tests;
