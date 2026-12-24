// What light does on every other surface: Adobe's OpenPBR code, which is in front of this.
// `matte.wgsl` has the same functions.

struct Scattering {
    // Light that the surface gives off by itself.
    glow: vec3f,
    prepared: OpenPBR_PreparedBsdf,
    // The normals of the triangle and of the matte part, on the side of the viewer.
    facing: vec3f,
    matte_normal: vec3f,
}

// Prepares the questions below, for one place and one direction of view.
fn scattering_at(surface: Surface, look: Look, matte_normal: vec3f, view: vec3f, carries: vec3f) -> Scattering {
    var settings = look.settings;
    // Light does not travel under the skin yet. It comes out where it went in, as if the skin
    // was the base. Metal has no skin, and Adobe's code knows how light gets through a leaf.
    if settings.geometry_thin_walled != 1.0 {
        let skin = saturate(settings.subsurface_weight) * (1.0 - saturate(settings.base_metalness));
        let base = saturate(settings.base_weight) * saturate(settings.base_color);
        settings.base_color = mix(base, settings.subsurface_color, skin);
        settings.base_weight = 1.0;
        settings.subsurface_weight = 0.0;
    }
    // Glass has an inside, and the normal tells where that is. Everything else looks from
    // behind as it does from the front.
    let side = select(1.0, surface.side, has_inside(settings));
    let normal = side * look.normal;
    let coat_normal = side * look.coat_normal;
    let inputs = openpbr_inputs(settings, axes_around(normal, look.tangent), axes_around(coat_normal, look.tangent));
    var prepared = openpbr_prepare(inputs, carries, OpenPBR_BaseRgbWavelengths_nm, OpenPBR_VacuumIor, view);
    // Adobe's code has one normal for the whole base. The matte part, and that of a leaf on its
    // other side, keep the one that was not lifted.
    let base = &prepared.fuzz_lobe.coating_lobe.base_lobe;
    (*base).diffuse_lobe.normal_ff = matte_normal;
    (*base).thin_wall_diffuse_trans_lobe.flipped_lobe.normal_ff = -matte_normal;
    return Scattering(prepared.emission, prepared, surface.facing, matte_normal);
}

// Whether light can be in there.
fn has_inside(settings: OpenPbr) -> bool {
    return EnableTranslucency && settings.transmission_weight > 0.0 && settings.geometry_thin_walled != 1.0;
}

// What is left of light that has come this far through the inside of something.
fn left_after(surface: Surface, look: Look, scattering: Scattering, distance: f32) -> vec3f {
    if surface.side > 0.0 || !has_inside(look.settings) {
        return vec3f(1.0);
    }
    // Light that would go another way in there goes on straight.
    let inside = scattering.prepared.volume;
    return exp(-distance * inside.extinction_coefficient * (1.0 - inside.albedo));
}

fn axes_around(normal: vec3f, tangent: vec3f) -> OpenPBR_Basis {
    let across = cross(normal, tangent);
    if dot(across, across) < 1e-12 {
        let basis = basis_around(normal);
        return OpenPBR_Basis(basis[0], basis[1], normal);
    }
    let b = normalize(across);
    return OpenPBR_Basis(cross(b, normal), b, normal);
}

// Which part of the light from a direction goes on to the viewer. The cosine is in it.
fn share_from(scattering: Scattering, direction: vec3f) -> vec3f {
    return sum_of(openpbr_eval(scattering.prepared, direction), scattering, direction);
}

// For the matte part, its own normal and the triangle have to agree on which side a direction
// is. `can_go` sees to it for everything else.
fn sum_of(share: OpenPBR_DiffuseSpecular, scattering: Scattering, direction: vec3f) -> vec3f {
    let agree = dot(direction, scattering.matte_normal) * dot(direction, scattering.facing) > 0.0;
    return share.specular + select(vec3f(0.0), share.diffuse, agree);
}

// How likely `scatter` chooses a direction.
fn scatter_density(scattering: Scattering, direction: vec3f) -> f32 {
    return openpbr_pdf(scattering.prepared, direction);
}

// A direction for a path to go on, by chance.
fn scatter(scattering: Scattering, u: vec3f) -> Scattered {
    var direction: vec3f;
    var share: OpenPBR_DiffuseSpecular;
    var density: f32;
    var lobe: u32;
    openpbr_sample(scattering.prepared, u, &direction, &share, &density, &lobe);
    if density <= 0.0 {
        return Scattered(vec3f(0.0), vec3f(0.0), 0.0);
    }
    return Scattered(normalize(direction), sum_of(share, scattering, direction), density);
}
