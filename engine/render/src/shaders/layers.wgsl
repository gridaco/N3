// What light does on every other surface: Adobe's OpenPBR code, which is in front of this.
// `matte.wgsl` has the same functions.

struct Scattering {
    // Light that the surface gives off by itself.
    glow: vec3f,
    prepared: OpenPBR_PreparedBsdf,
}

// Prepares the questions below, for one place and one direction of view.
fn scattering_at(surface: Surface, look: Look, view: vec3f, carries: vec3f) -> Scattering {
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
    let normal = side * towards_view(look.normal, view);
    let coat_normal = side * towards_view(look.coat_normal, view);
    let inputs = openpbr_inputs(settings, axes_around(normal, look.tangent), axes_around(coat_normal, look.tangent));
    let prepared = openpbr_prepare(inputs, carries, OpenPBR_BaseRgbWavelengths_nm, OpenPBR_VacuumIor, view);
    return Scattering(prepared.emission, prepared);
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

// Smooth normals and normal maps can lean so far that the viewer would be behind the
// surface. The normal then turns back until it is in view again.
const LEAST_IN_VIEW = 1e-3;

fn towards_view(normal: vec3f, view: vec3f) -> vec3f {
    let in_view = dot(normal, view);
    if in_view >= LEAST_IN_VIEW {
        return normal;
    }
    return normalize(normal + (LEAST_IN_VIEW - in_view) * view);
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
    let share = openpbr_eval(scattering.prepared, direction);
    return share.diffuse + share.specular;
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
    return Scattered(normalize(direction), share.diffuse + share.specular, density);
}
