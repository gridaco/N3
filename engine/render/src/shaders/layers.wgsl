// What light does on every other surface: Adobe's OpenPBR code, which is in front of this.
// `matte.wgsl` has the same functions.

struct Scattering {
    // Light that the surface gives off by itself.
    glow: vec3f,
    prepared: OpenPBR_PreparedBsdf,
    // The normals of the triangle and of the matte part, on the side of the viewer.
    facing: vec3f,
    matte_normal: vec3f,
    // The color of that part of the matte layer which is really skin. Light goes into it instead.
    skin: vec3f,
    // How much of the light does that, and how likely `scatter` chooses it.
    below: vec3f,
    chance_below: f32,
}

// Prepares the questions below, for one place and one direction of view.
fn scattering_at(surface: Surface, look: Look, matte_normal: vec3f, view: vec3f, carries: vec3f) -> Scattering {
    var settings = look.settings;
    // As if the skin was the base, and light came out of it where it went in. Metal has no skin, and
    // Adobe's code knows how light gets through a leaf.
    var skin = 0.0;
    if settings.geometry_thin_walled != 1.0 {
        skin = saturate(settings.subsurface_weight) * (1.0 - saturate(settings.base_metalness));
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
    var scattering = Scattering(prepared.emission, prepared, surface.facing, matte_normal, vec3f(0.0), vec3f(0.0), 0.0);
    if HAS_SKIN && skin > 0.0 && surface.side > 0.0 && is_deep(surface, look.settings) {
        open_skin(&scattering, look.settings, skin, view, carries);
    }
    return scattering;
}

// Takes the skin out of the matte layer again. What the shine, the coat and the fuzz let through on
// the side of the viewer goes in there.
fn open_skin(scattering: ptr<function, Scattering>, settings: OpenPbr, skin: f32, view: vec3f, carries: vec3f) {
    let fuzz = &(*scattering).prepared.fuzz_lobe;
    let coat = &(*fuzz).coating_lobe;
    let base = &(*coat).base_lobe;
    // Neither metal nor glass.
    let matte = (1.0 - saturate(settings.base_metalness)) * (1.0 - saturate(settings.transmission_weight));
    let color = saturate(settings.subsurface_color);
    (*base).diffuse_lobe.diffuse_albedo = matte * (1.0 - skin) * saturate(settings.base_weight) * saturate(settings.base_color);
    (*base).lobe_weights[OpenPBR_DiffuseLobeIndex] = openpbr_estimate_lobe_contribution_1((*base).diffuse_lobe, view, carries);
    (*scattering).skin = matte * skin * color;

    var below = vec3f(matte * skin * passed_by_shine((*base).diffuse_lobe, view));
    var others = openpbr_estimate_lobe_contribution_7(*base, view, carries);
    if EnableSheenAndCoat {
        below *= (1.0 - (*fuzz).view_reflected) * (*coat).in_base_layer_scale;
        others = openpbr_estimate_lobe_contribution_8(*coat, view, carries);
        others = mix(others, openpbr_max3_(carries * (*fuzz).tint), (*fuzz).view_reflected);
    }
    // About so much comes out again. If the skin is thin, that can be more than its color says, even
    // where it is black.
    let goes_in = openpbr_max3_(carries * below * max(color, vec3f(0.05)));
    (*scattering).below = below;
    (*scattering).chance_below = select(0.0, goes_in / (goes_in + others), goes_in > 0.0);
}

// Whether light can be in there.
fn has_inside(settings: OpenPbr) -> bool {
    return EnableTranslucency && settings.transmission_weight > 0.0 && settings.geometry_thin_walled != 1.0;
}

// Whether light from behind can come through.
fn is_open(look: Look) -> bool {
    let is_thin = EnableThinWall && look.settings.geometry_thin_walled == 1.0;
    return is_thin || (EnableTranslucency && look.settings.transmission_weight > 0.0);
}

// What light is in below the surface.
fn inside_of(look: Look, scattering: Scattering) -> Inside {
    if !has_inside(look.settings) {
        return Inside();
    }
    let volume = scattering.prepared.volume;
    let turning = volume.albedo * volume.extinction_coefficient;
    // Cards round so much that white fog would lose a little, and on the way to the sun this would add
    // up to everything. So it is nothing if it is as little as that on the way that has the color.
    let lost = (volume.extinction_coefficient - turning) * look.settings.transmission_depth;
    let extinction = select(volume.extinction_coefficient, turning, lost < vec3f(1e-5));
    return Inside(extinction, volume.anisotropy, turning);
}

// How the surface looks without any light. Every layer counts as much as the viewer sees of
// it, as far as Adobe's code has worked that out already.
fn traits_of(scattering: Scattering, viewer: vec3f) -> Traits {
    let fuzz = scattering.prepared.fuzz_lobe;
    let coat = fuzz.coating_lobe;
    let base = coat.base_lobe;
    var traits: Traits;
    // What the layers above let through.
    var left = vec3f(1.0);
    if EnableSheenAndCoat {
        add_layer(&traits, fuzz.view_reflected * fuzz.tint, 1.0, fuzz.basis.n);
        left *= 1.0 - fuzz.view_reflected;
        if !coat.inside {
            let alpha = openpbr_get_isotropic_alpha(coat.coat_reflection_lobe.microfacet_distr);
            add_layer(&traits, left * coat.in_reflected, alpha, coat.normal_ff);
            left *= coat.in_base_layer_scale;
        }
        // Light goes through the coat a second time.
        left *= openpbr_coat_passage_color_multiplier(coat, abs(dot(viewer, coat.normal_ff)));
    }

    // Microfacets send some light on only after more than one bounce. It has a layer of its
    // own in Adobe's code, but these colors have it already.
    let glossy = base.specular_lobe;
    let cosine = dot(viewer, glossy.normal_ff);
    let colors = openpbr_all_coefficients(glossy.refl_trans_coeff, cosine);
    let alpha = openpbr_get_isotropic_alpha(glossy.microfacet_distr);
    var sharp = colors.reflection_coefficient + colors.transmission_coefficient;
    if EnableMetallic {
        // Only metal keeps something with every bounce.
        let metal = glossy.refl_trans_coeff;
        let once = metal.metal_amount
            * openpbr_metal_schlick_with_f82_tint(metal.f0_for_metal, metal.f82_tint_for_metal, cosine);
        let later = base.metal_mms_lobe;
        sharp += later.energy_complement_idotn * (later.scale - once);
    }
    var even = color_of_matte(base.diffuse_lobe, viewer)
        + scattering.skin * passed_by_shine(base.diffuse_lobe, viewer);
    if EnableThinWall {
        even += color_of_matte(base.thin_wall_diffuse_trans_lobe.flipped_lobe, viewer);
        // The lobes of a pane count for more, because each gives back what gets lost between bumps.
        let through = base.thin_wall_specular_trans_lobe.flipped_lobe;
        let alpha_through = openpbr_get_isotropic_alpha(through.microfacet_distr);
        sharp += through.refl_trans_coeff.color * (1.0 - openpbr_look_up_ideal_metal_energy_complement(alpha_through, cosine));
        sharp -= glossy.refl_trans_coeff.thin_wall_constant_reflection_albedo * openpbr_look_up_ideal_metal_energy_complement(alpha, cosine);
    }
    add_layer(&traits, left * sharp, alpha, glossy.normal_ff);
    add_layer(&traits, left * even, 1.0, scattering.matte_normal);
    return mean_of_layers(traits, glossy.normal_ff);
}

fn color_of_matte(matte: OpenPBR_EnergyConservingRoughDiffuseLobe, viewer: vec3f) -> vec3f {
    return matte.diffuse_albedo * passed_by_shine(matte, viewer);
}

// The matte part is below microfacets, which leave the less for it the flatter somebody looks at
// them.
fn passed_by_shine(matte: OpenPBR_EnergyConservingRoughDiffuseLobe, viewer: vec3f) -> f32 {
    let cosine = abs(dot(viewer, matte.normal_ff));
    return openpbr_look_up_opaque_dielectric_energy_complement(
        matte.specular_eta_t_over_eta_i, matte.specular_alpha, cosine);
}

// Which part of the light from a direction goes on to the viewer. The cosine is in it.
fn share_from(scattering: Scattering, direction: vec3f) -> vec3f {
    return sum_of(openpbr_eval(scattering.prepared, direction), scattering, direction);
}

// The same, and which rays would have found this light. If more than one kind could have, one of
// them is chosen by chance, about as often as `scatter` takes it for this direction.
fn share_and_rays_from(scattering: Scattering, direction: vec3f, u: f32, rays: ptr<function, u32>) -> vec3f {
    let share = openpbr_eval(scattering.prepared, direction);
    let all = sum_of(share, scattering, direction);
    var clear = share.specular;
    let fuzz = scattering.prepared.fuzz_lobe;
    if EnableSheenAndCoat && fuzz.presence > 0.0 {
        // It is in there as well, but as matte as felt.
        let towards = openpbr_world_to_local(fuzz.basis, direction);
        clear -= openpbr_disney_sheen_f(fuzz, fuzz.view_dir_local, towards);
    }
    *rays = RAYS_FROM_MATTE;
    if u * dot(all, vec3f(1.0)) < dot(clear, vec3f(1.0)) {
        *rays = select(RAYS_GLASS, RAYS_MIRROR, dot(direction, scattering.facing) > 0.0);
    }
    return all;
}

// For the matte part, its own normal and the triangle have to agree on which side a direction
// is. `can_go` sees to it for everything else.
fn sum_of(share: OpenPBR_DiffuseSpecular, scattering: Scattering, direction: vec3f) -> vec3f {
    let agree = dot(direction, scattering.matte_normal) * dot(direction, scattering.facing) > 0.0;
    return share.specular + select(vec3f(0.0), share.diffuse, agree);
}

// How likely `scatter` chooses a direction.
fn scatter_density(scattering: Scattering, direction: vec3f) -> f32 {
    return (1.0 - chance_below(scattering)) * openpbr_pdf(scattering.prepared, direction);
}

// How likely the path goes below the skin instead.
fn chance_below(scattering: Scattering) -> f32 {
    if HAS_SKIN {
        return scattering.chance_below;
    }
    return 0.0;
}

// A direction below the skin, by chance. Light bends there as if it went into rough glass, so it goes
// in more upright than from something matte, and gets deeper.
fn into_skin(scattering: Scattering, u: vec2f) -> vec3f {
    let matte = scattering.prepared.fuzz_lobe.coating_lobe.base_lobe.diffuse_lobe;
    let axes = basis_around(matte.normal_ff);
    let viewer = scattering.prepared.view_direction * axes;
    if viewer.z > 0.0 {
        let facet = openpbr_sample_aniso_ggx_smith_vndf(vec2f(matte.specular_alpha), viewer, u);
        let bend = 1.0 / max(matte.specular_eta_t_over_eta_i, 1.0);
        let inwards = axes * refract(-viewer, facet, bend);
        if dot(inwards, scattering.facing) < 0.0 {
            return normalize(inwards);
        }
    }
    // The normal is only painted on, and light would not get in.
    return on_matte_hemisphere(u, -scattering.facing);
}

// A direction for a path to go on, by chance.
fn scatter(scattering: Scattering, u: vec3f) -> Scattered {
    let chance = chance_below(scattering);
    if u.x < chance {
        let inwards = into_skin(scattering, u.yz);
        return Scattered(inwards, scattering.below / chance, 1.0, RAYS_FROM_MATTE, true);
    }
    let rest = min((u.x - chance) / (1.0 - chance), 0.99999994);
    var direction: vec3f;
    var share: OpenPBR_DiffuseSpecular;
    var density: f32;
    var lobe: u32;
    openpbr_sample(scattering.prepared, vec3f(rest, u.yz), &direction, &share, &density, &lobe);
    if density <= 0.0 {
        return Scattered(vec3f(0.0), vec3f(0.0), 0.0, 0u, false);
    }
    var rays = select(RAYS_MIRROR, RAYS_GLASS, (lobe & OpenPBR_BsdfLobeTypeTransmission) != 0u);
    // Light that comes through a leaf or a lampshade shows nothing of what is behind it.
    if (lobe & OpenPBR_BsdfLobeTypeDiffuse) != 0u {
        rays = RAYS_FROM_MATTE;
    }
    let sum = sum_of(share, scattering, direction) / (1.0 - chance);
    return Scattered(normalize(direction), sum, density * (1.0 - chance), rays, false);
}
