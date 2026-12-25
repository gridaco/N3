//! A surface that shines by itself and does not care about light from elsewhere.

use n3_render::Setting::*;

use super::Surface;
use crate::material::wiring::Numbers;

pub fn read(surface: &mut Surface) {
    surface.is_unlit = true;
    let nothing = Numbers::one(0.0);
    surface.set(BaseWeight, nothing);
    surface.set(SpecularWeight, nothing);
    surface.copy_all(&[
        (EmissionLuminance, "emission"),
        (EmissionColor, "emission_color"),
        (GeometryOpacity, "opacity"),
    ]);
    if !surface.call.numbers("transmission").is(0.0) {
        surface.misses("The light that its unlit surface lets through is left out.");
    }
}
