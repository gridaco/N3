/// One of the pictures of the same view that tell noise from detail.
///
/// The caller paints each one that is asked for. Every pixel has to be painted.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Layer {
    /// Linear light, as bright as it comes. This is the noisy one. Alpha comes out as it
    /// went in.
    Color,
    /// How much the surface sends on evenly in all directions, or nearly so, from 0 to 1.
    /// Lamps and skies have their own color, cut at 1.
    /// For [optical guides](crate::Optics) use alpha 1, or negate it if a
    /// reflection took the place of a refraction for this sample. Where a
    /// reflection is known without sampling, add its strongest channel in
    /// linear light to the magnitude of alpha. This protects highlights.
    SurfaceColor,
    /// How much the surface sends on like a mirror or a window, from 0 to 1.
    /// For [`crate::Optics::Lens`], alpha is the depth of the first surface divided by
    /// the sum of that depth and the distance traveled beyond it. Use 1 for detail
    /// at the front surface, 0 for the sky seen through a window.
    MirrorColor,
    /// Where the surface faces in the world, from -1 to 1. Shorter than one where a pixel
    /// shows several surfaces, and zero for lamps and skies.
    Normal,
    /// From 0, a mirror, to 1, matte. It is the square root of GGX's alpha.
    Roughness,
    /// Meters straight ahead of the camera. A very large number for the sky.
    Depth,
    /// From a place in the picture now to where the same thing was in the picture before, in
    /// pixels to the right and down. The camera's own shaking within a pixel does not count.
    Motion,
}
