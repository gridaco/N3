// Adobe's OpenPBR BSDF as WGSL. Written by engine/openpbr/make.py; do not edit.
//
// From https://github.com/adobe/openpbr-bsdf, commit 38f6f0dbb012.
// Copyright 2026 Adobe. Licensed under the Apache License, Version 2.0; the license is in
// the file LICENSE beside this one. Changed: preprocessed, translated from GLSL by naga
// 31.0.1, without the functions that the renderer does not call, and with the changes in
// engine/openpbr/make.py.

struct OpenPBR_Basis {
    t: vec3<f32>,
    b: vec3<f32>,
    n: vec3<f32>,
}

struct OpenPBR_ResolvedInputs {
    base_weight: f32,
    base_color: vec3<f32>,
    base_diffuse_roughness: f32,
    base_metalness: f32,
    subsurface_weight: f32,
    subsurface_color: vec3<f32>,
    subsurface_radius: f32,
    subsurface_radius_scale: vec3<f32>,
    subsurface_scatter_anisotropy: f32,
    specular_weight: f32,
    specular_color: vec3<f32>,
    specular_roughness: f32,
    specular_roughness_anisotropy: f32,
    specular_ior: f32,
    specular_anisotropy_rotation_cos_sin: vec2<f32>,
    coat_weight: f32,
    coat_color: vec3<f32>,
    coat_roughness: f32,
    coat_roughness_anisotropy: f32,
    coat_ior: f32,
    coat_darkening: f32,
    coat_anisotropy_rotation_cos_sin: vec2<f32>,
    fuzz_weight: f32,
    fuzz_color: vec3<f32>,
    fuzz_roughness: f32,
    transmission_weight: f32,
    transmission_color: vec3<f32>,
    transmission_depth: f32,
    transmission_scatter: vec3<f32>,
    transmission_scatter_anisotropy: f32,
    transmission_dispersion_scale: f32,
    transmission_dispersion_abbe_number: f32,
    thin_film_weight: f32,
    thin_film_thickness: f32,
    thin_film_ior: f32,
    emission_luminance: f32,
    emission_color: vec3<f32>,
    geometry_opacity: f32,
    geometry_thin_walled: bool,
    geometry_basis: OpenPBR_Basis,
    geometry_coat_basis: OpenPBR_Basis,
}

struct OpenPBR_DiffuseSpecular {
    diffuse: vec3<f32>,
    specular: vec3<f32>,
}

struct OpenPBR_HomogeneousVolume {
    extinction_coefficient: vec3<f32>,
    albedo: vec3<f32>,
    anisotropy: f32,
}

struct OpenPBR_AllCoefficients {
    reflection_coefficient: vec3<f32>,
    transmission_coefficient: vec3<f32>,
}

struct OpenPBR_AllCoefficientsAndProbabilities {
    reflection_coefficient: vec3<f32>,
    transmission_coefficient: vec3<f32>,
    reflection_probability: f32,
    transmission_probability: f32,
}

struct OpenPBR_PolarizedFloat {
    s: f32,
    p: f32,
}

struct OpenPBR_PolarizedComplex {
    s: vec2<f32>,
    p: vec2<f32>,
}

struct OpenPBR_ThinFilmResults {
    reflectance_dielectric: vec3<f32>,
    reflectance_metal: vec3<f32>,
}

struct OpenPBR_ComprehensiveReflectionTransmissionCoefficient {
    eta_t_over_eta_i_for_transparent_part: vec3<f32>,
    eta_t_over_eta_i_for_opaque_part: vec3<f32>,
    scale_for_reflection_for_transparent_part: vec3<f32>,
    scale_for_reflection_for_opaque_part: vec3<f32>,
    transmission: vec3<f32>,
    f0_for_metal: vec3<f32>,
    f82_tint_for_metal: vec3<f32>,
    metal_amount: f32,
    thin_film_weight: f32,
    thin_film_thickness_nm: f32,
    thin_film_exterior_ior: f32,
    thin_film_ior: f32,
    thin_film_interior_ior: vec3<f32>,
    rgb_wavelengths_nm: vec3<f32>,
    thin_wall_constant_reflection_albedo: vec3<f32>,
}

struct OpenPBR_AnisotropicGGXSmithVNDFMicrofacetDistribution {
    alpha: vec2<f32>,
    basis_ff: OpenPBR_Basis,
    isotropic_alpha: f32,
}

struct OpenPBR_ComprehensiveMicrofacetReflectionTransmissionLobe {
    normal_ff: vec3<f32>,
    microfacet_distr: OpenPBR_AnisotropicGGXSmithVNDFMicrofacetDistribution,
    refl_trans_coeff: OpenPBR_ComprehensiveReflectionTransmissionCoefficient,
    eta_t_over_eta_i: vec3<f32>,
    path_throughput: vec3<f32>,
}

struct OpenPBR_EnergyConservingRoughDiffuseLobe {
    normal_ff: vec3<f32>,
    diffuse_albedo: vec3<f32>,
    diffuse_roughness: f32,
    specular_alpha: f32,
    specular_eta_t_over_eta_i: f32,
    cached_specular_energy_compensation: f32,
}

struct OpenPBR_DielectricMicrofacetMultipleScatteringLobe {
    normal_ff: vec3<f32>,
    alpha: f32,
    eta_t_over_eta_i: f32,
    scale_refl: vec3<f32>,
    scale_trans: vec3<f32>,
    reflection_ratio_ti: f32,
    energy_complement_ti_idotn: f32,
}

struct OpenPBR_MetalMicrofacetMultipleScatteringLobe {
    normal_ff: vec3<f32>,
    alpha: f32,
    scale: vec3<f32>,
    energy_complement_idotn: f32,
}

struct OpenPBR_ThinWallDiffuseTransmissionLobe {
    flipped_lobe: OpenPBR_EnergyConservingRoughDiffuseLobe,
}

struct OpenPBR_ConstantReflectionCoefficient {
    color: vec3<f32>,
}

struct OpenPBR_MinimalMicrofacetReflectionLobe_AnisotropicGGXSmithVNDFMicrofacetDistribution_ConstantReflectionCoefficient {
    normal_ff: vec3<f32>,
    microfacet_distr: OpenPBR_AnisotropicGGXSmithVNDFMicrofacetDistribution,
    refl_trans_coeff: OpenPBR_ConstantReflectionCoefficient,
}

struct OpenPBR_ThinWallSpecularTransmissionLobe {
    flipped_lobe: OpenPBR_MinimalMicrofacetReflectionLobe_AnisotropicGGXSmithVNDFMicrofacetDistribution_ConstantReflectionCoefficient,
}

struct OpenPBR_AggregateLobe {
    specular_lobe: OpenPBR_ComprehensiveMicrofacetReflectionTransmissionLobe,
    dielectric_mms_lobe: OpenPBR_DielectricMicrofacetMultipleScatteringLobe,
    metal_mms_lobe: OpenPBR_MetalMicrofacetMultipleScatteringLobe,
    diffuse_lobe: OpenPBR_EnergyConservingRoughDiffuseLobe,
    thin_wall_specular_trans_lobe: OpenPBR_ThinWallSpecularTransmissionLobe,
    thin_wall_diffuse_trans_lobe: OpenPBR_ThinWallDiffuseTransmissionLobe,
    lobe_weights: array<f32, 6>,
}

struct OpenPBR_IorReflectionCoefficient {
    eta_t_over_eta_i: f32,
}

struct OpenPBR_MinimalMicrofacetReflectionLobe_AnisotropicGGXSmithVNDFMicrofacetDistribution_IorReflectionCoefficient {
    normal_ff: vec3<f32>,
    microfacet_distr: OpenPBR_AnisotropicGGXSmithVNDFMicrofacetDistribution,
    refl_trans_coeff: OpenPBR_IorReflectionCoefficient,
}

struct OpenPBR_CoatingLobe_AggregateLobe {
    base_lobe: OpenPBR_AggregateLobe,
    normal_ff: vec3<f32>,
    tint: vec3<f32>,
    presence: f32,
    inside: bool,
    coat_reflection_lobe: OpenPBR_MinimalMicrofacetReflectionLobe_AnisotropicGGXSmithVNDFMicrofacetDistribution_IorReflectionCoefficient,
    in_reflected: f32,
    in_base_layer_scale: vec3<f32>,
}

struct OpenPBR_FuzzLobe_CoatingLobe_AggregateLobe {
    coating_lobe: OpenPBR_CoatingLobe_AggregateLobe,
    alpha: f32,
    tint: vec3<f32>,
    presence: f32,
    basis: OpenPBR_Basis,
    view_dir_local: vec3<f32>,
    view_reflected: f32,
}

struct OpenPBR_VolumeDerivedProps {
    thin_wall_subsurface_color: vec3<f32>,
    thin_wall_subsurface_anisotropy: f32,
    transmission_tint: vec3<f32>,
}

struct OpenPBR_PreparedBsdf {
    volume: OpenPBR_HomogeneousVolume,
    emission: vec3<f32>,
    fuzz_lobe: OpenPBR_FuzzLobe_CoatingLobe_AggregateLobe,
    view_direction: vec3<f32>,
}

const OpenPBR_FloatMin: f32 = 0.000000000000000000000000000000000000011754944f;
const OpenPBR_LargestFloatBelowOne: f32 = 0.99999994f;
const OpenPBR_Pi: f32 = 3.1415927f;
const OpenPBR_TwoPi: f32 = 6.2831855f;
const OpenPBR_HalfPi: f32 = 1.5707964f;
const OpenPBR_PiOverFour: f32 = 0.7853982f;
const OpenPBR_RcpPi: f32 = 0.31830987f;
const OpenPBR_RcpTwoPi: f32 = 0.15915494f;
const OpenPBR_RcpFourPi: f32 = 0.07957747f;
const OpenPBR_NumRgbChannels: i32 = 3i;
const OpenPBR_VacuumIor: f32 = 1f;
const OpenPBR_BaseRgbWavelengths_nm: vec3<f32> = vec3<f32>(620f, 540f, 450f);
const OpenPBR_BsdfLobeTypeNone: u32 = 0u;
const OpenPBR_BsdfLobeTypeReflection: u32 = 1u;
const OpenPBR_BsdfLobeTypeTransmission: u32 = 2u;
const OpenPBR_BsdfLobeTypeDiffuse: u32 = 4u;
const OpenPBR_BsdfLobeTypeGlossy: u32 = 8u;
const OpenPBR_BsdfLobeTypeSpecular: u32 = 16u;
const OpenPBR_BsdfLobeTypeVolume: u32 = 32u;
const OpenPBR_AmbientVolumeExtinctionCoefficient: f32 = -340282350000000000000000000000000000000f;
const OpenPBR_AmbientVolumeAlbedo: f32 = 0f;
const OpenPBR_AmbientVolumeAnisotropy: f32 = 0f;
const OpenPBR_FraunhoferLine_C_nm: f32 = 656.3f;
const OpenPBR_FraunhoferLine_D_nm: f32 = 589.3f;
const OpenPBR_FraunhoferLine_d_nm: f32 = 587.6f;
const OpenPBR_FraunhoferLine_F_nm: f32 = 486.1f;
const OpenPBR_DispersionWavelengthLong_nm: f32 = 656.3f;
const OpenPBR_DispersionWavelengthMedium_nm: f32 = 587.6f;
const OpenPBR_DispersionWavelengthShort_nm: f32 = 486.1f;
const OpenPBR_MinDenomMag: f32 = 0.000000001f;
const OpenPBR_EnergyTableSizeMinusOne: i32 = 31i;
const OpenPBR_IorMax: f32 = 2.5f;
const OpenPBR_InverseIorMax: f32 = 0.4f;
const OpenPBR_FONConstantA: f32 = 0.2877934f;
const OpenPBR_FONConstantB: f32 = 0.07248825f;
const OpenPBR_MinRoughnessWithVisibleEnergyLoss: f32 = 0.04f;
const OpenPBR_MinAlphaWithVisibleEnergyLoss: f32 = 0.0016f;
const OpenPBR_InvalidLobeIndex: i32 = -1i;
const OpenPBR_SpecularLobeIndex: i32 = 0i;
const OpenPBR_DielectricMMSLobeIndex: i32 = 1i;
const OpenPBR_MetalMMSLobeIndex: i32 = 2i;
const OpenPBR_ThinWallSpecularTransLobeIndex: i32 = 3i;
const OpenPBR_ThinWallDiffuseTransLobeIndex: i32 = 4i;
const OpenPBR_DiffuseLobeIndex: i32 = 5i;
const OpenPBR_NumBaseLobes: i32 = 6i;
const OpenPBR_MinColor: f32 = 0.001f;
const OpenPBR_MinDistance: f32 = 0.000000001f;
const OpenPBR_MaxAbsAnisotropy: f32 = 0.999f;

override EnableSheenAndCoat: bool = true;
override EnableDispersion: bool = true;
override EnableTranslucency: bool = true;
override EnableMetallic: bool = true;
override EnableThinFilm: bool = true;
override EnableThinWall: bool = true;

@group(1) @binding(10)
var openpbr_flat_tables: texture_2d_array<f32>;
@group(1) @binding(11)
var openpbr_ideal_table: texture_3d<f32>;
@group(1) @binding(12)
var openpbr_opaque_table: texture_3d<f32>;
@group(1) @binding(13)
var openpbr_between: sampler;

fn flat_table(id: i32, uv: vec2<f32>) -> vec4<f32> {
    var id_1: i32;
    var uv_1: vec2<f32>;

    id_1 = id;
    uv_1 = uv;
    let _e6 = uv_1;
    let _e7 = id_1;
    let _e11 = vec3<f32>(_e6.x, _e6.y, f32(_e7));
    let _e16 = textureSampleLevel(openpbr_flat_tables, openpbr_between, _e11.xy, i32(_e11.z), 0f);
    return _e16;
}

fn deep_table(id_2: i32, uvw: vec3<f32>) -> vec4<f32> {
    var id_3: i32;
    var uvw_1: vec3<f32>;

    id_3 = id_2;
    uvw_1 = uvw;
    let _e7 = id_3;
    if (_e7 == 0i) {
        let _e10 = uvw_1;
        let _e12 = textureSampleLevel(openpbr_ideal_table, openpbr_between, _e10, 0f);
        return _e12;
    }
    let _e13 = uvw_1;
    let _e15 = textureSampleLevel(openpbr_opaque_table, openpbr_between, _e13, 0f);
    return _e15;
}

fn saturate_(x: f32) -> f32 {
    var local: f32;
    var local_1: f32;

    if (x < 0f) {
        local_1 = 0f;
    } else {
        if (x > 1f) {
            local = 1f;
        } else {
            local = x;
        }
        let _e8 = local;
        local_1 = _e8;
    }
    let _e10 = local_1;
    return _e10;
}

fn saturate_1(v: vec3<f32>) -> vec3<f32> {
    let _e2 = saturate_(v.x);
    let _e4 = saturate_(v.y);
    let _e6 = saturate_(v.z);
    return vec3<f32>(_e2, _e4, _e6);
}

fn openpbr_fast_rcp_sqrt(x_1: f32) -> f32 {
    return (1f / sqrt(x_1));
}

fn openpbr_fast_sqrt(x_2: f32) -> f32 {
    return sqrt(x_2);
}

fn openpbr_fast_normalize(v_1: vec2<f32>) -> vec2<f32> {
    return normalize(v_1);
}

fn openpbr_fast_normalize_1(v_2: vec3<f32>) -> vec3<f32> {
    return normalize(v_2);
}

fn openpbr_square(x_3: f32) -> f32 {
    return (x_3 * x_3);
}

fn openpbr_square_1(v_3: vec3<f32>) -> vec3<f32> {
    return vec3<f32>((v_3.x * v_3.x), (v_3.y * v_3.y), (v_3.z * v_3.z));
}

fn openpbr_fourth_power(x_4: f32) -> f32 {
    var xx: f32;

    xx = (x_4 * x_4);
    let _e3 = xx;
    let _e4 = xx;
    return (_e3 * _e4);
}

fn openpbr_fifth_power(x_5: f32) -> f32 {
    var xx_1: f32;

    xx_1 = (x_5 * x_5);
    let _e3 = xx_1;
    let _e4 = xx_1;
    return ((_e3 * _e4) * x_5);
}

fn openpbr_sixth_power(x_6: f32) -> f32 {
    var xx_2: f32;

    xx_2 = (x_6 * x_6);
    let _e3 = xx_2;
    let _e4 = xx_2;
    let _e6 = xx_2;
    return ((_e3 * _e4) * _e6);
}

fn openpbr_min3_(v_4: vec3<f32>) -> f32 {
    return min(min(v_4.x, v_4.y), v_4.z);
}

fn openpbr_max3_(v_5: vec3<f32>) -> f32 {
    return max(max(v_5.x, v_5.y), v_5.z);
}

fn openpbr_get_cos_theta_local(direction_local: vec3<f32>) -> f32 {
    return direction_local.z;
}

fn openpbr_sign_nonzero(x_7: f32) -> f32 {
    var local_2: f32;

    if (x_7 >= 0f) {
        local_2 = 1f;
    } else {
        local_2 = -1f;
    }
    let _e6 = local_2;
    return _e6;
}

fn openpbr_safe_divide(numerator: f32, denominator: f32, fallback: f32) -> f32 {
    var local_3: f32;

    if (denominator != 0f) {
        local_3 = (numerator / denominator);
    } else {
        local_3 = fallback;
    }
    let _e7 = local_3;
    return _e7;
}

fn openpbr_sum(v_6: vec3<f32>) -> f32 {
    return ((v_6.x + v_6.y) + v_6.z);
}

fn openpbr_safe_pow(a: f32, b: f32) -> f32 {
    var local_4: f32;

    if (a > 0f) {
        local_4 = pow(a, b);
    } else {
        local_4 = 0f;
    }
    let _e7 = local_4;
    return _e7;
}

fn openpbr_safe_pow_1(a_1: vec3<f32>, b_1: vec3<f32>) -> vec3<f32> {
    let _e4 = openpbr_safe_pow(a_1.x, b_1.x);
    let _e7 = openpbr_safe_pow(a_1.y, b_1.y);
    let _e10 = openpbr_safe_pow(a_1.z, b_1.z);
    return vec3<f32>(_e4, _e7, _e10);
}

fn openpbr_are_in_same_hemisphere_local(direction_local_1: vec3<f32>, other_direction_local: vec3<f32>) -> bool {
    return ((direction_local_1.z * other_direction_local.z) > 0f);
}

fn openpbr_fourth_root(x_8: f32) -> f32 {
    return sqrt(sqrt(x_8));
}

fn openpbr_average(v_7: vec3<f32>) -> f32 {
    let _e1 = openpbr_sum(v_7);
    return (_e1 * 0.33333334f);
}

fn openpbr_cube(x_9: f32) -> f32 {
    return ((x_9 * x_9) * x_9);
}

fn openpbr_make_basis(normal: vec3<f32>) -> OpenPBR_Basis {
    var basis: OpenPBR_Basis;
    var local_5: f32;
    var nz_sign: f32;
    var a_2: f32;
    var b_2: f32;

    loop {
        {
        }
        if true {
            break;
        }
    }
    basis.n = normal;
    let _e4 = basis;
    if (_e4.n.z < 0f) {
        local_5 = -1f;
    } else {
        local_5 = 1f;
    }
    let _e12 = local_5;
    nz_sign = _e12;
    let _e15 = nz_sign;
    let _e16 = basis;
    a_2 = (-1f / (_e15 + _e16.n.z));
    let _e22 = basis;
    let _e25 = basis;
    let _e29 = a_2;
    b_2 = ((_e22.n.x * _e25.n.y) * _e29);
    let _e33 = b_2;
    let _e34 = nz_sign;
    let _e35 = basis;
    let _e38 = basis;
    let _e42 = a_2;
    let _e45 = basis;
    basis.t = vec3<f32>(_e33, (_e34 + ((_e35.n.y * _e38.n.y) * _e42)), -(_e45.n.y));
    let _e52 = nz_sign;
    let _e53 = basis;
    let _e57 = basis;
    let _e61 = a_2;
    let _e64 = nz_sign;
    let _e65 = b_2;
    let _e67 = nz_sign;
    let _e69 = basis;
    basis.b = vec3<f32>((1f + (((_e52 * _e53.n.x) * _e57.n.x) * _e61)), (_e64 * _e65), (-(_e67) * _e69.n.x));
    let _e74 = basis;
    return _e74;
}

fn openpbr_invert_basis(basis_1: ptr<function, OpenPBR_Basis>) {
    let _e2 = (*basis_1);
    (*basis_1).t = (_e2.t * -1f);
    let _e7 = (*basis_1);
    (*basis_1).b = (_e7.b * -1f);
    let _e12 = (*basis_1);
    (*basis_1).n = (_e12.n * -1f);
    return;
}

fn openpbr_get_basis_handedness(normal_1: vec3<f32>, tangent: vec3<f32>, bitangent: vec3<f32>) -> f32 {
    var local_6: f32;

    if (dot(cross(tangent, bitangent), normal_1) >= 0f) {
        local_6 = 1f;
    } else {
        local_6 = -1f;
    }
    let _e10 = local_6;
    return _e10;
}

fn openpbr_get_basis_handedness_1(basis_2: OpenPBR_Basis) -> f32 {
    let _e4 = openpbr_get_basis_handedness(basis_2.n, basis_2.t, basis_2.b);
    return _e4;
}

fn openpbr_rotate_basis_around_normal(basis_3: ptr<function, OpenPBR_Basis>, cos_sin: vec2<f32>, handedness: f32) {
    var cos_sin_1: vec2<f32>;
    var handedness_1: f32;
    var rotated_tangent: vec3<f32>;
    var rotated_bitangent: vec3<f32>;

    cos_sin_1 = cos_sin;
    handedness_1 = handedness;
    let _e5 = (*basis_3);
    let _e7 = cos_sin_1;
    let _e10 = handedness_1;
    let _e11 = (*basis_3);
    let _e14 = cos_sin_1;
    rotated_tangent = ((_e5.t * _e7.x) + ((_e10 * _e11.b) * _e14.y));
    let _e19 = (*basis_3);
    let _e21 = cos_sin_1;
    let _e24 = handedness_1;
    let _e25 = (*basis_3);
    let _e28 = cos_sin_1;
    rotated_bitangent = ((_e19.b * _e21.x) - ((_e24 * _e25.t) * _e28.y));
    let _e34 = rotated_tangent;
    (*basis_3).t = _e34;
    let _e36 = rotated_bitangent;
    (*basis_3).b = _e36;
    return;
}

fn openpbr_rotate_basis_around_normal_1(basis_4: ptr<function, OpenPBR_Basis>, cos_sin_2: vec2<f32>) {
    var cos_sin_3: vec2<f32>;

    cos_sin_3 = cos_sin_2;
    let _e3 = cos_sin_3;
    let _e4 = (*basis_4);
    let _e5 = openpbr_get_basis_handedness_1(_e4);
    openpbr_rotate_basis_around_normal(basis_4, _e3, _e5);
    return;
}

fn openpbr_world_to_local(basis_5: OpenPBR_Basis, direction: vec3<f32>) -> vec3<f32> {
    return vec3<f32>(dot(direction, basis_5.t), dot(direction, basis_5.b), dot(direction, basis_5.n));
}

fn openpbr_local_to_world(basis_6: OpenPBR_Basis, direction_1: vec3<f32>) -> vec3<f32> {
    return (((direction_1.x * basis_6.t) + (direction_1.y * basis_6.b)) + (direction_1.z * basis_6.n));
}

fn openpbr_make_default_resolved_inputs() -> OpenPBR_ResolvedInputs {
    var inputs: OpenPBR_ResolvedInputs;

    inputs.base_weight = 1f;
    inputs.base_color = vec3(0.8f);
    inputs.base_diffuse_roughness = 0f;
    inputs.base_metalness = 0f;
    inputs.subsurface_weight = 0f;
    inputs.subsurface_color = vec3(0.8f);
    inputs.subsurface_radius = 1f;
    inputs.subsurface_radius_scale = vec3<f32>(1f, 0.5f, 0.25f);
    inputs.subsurface_scatter_anisotropy = 0f;
    inputs.specular_weight = 1f;
    inputs.specular_color = vec3(1f);
    inputs.specular_roughness = 0.3f;
    inputs.specular_roughness_anisotropy = 0f;
    inputs.specular_ior = 1.5f;
    inputs.specular_anisotropy_rotation_cos_sin = vec2<f32>(1f, 0f);
    inputs.coat_weight = 0f;
    inputs.coat_color = vec3(1f);
    inputs.coat_roughness = 0f;
    inputs.coat_roughness_anisotropy = 0f;
    inputs.coat_ior = 1.6f;
    inputs.coat_darkening = 1f;
    inputs.coat_anisotropy_rotation_cos_sin = vec2<f32>(1f, 0f);
    inputs.fuzz_weight = 0f;
    inputs.fuzz_color = vec3(1f);
    inputs.fuzz_roughness = 0.5f;
    inputs.transmission_weight = 0f;
    inputs.transmission_color = vec3(1f);
    inputs.transmission_depth = 0f;
    inputs.transmission_scatter = vec3(0f);
    inputs.transmission_scatter_anisotropy = 0f;
    inputs.transmission_dispersion_scale = 0f;
    inputs.transmission_dispersion_abbe_number = 20f;
    inputs.thin_film_weight = 0f;
    inputs.thin_film_thickness = 0.5f;
    inputs.thin_film_ior = 1.4f;
    inputs.emission_luminance = 0f;
    inputs.emission_color = vec3(1f);
    inputs.geometry_opacity = 1f;
    inputs.geometry_thin_walled = false;
    inputs.geometry_basis = OpenPBR_Basis(vec3<f32>(1f, 0f, 0f), vec3<f32>(0f, 1f, 0f), vec3<f32>(0f, 0f, 1f));
    let _e109 = inputs;
    inputs.geometry_coat_basis = _e109.geometry_basis;
    let _e111 = inputs;
    return _e111;
}

fn openpbr_make_diffuse_specular(diffuse: vec3<f32>, specular: vec3<f32>) -> OpenPBR_DiffuseSpecular {
    var result: OpenPBR_DiffuseSpecular;

    result.diffuse = diffuse;
    result.specular = specular;
    let _e5 = result;
    return _e5;
}

fn openpbr_make_zero_diffuse_specular() -> OpenPBR_DiffuseSpecular {
    let _e4 = openpbr_make_diffuse_specular(vec3(0f), vec3(0f));
    return _e4;
}

fn openpbr_make_diffuse_specular_from_diffuse(diffuse_1: vec3<f32>) -> OpenPBR_DiffuseSpecular {
    let _e3 = openpbr_make_diffuse_specular(diffuse_1, vec3(0f));
    return _e3;
}

fn openpbr_make_diffuse_specular_from_specular(specular_1: vec3<f32>) -> OpenPBR_DiffuseSpecular {
    let _e3 = openpbr_make_diffuse_specular(vec3(0f), specular_1);
    return _e3;
}

fn openpbr_scale_diffuse_specular(diffuse_specular: OpenPBR_DiffuseSpecular, scale: vec3<f32>) -> OpenPBR_DiffuseSpecular {
    let _e6 = openpbr_make_diffuse_specular((diffuse_specular.diffuse * scale), (diffuse_specular.specular * scale));
    return _e6;
}

fn openpbr_scale_diffuse_specular_1(diffuse_specular_1: OpenPBR_DiffuseSpecular, scale_1: f32) -> OpenPBR_DiffuseSpecular {
    let _e6 = openpbr_make_diffuse_specular((diffuse_specular_1.diffuse * scale_1), (diffuse_specular_1.specular * scale_1));
    return _e6;
}

fn openpbr_add_diffuse_specular(a_3: OpenPBR_DiffuseSpecular, b_3: OpenPBR_DiffuseSpecular) -> OpenPBR_DiffuseSpecular {
    let _e8 = openpbr_make_diffuse_specular((a_3.diffuse + b_3.diffuse), (a_3.specular + b_3.specular));
    return _e8;
}

fn openpbr_swap_reflect_trans_flags(bsdf_lobe_type: u32) -> u32 {
    var bsdf_lobe_type_1: u32;
    var has_r: bool;
    var has_t: bool;

    bsdf_lobe_type_1 = bsdf_lobe_type;
    let _e4 = bsdf_lobe_type_1;
    has_r = bool((_e4 & OpenPBR_BsdfLobeTypeReflection));
    let _e8 = bsdf_lobe_type_1;
    has_t = bool((_e8 & OpenPBR_BsdfLobeTypeTransmission));
    let _e12 = bsdf_lobe_type_1;
    bsdf_lobe_type_1 = (_e12 & 4294967292u);
    let _e15 = has_r;
    if _e15 {
        let _e16 = bsdf_lobe_type_1;
        bsdf_lobe_type_1 = (_e16 | OpenPBR_BsdfLobeTypeTransmission);
    }
    let _e18 = has_t;
    if _e18 {
        let _e19 = bsdf_lobe_type_1;
        bsdf_lobe_type_1 = (_e19 | OpenPBR_BsdfLobeTypeReflection);
    }
    let _e21 = bsdf_lobe_type_1;
    return _e21;
}

fn openpbr_sample_unit_hemisphere_cosine(s: vec2<f32>) -> vec3<f32> {
    var phi: f32;
    var z: f32;
    var r: f32;

    phi = (OpenPBR_TwoPi * s.x);
    z = sqrt(s.y);
    r = sqrt((1f - s.y));
    let _e13 = phi;
    let _e15 = r;
    let _e17 = phi;
    let _e19 = r;
    let _e21 = z;
    return vec3<f32>((cos(_e13) * _e15), (sin(_e17) * _e19), _e21);
}

fn openpbr_make_volume_from_extinction_coefficient_and_albedo_and_anisotropy(extinction_coefficient: vec3<f32>, albedo: vec3<f32>, anisotropy: f32) -> OpenPBR_HomogeneousVolume {
    var extinction_coefficient_1: vec3<f32>;
    var albedo_1: vec3<f32>;
    var anisotropy_1: f32;
    var volume: OpenPBR_HomogeneousVolume;

    extinction_coefficient_1 = extinction_coefficient;
    albedo_1 = albedo;
    anisotropy_1 = anisotropy;
    let _e8 = extinction_coefficient_1;
    volume.extinction_coefficient = _e8;
    let _e10 = albedo_1;
    volume.albedo = _e10;
    let _e12 = anisotropy_1;
    volume.anisotropy = _e12;
    let _e13 = volume;
    return _e13;
}

fn openpbr_make_empty_volume() -> OpenPBR_HomogeneousVolume {
    let _e5 = openpbr_make_volume_from_extinction_coefficient_and_albedo_and_anisotropy(vec3(0f), vec3(0f), 0f);
    return _e5;
}

fn openpbr_make_volume_from_absorption_and_scattering_coefficients_and_anisotropy(absorption_coefficient: vec3<f32>, scattering_coefficient: vec3<f32>, anisotropy_2: f32) -> OpenPBR_HomogeneousVolume {
    var absorption_coefficient_1: vec3<f32>;
    var scattering_coefficient_1: vec3<f32>;
    var anisotropy_3: f32;
    var volume_1: OpenPBR_HomogeneousVolume;
    var color_channel: i32 = 0i;
    var local_7: f32;

    absorption_coefficient_1 = absorption_coefficient;
    scattering_coefficient_1 = scattering_coefficient;
    anisotropy_3 = anisotropy_2;
    let _e8 = absorption_coefficient_1;
    let _e9 = scattering_coefficient_1;
    volume_1.extinction_coefficient = (_e8 + _e9);
    let _e11 = volume_1;
    if all((_e11.extinction_coefficient > vec3(0f))) {
        {
            let _e18 = scattering_coefficient_1;
            let _e19 = volume_1;
            volume_1.albedo = (_e18 / _e19.extinction_coefficient);
        }
    } else {
        {
            loop {
                let _e24 = color_channel;
                if !((_e24 < 3i)) {
                    break;
                }
                {
                    let _e31 = color_channel;
                    let _e34 = color_channel;
                    let _e37 = volume_1.extinction_coefficient[_e34];
                    if (_e37 > 0f) {
                        let _e40 = color_channel;
                        let _e42 = scattering_coefficient_1[_e40];
                        let _e43 = color_channel;
                        let _e46 = volume_1.extinction_coefficient[_e43];
                        local_7 = (_e42 / _e46);
                    } else {
                        local_7 = 0f;
                    }
                    let _e50 = local_7;
                    volume_1.albedo[_e31] = _e50;
                }
                continuing {
                    let _e28 = color_channel;
                    color_channel = (_e28 + 1i);
                }
            }
        }
    }
    let _e52 = anisotropy_3;
    volume_1.anisotropy = _e52;
    let _e53 = volume_1;
    return _e53;
}

fn openpbr_calculate_absorption_coefficient(volume_2: OpenPBR_HomogeneousVolume) -> vec3<f32> {
    return (volume_2.extinction_coefficient * (vec3(1f) - volume_2.albedo));
}

fn openpbr_calculate_scattering_coefficient(volume_3: OpenPBR_HomogeneousVolume) -> vec3<f32> {
    return (volume_3.extinction_coefficient * volume_3.albedo);
}

fn openpbr_add_volumes(volume_A: OpenPBR_HomogeneousVolume, volume_B: OpenPBR_HomogeneousVolume, volume_A_weight: f32, volume_B_weight: f32) -> OpenPBR_HomogeneousVolume {
    var total_absorption_coefficient: vec3<f32>;
    var total_scattering_coefficient: vec3<f32>;
    var average_anisotropy: f32;

    loop {
        {
        }
        if true {
            break;
        }
    }
    loop {
        {
        }
        if true {
            break;
        }
    }
    let _e6 = openpbr_calculate_absorption_coefficient(volume_A);
    let _e8 = openpbr_calculate_absorption_coefficient(volume_B);
    total_absorption_coefficient = ((_e6 * volume_A_weight) + (_e8 * volume_B_weight));
    let _e12 = openpbr_calculate_scattering_coefficient(volume_A);
    let _e14 = openpbr_calculate_scattering_coefficient(volume_B);
    total_scattering_coefficient = ((_e12 * volume_A_weight) + (_e14 * volume_B_weight));
    let _e25 = openpbr_safe_divide(((volume_A.anisotropy * volume_A_weight) + (volume_B.anisotropy * volume_B_weight)), (volume_A_weight + volume_B_weight), 0f);
    average_anisotropy = _e25;
    let _e27 = total_absorption_coefficient;
    let _e28 = total_scattering_coefficient;
    let _e29 = average_anisotropy;
    let _e30 = openpbr_make_volume_from_absorption_and_scattering_coefficients_and_anisotropy(_e27, _e28, _e29);
    return _e30;
}

fn openpbr_abbe_number_V_d(dispersion_param: f32) -> f32 {
    return (20f / dispersion_param);
}

fn openpbr_cauchy_equation_B(n_d: f32, V_d: f32) -> f32 {
    let _e5 = openpbr_square(0.0020571898f);
    let _e7 = openpbr_square(0.0015236934f);
    return ((n_d - 1f) / (V_d * (_e5 - _e7)));
}

fn openpbr_cauchy_equation_A(n_d_1: f32, B: f32) -> f32 {
    let _e3 = openpbr_square(0.0017018381f);
    return (n_d_1 - (B * _e3));
}

fn openpbr_cauchy_equation(A: f32, B_1: f32, lambda_nm: f32) -> f32 {
    var n_lambda: f32;

    let _e5 = openpbr_square((1f / lambda_nm));
    n_lambda = (A + (B_1 * _e5));
    let _e9 = n_lambda;
    return _e9;
}

fn openpbr_dispersion_adjusted_ior(original_ior: f32, dispersion_param_1: f32, wavelength_nm: f32) -> f32 {
    var original_ior_was_less_than_one: bool;
    var local_8: f32;
    var ior_above_one: f32;
    var V_d_1: f32;
    var B_2: f32;
    var A_1: f32;
    var adjusted_ior: f32;
    var local_9: f32;

    loop {
        {
        }
        if true {
            break;
        }
    }
    original_ior_was_less_than_one = (original_ior < 1f);
    let _e7 = original_ior_was_less_than_one;
    if _e7 {
        local_8 = (1f / original_ior);
    } else {
        local_8 = original_ior;
    }
    let _e11 = local_8;
    ior_above_one = _e11;
    let _e13 = openpbr_abbe_number_V_d(dispersion_param_1);
    V_d_1 = _e13;
    let _e15 = ior_above_one;
    let _e16 = V_d_1;
    let _e17 = openpbr_cauchy_equation_B(_e15, _e16);
    B_2 = _e17;
    let _e19 = ior_above_one;
    let _e20 = B_2;
    let _e21 = openpbr_cauchy_equation_A(_e19, _e20);
    A_1 = _e21;
    let _e23 = A_1;
    let _e24 = B_2;
    let _e25 = openpbr_cauchy_equation(_e23, _e24, wavelength_nm);
    adjusted_ior = _e25;
    let _e27 = original_ior_was_less_than_one;
    if _e27 {
        let _e29 = adjusted_ior;
        local_9 = (1f / _e29);
    } else {
        let _e31 = adjusted_ior;
        local_9 = _e31;
    }
    let _e33 = local_9;
    return _e33;
}

fn openpbr_clamp_remapped_random_number(rand: ptr<function, f32>) {
    loop {
        {
        }
        if true {
            break;
        }
    }
    let _e3 = (*rand);
    (*rand) = min(_e3, OpenPBR_LargestFloatBelowOne);
    return;
}

fn openpbr_compute_anisotropic_alpha(isotropic_alpha: f32, openpbr_anisotropy: f32, delta_specular_supported: bool, min_microfacet_alpha: f32) -> vec2<f32> {
    var anisotropic_alpha: vec2<f32>;

    if (openpbr_anisotropy > 0f) {
        {
            let _e12 = openpbr_square((1f - openpbr_anisotropy));
            anisotropic_alpha.x = (isotropic_alpha * sqrt((2f / (1f + _e12))));
            let _e20 = anisotropic_alpha;
            anisotropic_alpha.y = ((1f - openpbr_anisotropy) * _e20.x);
        }
    } else {
        {
            anisotropic_alpha = vec2(isotropic_alpha);
        }
    }
    if ((openpbr_anisotropy > 0f) || !(delta_specular_supported)) {
        {
            let _e28 = anisotropic_alpha;
            anisotropic_alpha = max(_e28, vec2(min_microfacet_alpha));
        }
    }
    let _e31 = anisotropic_alpha;
    return _e31;
}

fn openpbr_eval_aniso_ggx(n: vec3<f32>, alpha: vec2<f32>) -> f32 {
    let _e11 = openpbr_square((n.x / alpha.x));
    let _e15 = openpbr_square((n.y / alpha.y));
    let _e18 = openpbr_square(n.z);
    let _e20 = openpbr_square(((_e11 + _e15) + _e18));
    return (1f / (((OpenPBR_Pi * alpha.x) * alpha.y) * _e20));
}

fn openpbr_sample_aniso_ggx_smith_vndf(alpha_1: vec2<f32>, incoming: vec3<f32>, rand_1: vec2<f32>) -> vec3<f32> {
    var ellipsoid_to_hemisphere: vec3<f32>;
    var incoming_hemisphere: vec3<f32>;
    var cos_incoming: f32;
    var angle: f32;
    var one_plus_cos: f32;
    var halfway_z: f32;
    var one_minus_z: f32;
    var one_minus_cos: f32;
    var one_plus_z: f32;
    var tangent_plane_component: f32;
    var microfacet_normal_hemisphere: vec3<f32>;

    loop {
        {
        }
        if true {
            break;
        }
    }
    ellipsoid_to_hemisphere = vec3<f32>(alpha_1.x, alpha_1.y, 1f);
    let _e10 = ellipsoid_to_hemisphere;
    let _e12 = openpbr_fast_normalize_1((_e10 * incoming));
    incoming_hemisphere = _e12;
    let _e14 = incoming_hemisphere;
    cos_incoming = min(_e14.z, 1f);
    angle = (OpenPBR_TwoPi * rand_1.x);
    let _e23 = cos_incoming;
    one_plus_cos = (1f + _e23);
    let _e29 = one_plus_cos;
    halfway_z = ((1f - rand_1.y) * _e29);
    let _e33 = one_plus_cos;
    one_minus_z = (rand_1.y * _e33);
    let _e37 = cos_incoming;
    one_minus_cos = (1f - _e37);
    let _e40 = halfway_z;
    let _e41 = one_minus_cos;
    one_plus_z = (_e40 + _e41);
    let _e44 = one_plus_z;
    let _e45 = one_minus_z;
    let _e47 = openpbr_fast_sqrt((_e44 * _e45));
    tangent_plane_component = _e47;
    let _e49 = tangent_plane_component;
    let _e50 = angle;
    let _e53 = incoming_hemisphere;
    let _e56 = tangent_plane_component;
    let _e57 = angle;
    let _e60 = incoming_hemisphere;
    let _e63 = halfway_z;
    microfacet_normal_hemisphere = vec3<f32>(((_e49 * cos(_e50)) + _e53.x), ((_e56 * sin(_e57)) + _e60.y), _e63);
    let _e66 = ellipsoid_to_hemisphere;
    let _e67 = microfacet_normal_hemisphere;
    let _e69 = openpbr_fast_normalize_1((_e66 * _e67));
    return _e69;
}

fn openpbr_eval_aniso_smith_g1_(v_8: vec3<f32>, alpha_2: vec2<f32>) -> f32 {
    var vz_squared: f32;

    let _e3 = openpbr_square(v_8.z);
    vz_squared = _e3;
    let _e5 = vz_squared;
    if (_e5 == 0f) {
        return 0f;
    }
    let _e15 = openpbr_square((alpha_2.x * v_8.x));
    let _e19 = openpbr_square((alpha_2.y * v_8.y));
    let _e21 = vz_squared;
    let _e24 = openpbr_fast_sqrt((1f + ((_e15 + _e19) / _e21)));
    return (2f / (1f + _e24));
}

fn openpbr_eval_aniso_smith_g2_(v1_: vec3<f32>, v2_: vec3<f32>, alpha_3: vec2<f32>) -> f32 {
    let _e3 = openpbr_eval_aniso_smith_g1_(v1_, alpha_3);
    let _e4 = openpbr_eval_aniso_smith_g1_(v2_, alpha_3);
    return (_e3 * _e4);
}

fn openpbr_max_component_of_throughput_weighted_color(path_throughput: vec3<f32>, x_10: vec3<f32>) -> f32 {
    var throughput_weighted_color: vec3<f32>;

    loop {
        {
        }
        if true {
            break;
        }
    }
    throughput_weighted_color = (path_throughput * x_10);
    let _e5 = throughput_weighted_color;
    let _e6 = openpbr_max3_(_e5);
    return _e6;
}

fn openpbr_f0_from_ior(eta_t_over_eta_i: f32) -> f32 {
    let _e6 = openpbr_square(((eta_t_over_eta_i - 1f) / (eta_t_over_eta_i + 1f)));
    return _e6;
}

fn openpbr_ior_from_f0_(f0_: f32) -> f32 {
    var sqrt_f0_: f32;
    var eta_t_over_eta_i_1: f32;

    loop {
        {
        }
        if true {
            break;
        }
    }
    let _e2 = openpbr_fast_sqrt(f0_);
    sqrt_f0_ = _e2;
    let _e5 = sqrt_f0_;
    let _e8 = sqrt_f0_;
    eta_t_over_eta_i_1 = ((1f + _e5) / (1f - _e8));
    let _e12 = eta_t_over_eta_i_1;
    return _e12;
}

fn openpbr_apply_specular_weight_to_ior(eta_t_over_eta_i_2: f32, specular_weight: f32) -> f32 {
    var unscaled_f0_: f32;
    var scaled_f0_: f32;
    var MaxF0_: f32 = 0.9999f;
    var clamped_scaled_f0_: f32;
    var external_ior: f32;
    var internal_reflection: bool;
    var local_10: f32;

    let _e2 = openpbr_f0_from_ior(eta_t_over_eta_i_2);
    unscaled_f0_ = _e2;
    let _e4 = unscaled_f0_;
    scaled_f0_ = (_e4 * specular_weight);
    let _e9 = scaled_f0_;
    let _e10 = MaxF0_;
    clamped_scaled_f0_ = min(_e9, _e10);
    let _e13 = clamped_scaled_f0_;
    let _e14 = openpbr_ior_from_f0_(_e13);
    external_ior = _e14;
    internal_reflection = (eta_t_over_eta_i_2 < 1f);
    let _e19 = internal_reflection;
    if _e19 {
        let _e21 = external_ior;
        local_10 = (1f / _e21);
    } else {
        let _e23 = external_ior;
        local_10 = _e23;
    }
    let _e25 = local_10;
    return _e25;
}

fn openpbr_fresnel(eta_t_over_eta_i_3: f32, cos_theta_i: f32) -> f32 {
    var sin_theta_i_squared: f32;
    var sin_theta_t_squared: f32;
    var cos_theta_t: f32;
    var eta_t_over_eta_i_cos_theta_i: f32;
    var eta_t_over_eta_i_cos_theta_t: f32;
    var Rs: f32;
    var Rp: f32;

    loop {
        {
        }
        if true {
            break;
        }
    }
    if (eta_t_over_eta_i_3 == 1f) {
        return 0f;
    }
    let _e7 = openpbr_square(cos_theta_i);
    sin_theta_i_squared = (1f - _e7);
    let _e10 = sin_theta_i_squared;
    let _e11 = openpbr_square(eta_t_over_eta_i_3);
    sin_theta_t_squared = (_e10 / _e11);
    let _e14 = sin_theta_t_squared;
    if (_e14 >= 1f) {
        return 1f;
    }
    let _e19 = sin_theta_t_squared;
    let _e21 = openpbr_fast_sqrt((1f - _e19));
    cos_theta_t = _e21;
    eta_t_over_eta_i_cos_theta_i = (eta_t_over_eta_i_3 * cos_theta_i);
    let _e25 = cos_theta_t;
    eta_t_over_eta_i_cos_theta_t = (eta_t_over_eta_i_3 * _e25);
    let _e28 = eta_t_over_eta_i_cos_theta_t;
    let _e30 = eta_t_over_eta_i_cos_theta_t;
    let _e33 = openpbr_square(((cos_theta_i - _e28) / (cos_theta_i + _e30)));
    Rs = _e33;
    let _e35 = cos_theta_t;
    let _e36 = eta_t_over_eta_i_cos_theta_i;
    let _e38 = cos_theta_t;
    let _e39 = eta_t_over_eta_i_cos_theta_i;
    let _e42 = openpbr_square(((_e35 - _e36) / (_e38 + _e39)));
    Rp = _e42;
    let _e45 = Rs;
    let _e46 = Rp;
    return (0.5f * (_e45 + _e46));
}

fn openpbr_fresnel_rgb(eta_t_over_eta_i_4: vec3<f32>, cos_theta_i_1: f32, enable_dispersion: bool) -> vec3<f32> {
    if enable_dispersion {
        let _e4 = openpbr_fresnel(eta_t_over_eta_i_4.x, cos_theta_i_1);
        let _e6 = openpbr_fresnel(eta_t_over_eta_i_4.y, cos_theta_i_1);
        let _e8 = openpbr_fresnel(eta_t_over_eta_i_4.z, cos_theta_i_1);
        return vec3<f32>(_e4, _e6, _e8);
    } else {
        let _e11 = openpbr_fresnel(eta_t_over_eta_i_4.x, cos_theta_i_1);
        return vec3(_e11);
    }
}

fn openpbr_average_fresnel(eta_t_over_eta_i_5: f32) -> f32 {
    if (eta_t_over_eta_i_5 > 1f) {
        return ((eta_t_over_eta_i_5 - 1f) / (4.08567f + (1.00071f * eta_t_over_eta_i_5)));
    } else {
        return (((0.997118f + (0.1014f * eta_t_over_eta_i_5)) - (0.965241f * (eta_t_over_eta_i_5 * eta_t_over_eta_i_5))) - ((0.130607f * (eta_t_over_eta_i_5 * eta_t_over_eta_i_5)) * eta_t_over_eta_i_5));
    }
}

fn openpbr_compute_metal_schlick_b_factor(f0_1: vec3<f32>, f82_tint: vec3<f32>) -> vec3<f32> {
    var CosThetaMax: f32 = 0.14285715f;
    var OneMinusCosThetaMax: f32;
    var OneMinusCosThetaMaxToTheFifth: f32;
    var OneMinusCosThetaMaxToTheSixth: f32;
    var r_1: vec3<f32>;
    var t: vec3<f32>;
    var white_minus_r: vec3<f32>;
    var white_minus_t: vec3<f32>;
    var b_numerator: vec3<f32>;
    var BDenominator: f32;
    var BDenominatorReciprocal: f32;

    let _e5 = CosThetaMax;
    OneMinusCosThetaMax = (1f - _e5);
    let _e8 = OneMinusCosThetaMax;
    let _e9 = openpbr_fifth_power(_e8);
    OneMinusCosThetaMaxToTheFifth = _e9;
    let _e11 = OneMinusCosThetaMax;
    let _e12 = openpbr_sixth_power(_e11);
    OneMinusCosThetaMaxToTheSixth = _e12;
    r_1 = f0_1;
    t = f82_tint;
    let _e18 = r_1;
    white_minus_r = (vec3(1f) - _e18);
    let _e23 = t;
    white_minus_t = (vec3(1f) - _e23);
    let _e26 = r_1;
    let _e27 = white_minus_r;
    let _e28 = OneMinusCosThetaMaxToTheFifth;
    let _e31 = white_minus_t;
    b_numerator = ((_e26 + (_e27 * _e28)) * _e31);
    let _e34 = CosThetaMax;
    let _e35 = OneMinusCosThetaMaxToTheSixth;
    BDenominator = (_e34 * _e35);
    let _e39 = BDenominator;
    BDenominatorReciprocal = (1f / _e39);
    let _e42 = b_numerator;
    let _e43 = BDenominatorReciprocal;
    return (_e42 * _e43);
}

fn openpbr_metal_schlick_with_f82_tint(f0_2: vec3<f32>, f82_tint_1: vec3<f32>, cos_theta: f32) -> vec3<f32> {
    var r_2: vec3<f32>;
    var white_minus_r_1: vec3<f32>;
    var b_4: vec3<f32>;
    var one_minus_cos_theta: f32;
    var offset_from_r: vec3<f32>;
    var f_theta: vec3<f32>;

    loop {
        {
        }
        if true {
            break;
        }
    }
    r_2 = f0_2;
    let _e7 = r_2;
    white_minus_r_1 = (vec3(1f) - _e7);
    let _e10 = openpbr_compute_metal_schlick_b_factor(f0_2, f82_tint_1);
    b_4 = _e10;
    one_minus_cos_theta = (1f - cos_theta);
    let _e15 = white_minus_r_1;
    let _e16 = b_4;
    let _e18 = one_minus_cos_theta;
    let _e21 = one_minus_cos_theta;
    let _e22 = openpbr_fifth_power(_e21);
    offset_from_r = ((_e15 - ((_e16 * cos_theta) * _e18)) * _e22);
    let _e25 = r_2;
    let _e26 = offset_from_r;
    f_theta = (_e25 + _e26);
    let _e29 = f_theta;
    let _e30 = saturate_1(_e29);
    return _e30;
}

fn openpbr_metal_average_fresnel_with_f82_tint(f0_3: vec3<f32>, f82_tint_2: vec3<f32>) -> vec3<f32> {
    var r_3: vec3<f32>;
    var white_minus_r_2: vec3<f32>;
    var b_5: vec3<f32>;
    var average_albedo: vec3<f32>;

    r_3 = f0_3;
    let _e5 = r_3;
    white_minus_r_2 = (vec3(1f) - _e5);
    let _e8 = openpbr_compute_metal_schlick_b_factor(f0_3, f82_tint_2);
    b_5 = _e8;
    let _e10 = r_3;
    let _e11 = white_minus_r_2;
    let _e15 = b_5;
    average_albedo = ((_e10 + (_e11 * 0.04761905f)) - (_e15 * 0.007936508f));
    let _e20 = average_albedo;
    let _e21 = saturate_1(_e20);
    return _e21;
}

fn openpbr_refract(wi: vec3<f32>, n_1: vec3<f32>, cos_theta_i_2: f32, eta_t_over_eta_i_6: f32, wt: ptr<function, vec3<f32>>) -> bool {
    var eta_i_over_eta_t: f32;
    var sin2_theta_i: f32;
    var sin2_theta_t: f32;
    var cos_theta_t_1: f32;

    eta_i_over_eta_t = (1f / eta_t_over_eta_i_6);
    let _e10 = openpbr_square(cos_theta_i_2);
    sin2_theta_i = max(0f, f32((1f - _e10)));
    let _e15 = eta_i_over_eta_t;
    let _e16 = openpbr_square(_e15);
    let _e17 = sin2_theta_i;
    sin2_theta_t = (_e16 * _e17);
    let _e20 = sin2_theta_t;
    if (_e20 >= 1f) {
        {
            (*wt) = vec3(0f);
            return false;
        }
    }
    let _e27 = sin2_theta_t;
    cos_theta_t_1 = sqrt((1f - _e27));
    let _e32 = eta_i_over_eta_t;
    let _e34 = eta_i_over_eta_t;
    let _e36 = cos_theta_t_1;
    let _e40 = openpbr_fast_normalize_1(((-(wi) * _e32) + (n_1 * ((_e34 * cos_theta_i_2) - _e36))));
    (*wt) = _e40;
    return true;
}

fn openpbr_clamp_average_energy_complement_above_zero(average_energy_complement: f32) -> f32 {
    var min_value: f32 = 0.000000000001f;

    let _e3 = min_value;
    return max(average_energy_complement, _e3);
}

fn openpbr_combine_coat_and_base_pdfs(pdf_coat: f32, pdf_base: f32, coat_reflection_prob: f32) -> f32 {
    return mix(pdf_base, pdf_coat, coat_reflection_prob);
}

fn openpbr_clear_lobe_sampling_output(light_direction: ptr<function, vec3<f32>>, weight: ptr<function, OpenPBR_DiffuseSpecular>, pdf: ptr<function, f32>, sampled_type: ptr<function, u32>) {
    (*light_direction) = vec3(0f);
    let _e7 = openpbr_make_zero_diffuse_specular();
    (*weight) = _e7;
    (*pdf) = 0f;
    (*sampled_type) = OpenPBR_BsdfLobeTypeNone;
    return;
}

fn openpbr_complex_negate(z_1: vec2<f32>) -> vec2<f32> {
    return -(z_1);
}

fn openpbr_complex_exp_i(theta: f32) -> vec2<f32> {
    return vec2<f32>(cos(theta), sin(theta));
}

fn openpbr_complex_add(z1_: vec2<f32>, z2_: vec2<f32>) -> vec2<f32> {
    return (z1_ + z2_);
}

fn openpbr_complex_subtract(z1_1: vec2<f32>, z2_1: vec2<f32>) -> vec2<f32> {
    return (z1_1 - z2_1);
}

fn openpbr_complex_scalar_multiply(scalar: f32, z_2: vec2<f32>) -> vec2<f32> {
    return vec2<f32>((scalar * z_2.x), (scalar * z_2.y));
}

fn openpbr_complex_multiply(z1_2: vec2<f32>, z2_2: vec2<f32>) -> vec2<f32> {
    return vec2<f32>(((z1_2.x * z2_2.x) - (z1_2.y * z2_2.y)), ((z1_2.x * z2_2.y) + (z1_2.y * z2_2.x)));
}

fn openpbr_complex_divide(z1_3: vec2<f32>, z2_3: vec2<f32>, min_denom_mag: f32, fallback_1: vec2<f32>) -> vec2<f32> {
    var denom: f32;
    var rcp_denom: f32;

    denom = dot(z2_3, z2_3);
    let _e6 = denom;
    if (_e6 < (min_denom_mag * min_denom_mag)) {
        {
            return fallback_1;
        }
    }
    let _e10 = denom;
    rcp_denom = (1f / _e10);
    let _e20 = rcp_denom;
    let _e29 = rcp_denom;
    return vec2<f32>((((z1_3.x * z2_3.x) + (z1_3.y * z2_3.y)) * _e20), (((z1_3.y * z2_3.x) - (z1_3.x * z2_3.y)) * _e29));
}

fn openpbr_complex_sqrt(z_3: vec2<f32>) -> vec2<f32> {
    var r_4: f32;
    var a_4: f32;
    var b_6: f32;

    r_4 = length(z_3);
    let _e3 = r_4;
    a_4 = sqrt(max(((_e3 + z_3.x) * 0.5f), 0f));
    let _e13 = openpbr_sign_nonzero(z_3.y);
    let _e14 = r_4;
    b_6 = (_e13 * sqrt(max(((_e14 - z_3.x) * 0.5f), 0f)));
    let _e24 = a_4;
    let _e25 = b_6;
    return vec2<f32>(_e24, _e25);
}

fn openpbr_complex_magnitude_squared(z_4: vec2<f32>) -> f32 {
    return dot(z_4, z_4);
}

fn openpbr_enforce_decaying_branch(eta_t: vec2<f32>, cos_theta_t_2: vec2<f32>) -> vec2<f32> {
    var cos_theta_t_3: vec2<f32>;
    var eta_t_cos: vec2<f32>;

    cos_theta_t_3 = cos_theta_t_2;
    let _e3 = cos_theta_t_3;
    let _e4 = openpbr_complex_multiply(eta_t, _e3);
    eta_t_cos = _e4;
    let _e6 = eta_t_cos;
    if (_e6.y < 0f) {
        let _e10 = cos_theta_t_3;
        let _e11 = openpbr_complex_negate(_e10);
        cos_theta_t_3 = _e11;
    }
    let _e12 = cos_theta_t_3;
    return _e12;
}

fn openpbr_snell_cos_unified(cos_theta_i_3: f32, eta_i: f32, eta_t_1: vec2<f32>) -> vec2<f32> {
    var sin_theta_i: f32;
    var eta_i_over_eta_t_1: vec2<f32>;
    var sin_theta_t: vec2<f32>;
    var sin_theta_t_squared_1: vec2<f32>;
    var cos_theta_t_squared: vec2<f32>;
    var cos_theta_t_4: vec2<f32>;

    let _e7 = saturate_((1f - (cos_theta_i_3 * cos_theta_i_3)));
    sin_theta_i = sqrt(_e7);
    let _e15 = openpbr_complex_divide(vec2<f32>(eta_i, 0f), eta_t_1, OpenPBR_MinDenomMag, vec2<f32>(1f, 0f));
    eta_i_over_eta_t_1 = _e15;
    let _e17 = sin_theta_i;
    let _e18 = eta_i_over_eta_t_1;
    let _e19 = openpbr_complex_scalar_multiply(_e17, _e18);
    sin_theta_t = _e19;
    let _e21 = sin_theta_t;
    let _e22 = sin_theta_t;
    let _e23 = openpbr_complex_multiply(_e21, _e22);
    sin_theta_t_squared_1 = _e23;
    let _e28 = sin_theta_t_squared_1;
    let _e29 = openpbr_complex_subtract(vec2<f32>(1f, 0f), _e28);
    cos_theta_t_squared = _e29;
    let _e31 = cos_theta_t_squared;
    let _e32 = openpbr_complex_sqrt(_e31);
    cos_theta_t_4 = _e32;
    let _e34 = cos_theta_t_4;
    let _e35 = openpbr_enforce_decaying_branch(eta_t_1, _e34);
    cos_theta_t_4 = _e35;
    let _e36 = cos_theta_t_4;
    return _e36;
}

fn openpbr_compute_fresnel_unified_polarized_reflection_amplitude(cos_theta_i_4: f32, eta_i_1: f32, eta_t_2: vec2<f32>, r_5: ptr<function, OpenPBR_PolarizedComplex>) {
    var cos_theta_t_5: vec2<f32>;
    var eta_i_cos_theta_i: vec2<f32>;
    var eta_t_cos_theta_t: vec2<f32>;
    var eta_t_cos_theta_i: vec2<f32>;
    var eta_i_cos_theta_t: vec2<f32>;
    var r_s_numerator: vec2<f32>;
    var denominator_s: vec2<f32>;
    var r_p_numerator: vec2<f32>;
    var denominator_p: vec2<f32>;

    let _e5 = openpbr_snell_cos_unified(cos_theta_i_4, eta_i_1, eta_t_2);
    cos_theta_t_5 = _e5;
    eta_i_cos_theta_i = vec2<f32>((eta_i_1 * cos_theta_i_4), 0f);
    let _e11 = cos_theta_t_5;
    let _e12 = openpbr_complex_multiply(eta_t_2, _e11);
    eta_t_cos_theta_t = _e12;
    let _e14 = openpbr_complex_scalar_multiply(cos_theta_i_4, eta_t_2);
    eta_t_cos_theta_i = _e14;
    let _e16 = cos_theta_t_5;
    let _e17 = openpbr_complex_scalar_multiply(eta_i_1, _e16);
    eta_i_cos_theta_t = _e17;
    let _e19 = eta_i_cos_theta_i;
    let _e20 = eta_t_cos_theta_t;
    let _e21 = openpbr_complex_subtract(_e19, _e20);
    r_s_numerator = _e21;
    let _e23 = eta_i_cos_theta_i;
    let _e24 = eta_t_cos_theta_t;
    let _e25 = openpbr_complex_add(_e23, _e24);
    denominator_s = _e25;
    let _e28 = r_s_numerator;
    let _e29 = denominator_s;
    let _e33 = openpbr_complex_divide(_e28, _e29, OpenPBR_MinDenomMag, vec2<f32>(1f, 0f));
    (*r_5).s = _e33;
    let _e34 = eta_t_cos_theta_i;
    let _e35 = eta_i_cos_theta_t;
    let _e36 = openpbr_complex_subtract(_e34, _e35);
    r_p_numerator = _e36;
    let _e38 = eta_t_cos_theta_i;
    let _e39 = eta_i_cos_theta_t;
    let _e40 = openpbr_complex_add(_e38, _e39);
    denominator_p = _e40;
    let _e43 = r_p_numerator;
    let _e44 = denominator_p;
    let _e48 = openpbr_complex_divide(_e43, _e44, OpenPBR_MinDenomMag, vec2<f32>(1f, 0f));
    (*r_5).p = _e48;
    return;
}

fn openpbr_compute_fresnel_dielectric_polarized_amplitude(cos_theta_i_5: f32, eta_i_2: f32, eta_t_3: f32, r_6: ptr<function, OpenPBR_PolarizedFloat>, t_1: ptr<function, OpenPBR_PolarizedFloat>, cos_theta_t_6: ptr<function, f32>) {
    var sin_theta_i_1: f32;
    var sin_theta_t_1: f32;
    var eta_i_cos_theta_i_1: f32;
    var eta_t_cos_theta_t_1: f32;
    var eta_t_cos_theta_i_1: f32;
    var eta_i_cos_theta_t_1: f32;
    var denom_1: OpenPBR_PolarizedFloat;
    var local_11: f32;
    var local_12: f32;
    var local_13: f32;
    var local_14: f32;
    var rcp_denom_1: OpenPBR_PolarizedFloat;

    let _e10 = saturate_((1f - (cos_theta_i_5 * cos_theta_i_5)));
    sin_theta_i_1 = sqrt(_e10);
    let _e14 = sin_theta_i_1;
    sin_theta_t_1 = ((eta_i_2 / eta_t_3) * _e14);
    let _e17 = sin_theta_t_1;
    if (_e17 >= 1f) {
        {
            (*r_6).s = 1f;
            (*r_6).p = 1f;
            (*t_1).s = 0f;
            (*t_1).p = 0f;
            (*cos_theta_t_6) = 0f;
            return;
        }
    }
    let _e30 = sin_theta_t_1;
    let _e31 = sin_theta_t_1;
    let _e34 = saturate_((1f - (_e30 * _e31)));
    (*cos_theta_t_6) = sqrt(_e34);
    eta_i_cos_theta_i_1 = (eta_i_2 * cos_theta_i_5);
    let _e38 = (*cos_theta_t_6);
    eta_t_cos_theta_t_1 = (eta_t_3 * _e38);
    eta_t_cos_theta_i_1 = (eta_t_3 * cos_theta_i_5);
    let _e43 = (*cos_theta_t_6);
    eta_i_cos_theta_t_1 = (eta_i_2 * _e43);
    let _e48 = eta_i_cos_theta_i_1;
    let _e49 = eta_t_cos_theta_t_1;
    denom_1.s = (_e48 + _e49);
    let _e52 = eta_t_cos_theta_i_1;
    let _e53 = eta_i_cos_theta_t_1;
    denom_1.p = (_e52 + _e53);
    let _e56 = denom_1;
    if (abs(_e56.s) < OpenPBR_MinDenomMag) {
        let _e60 = denom_1;
        if (_e60.s >= 0f) {
            local_11 = OpenPBR_MinDenomMag;
        } else {
            local_11 = -0.000000001f;
        }
        let _e66 = local_11;
        local_12 = _e66;
    } else {
        let _e67 = denom_1;
        local_12 = _e67.s;
    }
    let _e70 = local_12;
    denom_1.s = _e70;
    let _e72 = denom_1;
    if (abs(_e72.p) < OpenPBR_MinDenomMag) {
        let _e76 = denom_1;
        if (_e76.p >= 0f) {
            local_13 = OpenPBR_MinDenomMag;
        } else {
            local_13 = -0.000000001f;
        }
        let _e82 = local_13;
        local_14 = _e82;
    } else {
        let _e83 = denom_1;
        local_14 = _e83.p;
    }
    let _e86 = local_14;
    denom_1.p = _e86;
    let _e90 = denom_1;
    rcp_denom_1.s = (1f / _e90.s);
    let _e95 = denom_1;
    rcp_denom_1.p = (1f / _e95.p);
    let _e99 = eta_i_cos_theta_i_1;
    let _e100 = eta_t_cos_theta_t_1;
    let _e102 = rcp_denom_1;
    (*r_6).s = ((_e99 - _e100) * _e102.s);
    let _e106 = eta_t_cos_theta_i_1;
    let _e107 = eta_i_cos_theta_t_1;
    let _e109 = rcp_denom_1;
    (*r_6).p = ((_e106 - _e107) * _e109.p);
    let _e114 = eta_i_cos_theta_i_1;
    let _e116 = rcp_denom_1;
    (*t_1).s = ((2f * _e114) * _e116.s);
    let _e121 = eta_i_cos_theta_i_1;
    let _e123 = rcp_denom_1;
    (*t_1).p = ((2f * _e121) * _e123.p);
    return;
}

fn openpbr_n_min(clamped_r: f32) -> f32 {
    return ((1f - clamped_r) / (1f + clamped_r));
}

fn openpbr_n_max(clamped_r_1: f32) -> f32 {
    var sqrt_clamped_r: f32;

    sqrt_clamped_r = sqrt(clamped_r_1);
    let _e4 = sqrt_clamped_r;
    let _e7 = sqrt_clamped_r;
    return ((1f + _e4) / (1f - _e7));
}

fn openpbr_get_n(clamped_r_2: f32, g: f32) -> f32 {
    let _e2 = openpbr_n_max(clamped_r_2);
    let _e3 = openpbr_n_min(clamped_r_2);
    return mix(_e2, _e3, g);
}

fn openpbr_get_k_squared(clamped_r_3: f32, n_2: f32) -> f32 {
    var clamped_r_4: f32;
    var n_3: f32;
    var numerator_1: f32;
    var denominator_1: f32;

    clamped_r_4 = clamped_r_3;
    n_3 = n_2;
    let _e4 = n_3;
    let _e7 = openpbr_square((_e4 + 1f));
    let _e8 = clamped_r_4;
    let _e10 = n_3;
    let _e13 = openpbr_square((_e10 - 1f));
    numerator_1 = ((_e7 * _e8) - _e13);
    let _e17 = clamped_r_4;
    denominator_1 = (1f - _e17);
    let _e20 = numerator_1;
    let _e21 = denominator_1;
    return (_e20 / _e21);
}

fn openpbr_compute_gulbrandsen_n_and_k(r_7: f32, g_1: f32) -> vec2<f32> {
    var clamped_r_5: f32;
    var n_4: f32;
    var k_squared: f32;
    var k: f32;
    var n_and_k: vec2<f32>;

    clamped_r_5 = clamp(r_7, 0f, 0.99f);
    let _e6 = clamped_r_5;
    let _e7 = openpbr_get_n(_e6, g_1);
    n_4 = _e7;
    let _e9 = clamped_r_5;
    let _e10 = n_4;
    let _e11 = openpbr_get_k_squared(_e9, _e10);
    k_squared = _e11;
    let _e13 = k_squared;
    k = sqrt(max(_e13, 0f));
    let _e18 = n_4;
    let _e19 = k;
    n_and_k = vec2<f32>(_e18, _e19);
    let _e22 = n_and_k;
    return _e22;
}

fn openpbr_compute_airy_reflectance(r12_: f32, t12_: f32, r21_: f32, t21_: f32, r23_: vec2<f32>, exp_i_delta_phi: vec2<f32>) -> f32 {
    var r23_exp: vec2<f32>;
    var numerator_2: vec2<f32>;
    var denominator_2: vec2<f32>;
    var r_total: vec2<f32>;

    let _e7 = openpbr_complex_multiply(r23_, exp_i_delta_phi);
    r23_exp = _e7;
    let _e10 = r23_exp;
    let _e11 = openpbr_complex_scalar_multiply((t12_ * t21_), _e10);
    numerator_2 = _e11;
    let _e16 = r23_exp;
    let _e17 = openpbr_complex_scalar_multiply(r21_, _e16);
    let _e18 = openpbr_complex_subtract(vec2<f32>(1f, 0f), _e17);
    denominator_2 = _e18;
    let _e22 = numerator_2;
    let _e23 = denominator_2;
    let _e26 = openpbr_complex_divide(_e22, _e23, OpenPBR_MinDenomMag, vec2(0f));
    let _e27 = openpbr_complex_add(vec2<f32>(r12_, 0f), _e26);
    r_total = _e27;
    let _e29 = r_total;
    let _e30 = openpbr_complex_magnitude_squared(_e29);
    return _e30;
}

fn openpbr_compute_combined_reflectance_for_thin_film_and_base(r12_1: OpenPBR_PolarizedFloat, t12_1: OpenPBR_PolarizedFloat, r21_1: OpenPBR_PolarizedFloat, t21_1: OpenPBR_PolarizedFloat, r23_1: OpenPBR_PolarizedComplex, delta_phi: f32) -> f32 {
    var exp_i_delta_phi_1: vec2<f32>;
    var reflectance_s: f32;
    var reflectance_p: f32;
    var reflectance: f32;

    let _e6 = openpbr_complex_exp_i(delta_phi);
    exp_i_delta_phi_1 = _e6;
    let _e13 = exp_i_delta_phi_1;
    let _e14 = openpbr_compute_airy_reflectance(r12_1.s, t12_1.s, r21_1.s, t21_1.s, r23_1.s, _e13);
    reflectance_s = _e14;
    let _e21 = exp_i_delta_phi_1;
    let _e22 = openpbr_compute_airy_reflectance(r12_1.p, t12_1.p, r21_1.p, t21_1.p, r23_1.p, _e21);
    reflectance_p = _e22;
    let _e25 = reflectance_s;
    let _e26 = reflectance_p;
    reflectance = (0.5f * (_e25 + _e26));
    let _e30 = reflectance;
    return _e30;
}

fn openpbr_compute_dielectric_reflectance(r12_2: OpenPBR_PolarizedFloat, t12_2: OpenPBR_PolarizedFloat, r21_2: OpenPBR_PolarizedFloat, t21_2: OpenPBR_PolarizedFloat, eta_film: f32, cos_theta_t_film: f32, delta_phi_1: vec3<f32>, eta_base: vec3<f32>, enable_dispersion_1: bool) -> vec3<f32> {
    var r23_2: array<OpenPBR_PolarizedComplex, 3>;
    var color_channel_1: i32 = 0i;
    var reflectance_dielectric: vec3<f32>;
    var color_channel_2: i32 = 0i;

    loop {
        let _e13 = color_channel_1;
        if !((_e13 < OpenPBR_NumRgbChannels)) {
            break;
        }
        {
            let _e19 = color_channel_1;
            if (enable_dispersion_1 || (_e19 == 0i)) {
                {
                    let _e23 = color_channel_1;
                    let _e27 = color_channel_1;
                    openpbr_compute_fresnel_unified_polarized_reflection_amplitude(cos_theta_t_film, eta_film, vec2<f32>(eta_base[_e23], 0f), (&r23_2[_e27]));
                }
            } else {
                {
                    let _e29 = color_channel_1;
                    let _e32 = r23_2[0];
                    r23_2[_e29] = _e32;
                }
            }
        }
        continuing {
            let _e16 = color_channel_1;
            color_channel_1 = (_e16 + 1i);
        }
    }
    loop {
        let _e36 = color_channel_2;
        if !((_e36 < OpenPBR_NumRgbChannels)) {
            break;
        }
        {
            let _e42 = color_channel_2;
            let _e44 = color_channel_2;
            let _e46 = r23_2[_e44];
            let _e47 = color_channel_2;
            let _e49 = openpbr_compute_combined_reflectance_for_thin_film_and_base(r12_2, t12_2, r21_2, t21_2, _e46, delta_phi_1[_e47]);
            reflectance_dielectric[_e42] = _e49;
        }
        continuing {
            let _e39 = color_channel_2;
            color_channel_2 = (_e39 + 1i);
        }
    }
    let _e50 = reflectance_dielectric;
    return _e50;
}

fn openpbr_compute_metal_reflectance(r12_3: OpenPBR_PolarizedFloat, t12_3: OpenPBR_PolarizedFloat, r21_3: OpenPBR_PolarizedFloat, t21_3: OpenPBR_PolarizedFloat, eta_film_1: f32, cos_theta_t_film_1: f32, delta_phi_2: vec3<f32>, metal_F0_: vec3<f32>, metal_F82_tint: vec3<f32>) -> vec3<f32> {
    var reflectance_metal: vec3<f32>;
    var color_channel_3: i32 = 0i;
    var without_tint: f32;
    var metal_F82_: f32;
    var n_and_k_1: vec2<f32>;
    var r23_metal: OpenPBR_PolarizedComplex;

    loop {
        let _e13 = color_channel_3;
        if !((_e13 < OpenPBR_NumRgbChannels)) {
            break;
        }
        {
            let _e19 = color_channel_3;
            without_tint = mix(metal_F0_[_e19], 1f, 0.462664f);
            let _e25 = without_tint;
            let _e26 = color_channel_3;
            metal_F82_ = (_e25 * metal_F82_tint[_e26]);
            let _e30 = color_channel_3;
            let _e32 = metal_F82_;
            let _e33 = openpbr_compute_gulbrandsen_n_and_k(metal_F0_[_e30], _e32);
            n_and_k_1 = _e33;
            let _e36 = n_and_k_1;
            openpbr_compute_fresnel_unified_polarized_reflection_amplitude(cos_theta_t_film_1, eta_film_1, _e36, (&r23_metal));
            let _e37 = color_channel_3;
            let _e39 = r23_metal;
            let _e40 = color_channel_3;
            let _e42 = openpbr_compute_combined_reflectance_for_thin_film_and_base(r12_3, t12_3, r21_3, t21_3, _e39, delta_phi_2[_e40]);
            reflectance_metal[_e37] = _e42;
        }
        continuing {
            let _e16 = color_channel_3;
            color_channel_3 = (_e16 + 1i);
        }
    }
    let _e43 = reflectance_metal;
    return _e43;
}

fn openpbr_thin_film_and_base_reflectance(cos_theta_i_6: f32, eta_exterior: f32, eta_film_2: f32, eta_base_1: vec3<f32>, enable_dispersion_2: bool, metal_F0_1: vec3<f32>, metal_F82_tint_1: vec3<f32>, enable_dielectric: bool, enable_metal: bool, thin_film_thickness_nm: f32, lambda_rgb_nm: vec3<f32>) -> OpenPBR_ThinFilmResults {
    var results: OpenPBR_ThinFilmResults;
    var cos_theta_t_film_2: f32;
    var r12_4: OpenPBR_PolarizedFloat;
    var t12_4: OpenPBR_PolarizedFloat;
    var r21_4: OpenPBR_PolarizedFloat;
    var t21_4: OpenPBR_PolarizedFloat;
    var safe_cos_theta_i: f32;
    var t21_scale: f32;
    var opd: f32;
    var delta_phi_3: vec3<f32>;

    loop {
        {
        }
        if true {
            break;
        }
    }
    loop {
        {
        }
        if true {
            break;
        }
    }
    results.reflectance_dielectric = vec3(0f);
    results.reflectance_metal = vec3(0f);
    if !((enable_dielectric || enable_metal)) {
        let _e23 = results;
        return _e23;
    }
    openpbr_compute_fresnel_dielectric_polarized_amplitude(cos_theta_i_6, eta_exterior, eta_film_2, (&r12_4), (&t12_4), (&cos_theta_t_film_2));
    let _e27 = cos_theta_t_film_2;
    if (_e27 <= 0f) {
        {
            if enable_dielectric {
                results.reflectance_dielectric = vec3(1f);
            }
            if enable_metal {
                results.reflectance_metal = vec3(1f);
            }
            let _e36 = results;
            return _e36;
        }
    }
    let _e39 = r12_4;
    r21_4.s = -(_e39.s);
    let _e43 = r12_4;
    r21_4.p = -(_e43.p);
    safe_cos_theta_i = max(cos_theta_i_6, OpenPBR_MinDenomMag);
    let _e49 = cos_theta_t_film_2;
    let _e51 = safe_cos_theta_i;
    t21_scale = ((eta_film_2 * _e49) / (eta_exterior * _e51));
    let _e56 = t12_4;
    let _e58 = t21_scale;
    t21_4.s = (_e56.s * _e58);
    let _e61 = t12_4;
    let _e63 = t21_scale;
    t21_4.p = (_e61.p * _e63);
    let _e68 = cos_theta_t_film_2;
    opd = (((2f * eta_film_2) * thin_film_thickness_nm) * _e68);
    let _e72 = opd;
    delta_phi_3 = (vec3((6.2831855f * _e72)) / lambda_rgb_nm);
    if enable_dielectric {
        let _e78 = r12_4;
        let _e79 = t12_4;
        let _e80 = r21_4;
        let _e81 = t21_4;
        let _e82 = cos_theta_t_film_2;
        let _e83 = delta_phi_3;
        let _e84 = openpbr_compute_dielectric_reflectance(_e78, _e79, _e80, _e81, eta_film_2, _e82, _e83, eta_base_1, enable_dispersion_2);
        results.reflectance_dielectric = _e84;
    }
    if enable_metal {
        let _e86 = r12_4;
        let _e87 = t12_4;
        let _e88 = r21_4;
        let _e89 = t21_4;
        let _e90 = cos_theta_t_film_2;
        let _e91 = delta_phi_3;
        let _e92 = openpbr_compute_metal_reflectance(_e86, _e87, _e88, _e89, eta_film_2, _e90, _e91, metal_F0_1, metal_F82_tint_1);
        results.reflectance_metal = _e92;
    }
    let _e93 = results;
    return _e93;
}

fn openpbr_thin_film_presence_multiplier(thin_film_thickness_nm_1: f32) -> f32 {
    var FullInvisibilityThreshold_nm: f32 = OpenPBR_MinDenomMag;
    var FullVisibilityThreshold_nm: f32 = 30f;

    let _e5 = FullInvisibilityThreshold_nm;
    let _e6 = FullVisibilityThreshold_nm;
    return smoothstep(_e5, _e6, thin_film_thickness_nm_1);
}

fn openpbr_compute_thin_film_presence(refl_trans_coeff: OpenPBR_ComprehensiveReflectionTransmissionCoefficient, idoth: f32) -> f32 {
    if !(EnableThinFilm) {
        return 0f;
    }
    if (idoth >= 0f) {
        let _e9 = openpbr_thin_film_presence_multiplier(refl_trans_coeff.thin_film_thickness_nm);
        return (refl_trans_coeff.thin_film_weight * _e9);
    } else {
        return 0f;
    }
}

fn openpbr_reflection_coefficient(refl_trans_coeff_1: OpenPBR_ComprehensiveReflectionTransmissionCoefficient, idoth_1: f32) -> vec3<f32> {
    var standard_refl_coeff: vec3<f32> = vec3(0f);
    var thin_film_refl_coeff: vec3<f32> = vec3(0f);
    var thin_film_presence: f32;
    var thin_film_results: OpenPBR_ThinFilmResults;
    var refl_coeff: vec3<f32>;
    var local_15: vec3<f32>;
    var thin_wall_aware_refl_coeff: vec3<f32>;

    let _e12 = openpbr_compute_thin_film_presence(refl_trans_coeff_1, idoth_1);
    thin_film_presence = _e12;
    let _e14 = thin_film_presence;
    if (_e14 < 1f) {
        {
            if EnableTranslucency {
                let _e17 = standard_refl_coeff;
                let _e20 = openpbr_fresnel_rgb(refl_trans_coeff_1.eta_t_over_eta_i_for_transparent_part, idoth_1, EnableDispersion);
                standard_refl_coeff = (_e17 + (refl_trans_coeff_1.scale_for_reflection_for_transparent_part * _e20));
            }
            let _e23 = standard_refl_coeff;
            let _e26 = openpbr_fresnel_rgb(refl_trans_coeff_1.eta_t_over_eta_i_for_opaque_part, idoth_1, EnableDispersion);
            standard_refl_coeff = (_e23 + (refl_trans_coeff_1.scale_for_reflection_for_opaque_part * _e26));
            if EnableMetallic {
                let _e29 = standard_refl_coeff;
                let _e33 = openpbr_metal_schlick_with_f82_tint(refl_trans_coeff_1.f0_for_metal, refl_trans_coeff_1.f82_tint_for_metal, idoth_1);
                standard_refl_coeff = (_e29 + (refl_trans_coeff_1.metal_amount * _e33));
            }
        }
    }
    let _e36 = thin_film_presence;
    if (_e36 > 0f) {
        {
            let _e62 = openpbr_thin_film_and_base_reflectance(idoth_1, refl_trans_coeff_1.thin_film_exterior_ior, refl_trans_coeff_1.thin_film_ior, refl_trans_coeff_1.thin_film_interior_ior, EnableDispersion, refl_trans_coeff_1.f0_for_metal, refl_trans_coeff_1.f82_tint_for_metal, ((EnableTranslucency && any((refl_trans_coeff_1.scale_for_reflection_for_transparent_part > vec3(0f)))) || any((refl_trans_coeff_1.scale_for_reflection_for_opaque_part > vec3(0f)))), (EnableMetallic && (refl_trans_coeff_1.metal_amount > 0f)), refl_trans_coeff_1.thin_film_thickness_nm, refl_trans_coeff_1.rgb_wavelengths_nm);
            thin_film_results = _e62;
            if EnableTranslucency {
                let _e64 = thin_film_refl_coeff;
                let _e66 = thin_film_results;
                thin_film_refl_coeff = (_e64 + (refl_trans_coeff_1.scale_for_reflection_for_transparent_part * _e66.reflectance_dielectric));
            }
            let _e70 = thin_film_refl_coeff;
            let _e72 = thin_film_results;
            thin_film_refl_coeff = (_e70 + (refl_trans_coeff_1.scale_for_reflection_for_opaque_part * _e72.reflectance_dielectric));
            if EnableMetallic {
                let _e76 = thin_film_refl_coeff;
                let _e78 = thin_film_results;
                thin_film_refl_coeff = (_e76 + (refl_trans_coeff_1.metal_amount * _e78.reflectance_metal));
            }
        }
    }
    let _e82 = standard_refl_coeff;
    let _e83 = thin_film_refl_coeff;
    let _e84 = thin_film_presence;
    refl_coeff = mix(_e82, _e83, vec3(_e84));
    if EnableThinWall {
        let _e88 = refl_coeff;
        local_15 = (_e88 + refl_trans_coeff_1.thin_wall_constant_reflection_albedo);
    } else {
        let _e91 = refl_coeff;
        local_15 = _e91;
    }
    let _e93 = local_15;
    thin_wall_aware_refl_coeff = _e93;
    let _e95 = thin_wall_aware_refl_coeff;
    return _e95;
}

fn openpbr_transmission_coefficient(refl_trans_coeff_2: OpenPBR_ComprehensiveReflectionTransmissionCoefficient, idoth_2: f32) -> vec3<f32> {
    var standard_trans_coeff: vec3<f32> = vec3(0f);
    var thin_film_trans_coeff: vec3<f32> = vec3(0f);
    var thin_film_presence_1: f32;
    var thin_film_results_1: OpenPBR_ThinFilmResults;
    var trans_coeff: vec3<f32>;

    let _e10 = openpbr_compute_thin_film_presence(refl_trans_coeff_2, idoth_2);
    thin_film_presence_1 = _e10;
    let _e12 = thin_film_presence_1;
    if (_e12 < 1f) {
        {
            if EnableTranslucency {
                let _e15 = standard_trans_coeff;
                let _e20 = openpbr_fresnel_rgb(refl_trans_coeff_2.eta_t_over_eta_i_for_transparent_part, idoth_2, EnableDispersion);
                standard_trans_coeff = (_e15 + (refl_trans_coeff_2.transmission * (vec3(1f) - _e20)));
            }
        }
    }
    let _e24 = thin_film_presence_1;
    if (_e24 > 0f) {
        {
            let _e41 = openpbr_thin_film_and_base_reflectance(idoth_2, refl_trans_coeff_2.thin_film_exterior_ior, refl_trans_coeff_2.thin_film_ior, refl_trans_coeff_2.thin_film_interior_ior, EnableDispersion, refl_trans_coeff_2.f0_for_metal, refl_trans_coeff_2.f82_tint_for_metal, (EnableTranslucency && any((refl_trans_coeff_2.scale_for_reflection_for_transparent_part > vec3(0f)))), false, refl_trans_coeff_2.thin_film_thickness_nm, refl_trans_coeff_2.rgb_wavelengths_nm);
            thin_film_results_1 = _e41;
            if EnableTranslucency {
                let _e43 = thin_film_trans_coeff;
                let _e47 = thin_film_results_1;
                thin_film_trans_coeff = (_e43 + (refl_trans_coeff_2.transmission * (vec3(1f) - _e47.reflectance_dielectric)));
            }
        }
    }
    let _e52 = standard_trans_coeff;
    let _e53 = thin_film_trans_coeff;
    let _e54 = thin_film_presence_1;
    trans_coeff = mix(_e52, _e53, vec3(_e54));
    let _e58 = trans_coeff;
    return _e58;
}

fn openpbr_all_coefficients(refl_trans_coeff_3: OpenPBR_ComprehensiveReflectionTransmissionCoefficient, idoth_3: f32) -> OpenPBR_AllCoefficients {
    var standard_refl_coeff_1: vec3<f32> = vec3(0f);
    var standard_trans_coeff_1: vec3<f32> = vec3(0f);
    var thin_film_refl_coeff_1: vec3<f32> = vec3(0f);
    var thin_film_trans_coeff_1: vec3<f32> = vec3(0f);
    var thin_film_presence_2: f32;
    var fresnel_for_transparent_part: vec3<f32>;
    var thin_film_results_2: OpenPBR_ThinFilmResults;
    var refl_coeff_1: vec3<f32>;
    var trans_coeff_1: vec3<f32>;
    var local_16: vec3<f32>;
    var thin_wall_aware_refl_coeff_1: vec3<f32>;

    let _e18 = openpbr_compute_thin_film_presence(refl_trans_coeff_3, idoth_3);
    thin_film_presence_2 = _e18;
    let _e20 = thin_film_presence_2;
    if (_e20 < 1f) {
        {
            if EnableTranslucency {
                {
                    let _e24 = openpbr_fresnel_rgb(refl_trans_coeff_3.eta_t_over_eta_i_for_transparent_part, idoth_3, EnableDispersion);
                    fresnel_for_transparent_part = _e24;
                    let _e26 = standard_refl_coeff_1;
                    let _e28 = fresnel_for_transparent_part;
                    standard_refl_coeff_1 = (_e26 + (refl_trans_coeff_3.scale_for_reflection_for_transparent_part * _e28));
                    let _e31 = standard_trans_coeff_1;
                    let _e35 = fresnel_for_transparent_part;
                    standard_trans_coeff_1 = (_e31 + (refl_trans_coeff_3.transmission * (vec3(1f) - _e35)));
                }
            }
            let _e39 = standard_refl_coeff_1;
            let _e42 = openpbr_fresnel_rgb(refl_trans_coeff_3.eta_t_over_eta_i_for_opaque_part, idoth_3, EnableDispersion);
            standard_refl_coeff_1 = (_e39 + (refl_trans_coeff_3.scale_for_reflection_for_opaque_part * _e42));
            if EnableMetallic {
                let _e45 = standard_refl_coeff_1;
                let _e49 = openpbr_metal_schlick_with_f82_tint(refl_trans_coeff_3.f0_for_metal, refl_trans_coeff_3.f82_tint_for_metal, idoth_3);
                standard_refl_coeff_1 = (_e45 + (refl_trans_coeff_3.metal_amount * _e49));
            }
        }
    }
    let _e52 = thin_film_presence_2;
    if (_e52 > 0f) {
        {
            let _e78 = openpbr_thin_film_and_base_reflectance(idoth_3, refl_trans_coeff_3.thin_film_exterior_ior, refl_trans_coeff_3.thin_film_ior, refl_trans_coeff_3.thin_film_interior_ior, EnableDispersion, refl_trans_coeff_3.f0_for_metal, refl_trans_coeff_3.f82_tint_for_metal, ((EnableTranslucency && any((refl_trans_coeff_3.scale_for_reflection_for_transparent_part > vec3(0f)))) || any((refl_trans_coeff_3.scale_for_reflection_for_opaque_part > vec3(0f)))), (EnableMetallic && (refl_trans_coeff_3.metal_amount > 0f)), refl_trans_coeff_3.thin_film_thickness_nm, refl_trans_coeff_3.rgb_wavelengths_nm);
            thin_film_results_2 = _e78;
            if EnableTranslucency {
                {
                    let _e80 = thin_film_refl_coeff_1;
                    let _e82 = thin_film_results_2;
                    thin_film_refl_coeff_1 = (_e80 + (refl_trans_coeff_3.scale_for_reflection_for_transparent_part * _e82.reflectance_dielectric));
                    let _e86 = thin_film_trans_coeff_1;
                    let _e90 = thin_film_results_2;
                    thin_film_trans_coeff_1 = (_e86 + (refl_trans_coeff_3.transmission * (vec3(1f) - _e90.reflectance_dielectric)));
                }
            }
            let _e95 = thin_film_refl_coeff_1;
            let _e97 = thin_film_results_2;
            thin_film_refl_coeff_1 = (_e95 + (refl_trans_coeff_3.scale_for_reflection_for_opaque_part * _e97.reflectance_dielectric));
            if EnableMetallic {
                let _e101 = thin_film_refl_coeff_1;
                let _e103 = thin_film_results_2;
                thin_film_refl_coeff_1 = (_e101 + (refl_trans_coeff_3.metal_amount * _e103.reflectance_metal));
            }
        }
    }
    let _e107 = standard_refl_coeff_1;
    let _e108 = thin_film_refl_coeff_1;
    let _e109 = thin_film_presence_2;
    refl_coeff_1 = mix(_e107, _e108, vec3(_e109));
    let _e113 = standard_trans_coeff_1;
    let _e114 = thin_film_trans_coeff_1;
    let _e115 = thin_film_presence_2;
    trans_coeff_1 = mix(_e113, _e114, vec3(_e115));
    if EnableThinWall {
        let _e119 = refl_coeff_1;
        local_16 = (_e119 + refl_trans_coeff_3.thin_wall_constant_reflection_albedo);
    } else {
        let _e122 = refl_coeff_1;
        local_16 = _e122;
    }
    let _e124 = local_16;
    thin_wall_aware_refl_coeff_1 = _e124;
    let _e126 = thin_wall_aware_refl_coeff_1;
    let _e127 = trans_coeff_1;
    return OpenPBR_AllCoefficients(_e126, _e127);
}

fn openpbr_reflection_probability(refl_trans_coeff_4: OpenPBR_ComprehensiveReflectionTransmissionCoefficient, path_throughput_1: vec3<f32>, idoth_4: f32) -> f32 {
    var coefficients: OpenPBR_AllCoefficients;
    var reflection_coefficient_max: f32;
    var transmission_coefficient_max: f32;

    if !(EnableTranslucency) {
        return 1f;
    }
    let _e6 = openpbr_all_coefficients(refl_trans_coeff_4, idoth_4);
    coefficients = _e6;
    let _e8 = coefficients;
    let _e10 = openpbr_max_component_of_throughput_weighted_color(path_throughput_1, _e8.reflection_coefficient);
    reflection_coefficient_max = _e10;
    let _e12 = coefficients;
    let _e14 = openpbr_max_component_of_throughput_weighted_color(path_throughput_1, _e12.transmission_coefficient);
    transmission_coefficient_max = _e14;
    let _e16 = reflection_coefficient_max;
    let _e17 = reflection_coefficient_max;
    let _e18 = transmission_coefficient_max;
    let _e21 = openpbr_safe_divide(_e16, (_e17 + _e18), 0f);
    return _e21;
}

fn openpbr_transmission_probability(refl_trans_coeff_5: OpenPBR_ComprehensiveReflectionTransmissionCoefficient, path_throughput_2: vec3<f32>, idoth_5: f32) -> f32 {
    var coefficients_1: OpenPBR_AllCoefficients;
    var reflection_coefficient_max_1: f32;
    var transmission_coefficient_max_1: f32;

    if !(EnableTranslucency) {
        return 0f;
    }
    let _e6 = openpbr_all_coefficients(refl_trans_coeff_5, idoth_5);
    coefficients_1 = _e6;
    let _e8 = coefficients_1;
    let _e10 = openpbr_max_component_of_throughput_weighted_color(path_throughput_2, _e8.reflection_coefficient);
    reflection_coefficient_max_1 = _e10;
    let _e12 = coefficients_1;
    let _e14 = openpbr_max_component_of_throughput_weighted_color(path_throughput_2, _e12.transmission_coefficient);
    transmission_coefficient_max_1 = _e14;
    let _e16 = transmission_coefficient_max_1;
    let _e17 = reflection_coefficient_max_1;
    let _e18 = transmission_coefficient_max_1;
    let _e21 = openpbr_safe_divide(_e16, (_e17 + _e18), 0f);
    return _e21;
}

fn openpbr_all_coefficients_and_probabilities(refl_trans_coeff_6: OpenPBR_ComprehensiveReflectionTransmissionCoefficient, path_throughput_3: vec3<f32>, idoth_6: f32) -> OpenPBR_AllCoefficientsAndProbabilities {
    var coefficients_2: OpenPBR_AllCoefficients;
    var reflection_coefficient_max_2: f32;
    var transmission_coefficient_max_2: f32;
    var coefficient_max_sum: f32;
    var local_17: f32;
    var local_18: f32;

    let _e4 = openpbr_all_coefficients(refl_trans_coeff_6, idoth_6);
    coefficients_2 = _e4;
    let _e6 = coefficients_2;
    let _e8 = openpbr_max_component_of_throughput_weighted_color(path_throughput_3, _e6.reflection_coefficient);
    reflection_coefficient_max_2 = _e8;
    let _e10 = coefficients_2;
    let _e12 = openpbr_max_component_of_throughput_weighted_color(path_throughput_3, _e10.transmission_coefficient);
    transmission_coefficient_max_2 = _e12;
    let _e14 = reflection_coefficient_max_2;
    let _e15 = transmission_coefficient_max_2;
    coefficient_max_sum = (_e14 + _e15);
    let _e18 = coefficients_2;
    let _e20 = coefficients_2;
    if EnableTranslucency {
        let _e22 = reflection_coefficient_max_2;
        let _e23 = coefficient_max_sum;
        let _e25 = openpbr_safe_divide(_e22, _e23, 0f);
        local_17 = _e25;
    } else {
        local_17 = 1f;
    }
    let _e28 = local_17;
    if EnableTranslucency {
        let _e29 = transmission_coefficient_max_2;
        let _e30 = coefficient_max_sum;
        let _e32 = openpbr_safe_divide(_e29, _e30, 0f);
        local_18 = _e32;
    } else {
        local_18 = 0f;
    }
    let _e35 = local_18;
    return OpenPBR_AllCoefficientsAndProbabilities(_e18.reflection_coefficient, _e20.transmission_coefficient, _e28, _e35);
}

fn openpbr_estimate_weight(refl_trans_coeff_7: OpenPBR_ComprehensiveReflectionTransmissionCoefficient, path_throughput_4: vec3<f32>, idotn: f32) -> f32 {
    var coefficients_3: OpenPBR_AllCoefficients;
    var coefficients_sum: vec3<f32>;

    let _e3 = openpbr_all_coefficients(refl_trans_coeff_7, idotn);
    coefficients_3 = _e3;
    let _e5 = coefficients_3;
    let _e7 = coefficients_3;
    coefficients_sum = (_e5.reflection_coefficient + _e7.transmission_coefficient);
    let _e11 = coefficients_sum;
    let _e12 = openpbr_max_component_of_throughput_weighted_color(path_throughput_4, _e11);
    return _e12;
}

fn openpbr_estimate_weight_when_applied_to_ggx_microfacet_distribution(refl_trans_coeff_8: OpenPBR_ComprehensiveReflectionTransmissionCoefficient, path_throughput_5: vec3<f32>, idotn_1: f32, isotropic_alpha_1: f32) -> f32 {
    let _e3 = openpbr_estimate_weight(refl_trans_coeff_8, path_throughput_5, idotn_1);
    return _e3;
}

fn openpbr_sample_ggx_smith_vndf(microfacet_distr: OpenPBR_AnisotropicGGXSmithVNDFMicrofacetDistribution, view_direction: vec3<f32>, normal_ff: vec3<f32>, rand_2: vec2<f32>) -> vec3<f32> {
    var half_vector_local: vec3<f32>;

    let _e5 = openpbr_world_to_local(microfacet_distr.basis_ff, view_direction);
    let _e6 = openpbr_sample_aniso_ggx_smith_vndf(microfacet_distr.alpha, _e5, rand_2);
    half_vector_local = _e6;
    loop {
        {
        }
        if true {
            break;
        }
    }
    let _e10 = half_vector_local;
    let _e11 = openpbr_local_to_world(microfacet_distr.basis_ff, _e10);
    return _e11;
}

fn openpbr_eval_ggx(microfacet_distr_1: OpenPBR_AnisotropicGGXSmithVNDFMicrofacetDistribution, half_vector: vec3<f32>, normal_ff_1: vec3<f32>) -> f32 {
    let _e3 = openpbr_world_to_local(microfacet_distr_1.basis_ff, half_vector);
    let _e5 = openpbr_eval_aniso_ggx(_e3, microfacet_distr_1.alpha);
    return _e5;
}

fn openpbr_eval_smith_g1_(microfacet_distr_2: OpenPBR_AnisotropicGGXSmithVNDFMicrofacetDistribution, view_direction_or_light_direction: vec3<f32>, iodotn: f32) -> f32 {
    var iodotn_1: f32;

    iodotn_1 = iodotn;
    let _e5 = openpbr_world_to_local(microfacet_distr_2.basis_ff, view_direction_or_light_direction);
    let _e7 = openpbr_eval_aniso_smith_g1_(_e5, microfacet_distr_2.alpha);
    return _e7;
}

fn openpbr_eval_smith_g2_(microfacet_distr_3: OpenPBR_AnisotropicGGXSmithVNDFMicrofacetDistribution, view_direction_1: vec3<f32>, light_direction_1: vec3<f32>, idotn_2: f32, odotn: f32) -> f32 {
    var idotn_3: f32;
    var odotn_1: f32;

    idotn_3 = idotn_2;
    odotn_1 = odotn;
    let _e8 = openpbr_world_to_local(microfacet_distr_3.basis_ff, view_direction_1);
    let _e10 = openpbr_world_to_local(microfacet_distr_3.basis_ff, light_direction_1);
    let _e12 = openpbr_eval_aniso_smith_g2_(_e8, _e10, microfacet_distr_3.alpha);
    return _e12;
}

fn openpbr_get_isotropic_alpha(microfacet_distr_4: OpenPBR_AnisotropicGGXSmithVNDFMicrofacetDistribution) -> f32 {
    return microfacet_distr_4.isotropic_alpha;
}

fn openpbr_channel_probabilities(lobe: OpenPBR_ComprehensiveMicrofacetReflectionTransmissionLobe) -> vec3<f32> {
    let _e3 = openpbr_sum(lobe.path_throughput);
    return (lobe.path_throughput / vec3(_e3));
}

fn openpbr_validate_half_vector_for_transmission(lobe_1: OpenPBR_ComprehensiveMicrofacetReflectionTransmissionLobe, half_vector_1: vec3<f32>) -> bool {
    return (((lobe_1.eta_t_over_eta_i.x >= 1f) && (dot(lobe_1.normal_ff, half_vector_1) > 0f)) || ((lobe_1.eta_t_over_eta_i.x < 1f) && (dot(lobe_1.normal_ff, half_vector_1) < 0f)));
}

fn openpbr_initialize_lobe(lobe_2: ptr<function, OpenPBR_ComprehensiveMicrofacetReflectionTransmissionLobe>, normal_ff_2: vec3<f32>, microfacet_distr_5: OpenPBR_AnisotropicGGXSmithVNDFMicrofacetDistribution, refl_trans_coeff_9: OpenPBR_ComprehensiveReflectionTransmissionCoefficient, eta_t_over_eta_i_7: vec3<f32>, path_throughput_6: vec3<f32>) {
    loop {
        {
        }
        if true {
            break;
        }
    }
    (*lobe_2) = OpenPBR_ComprehensiveMicrofacetReflectionTransmissionLobe(normal_ff_2, microfacet_distr_5, refl_trans_coeff_9, eta_t_over_eta_i_7, path_throughput_6);
    return;
}

fn openpbr_calculate_lobe_value(lobe_3: OpenPBR_ComprehensiveMicrofacetReflectionTransmissionLobe, view_direction_2: vec3<f32>, light_direction_2: vec3<f32>) -> OpenPBR_DiffuseSpecular {
    var idotn_4: f32;
    var odotn_2: f32;
    var half_vector_2: vec3<f32>;
    var idoth_7: f32;
    var D: f32;
    var other_terms: f32;
    var F: vec3<f32>;
    var D_other_terms_F: vec3<f32>;
    var G: f32;
    var D_other_terms_F_1: vec3<f32>;
    var channel: i32 = 0i;
    var half_vector_3: vec3<f32>;
    var idoth_8: f32;
    var odoth: f32;
    var D_1: f32;
    var other_terms_1: f32;
    var F_1: f32;
    var G_1: f32;
    var half_vector_4: vec3<f32>;
    var idoth_9: f32;
    var odoth_1: f32;
    var D_2: f32;
    var other_terms_2: f32;
    var F_2: vec3<f32>;
    var D_other_terms_F_2: vec3<f32>;
    var G_2: f32;

    idotn_4 = dot(lobe_3.normal_ff, view_direction_2);
    odotn_2 = dot(lobe_3.normal_ff, light_direction_2);
    let _e12 = idotn_4;
    let _e13 = odotn_2;
    if ((_e12 * _e13) > 0f) {
        {
            let _e18 = openpbr_fast_normalize_1((view_direction_2 + light_direction_2));
            half_vector_2 = _e18;
            let _e20 = half_vector_2;
            idoth_7 = dot(view_direction_2, _e20);
            let _e24 = half_vector_2;
            let _e26 = openpbr_eval_ggx(lobe_3.microfacet_distr, _e24, lobe_3.normal_ff);
            D = _e26;
            let _e30 = idotn_4;
            other_terms = (1f / (4f * _e30));
            let _e35 = idoth_7;
            let _e37 = openpbr_reflection_coefficient(lobe_3.refl_trans_coeff, abs(_e35));
            F = _e37;
            let _e39 = D;
            let _e40 = other_terms;
            let _e42 = F;
            D_other_terms_F = ((_e39 * _e40) * _e42);
            let _e46 = idotn_4;
            let _e47 = odotn_2;
            let _e48 = openpbr_eval_smith_g2_(lobe_3.microfacet_distr, view_direction_2, light_direction_2, _e46, _e47);
            G = _e48;
            let _e50 = G;
            let _e51 = D_other_terms_F;
            let _e53 = openpbr_make_diffuse_specular_from_specular((_e50 * _e51));
            return _e53;
        }
    } else {
        let _e54 = idotn_4;
        let _e55 = odotn_2;
        if (EnableTranslucency && ((_e54 * _e55) < 0f)) {
            {
                if EnableDispersion {
                    {
                        loop {
                            let _e63 = channel;
                            if !((_e63 < OpenPBR_NumRgbChannels)) {
                                break;
                            }
                            {
                                let _e69 = channel;
                                let _e74 = openpbr_fast_normalize_1((view_direction_2 + (light_direction_2 * lobe_3.eta_t_over_eta_i[_e69])));
                                half_vector_3 = -(_e74);
                                let _e77 = half_vector_3;
                                let _e78 = openpbr_validate_half_vector_for_transmission(lobe_3, _e77);
                                if !(_e78) {
                                    {
                                        let _e80 = channel;
                                        D_other_terms_F_1[_e80] = 0f;
                                        continue;
                                    }
                                }
                                let _e83 = half_vector_3;
                                idoth_8 = dot(view_direction_2, _e83);
                                let _e86 = half_vector_3;
                                odoth = dot(light_direction_2, _e86);
                                let _e89 = idoth_8;
                                let _e90 = odoth;
                                if ((_e89 * _e90) >= 0f) {
                                    {
                                        let _e94 = channel;
                                        D_other_terms_F_1[_e94] = 0f;
                                        continue;
                                    }
                                }
                                let _e98 = half_vector_3;
                                let _e100 = openpbr_eval_ggx(lobe_3.microfacet_distr, _e98, lobe_3.normal_ff);
                                D_1 = _e100;
                                let _e102 = channel;
                                let _e105 = openpbr_square(lobe_3.eta_t_over_eta_i[_e102]);
                                let _e106 = idoth_8;
                                let _e109 = odoth;
                                let _e112 = idoth_8;
                                let _e113 = channel;
                                let _e116 = odoth;
                                let _e119 = openpbr_square((_e112 + (lobe_3.eta_t_over_eta_i[_e113] * _e116)));
                                let _e120 = idotn_4;
                                other_terms_1 = (((_e105 * abs(_e106)) * abs(_e109)) / (_e119 * _e120));
                                let _e124 = channel;
                                let _e126 = idoth_8;
                                let _e128 = openpbr_transmission_coefficient(lobe_3.refl_trans_coeff, abs(_e126));
                                F_1 = _e128[_e124];
                                let _e131 = channel;
                                let _e133 = D_1;
                                let _e134 = other_terms_1;
                                let _e136 = F_1;
                                D_other_terms_F_1[_e131] = ((_e133 * _e134) * _e136);
                            }
                            continuing {
                                let _e66 = channel;
                                channel = (_e66 + 1i);
                            }
                        }
                        let _e139 = idotn_4;
                        let _e140 = odotn_2;
                        let _e141 = openpbr_eval_smith_g2_(lobe_3.microfacet_distr, view_direction_2, light_direction_2, _e139, _e140);
                        G_1 = _e141;
                        let _e143 = G_1;
                        let _e144 = D_other_terms_F_1;
                        let _e146 = openpbr_make_diffuse_specular_from_specular((_e143 * _e144));
                        return _e146;
                    }
                } else {
                    {
                        let _e151 = openpbr_fast_normalize_1((view_direction_2 + (light_direction_2 * lobe_3.eta_t_over_eta_i.x)));
                        half_vector_4 = -(_e151);
                        let _e154 = half_vector_4;
                        let _e155 = openpbr_validate_half_vector_for_transmission(lobe_3, _e154);
                        if !(_e155) {
                            let _e157 = openpbr_make_zero_diffuse_specular();
                            return _e157;
                        }
                        let _e158 = half_vector_4;
                        idoth_9 = dot(view_direction_2, _e158);
                        let _e161 = half_vector_4;
                        odoth_1 = dot(light_direction_2, _e161);
                        let _e164 = idoth_9;
                        let _e165 = odoth_1;
                        if ((_e164 * _e165) >= 0f) {
                            let _e169 = openpbr_make_zero_diffuse_specular();
                            return _e169;
                        }
                        let _e171 = half_vector_4;
                        let _e173 = openpbr_eval_ggx(lobe_3.microfacet_distr, _e171, lobe_3.normal_ff);
                        D_2 = _e173;
                        let _e177 = openpbr_square(lobe_3.eta_t_over_eta_i.x);
                        let _e178 = idoth_9;
                        let _e181 = odoth_1;
                        let _e184 = idoth_9;
                        let _e187 = odoth_1;
                        let _e190 = openpbr_square((_e184 + (lobe_3.eta_t_over_eta_i.x * _e187)));
                        let _e191 = idotn_4;
                        other_terms_2 = (((_e177 * abs(_e178)) * abs(_e181)) / (_e190 * _e191));
                        let _e196 = idoth_9;
                        let _e198 = openpbr_transmission_coefficient(lobe_3.refl_trans_coeff, abs(_e196));
                        F_2 = _e198;
                        let _e200 = D_2;
                        let _e201 = other_terms_2;
                        let _e203 = F_2;
                        D_other_terms_F_2 = ((_e200 * _e201) * _e203);
                        let _e207 = idotn_4;
                        let _e208 = odotn_2;
                        let _e209 = openpbr_eval_smith_g2_(lobe_3.microfacet_distr, view_direction_2, light_direction_2, _e207, _e208);
                        G_2 = _e209;
                        let _e211 = G_2;
                        let _e212 = D_other_terms_F_2;
                        let _e214 = openpbr_make_diffuse_specular_from_specular((_e211 * _e212));
                        return _e214;
                    }
                }
            }
        } else {
            let _e215 = openpbr_make_zero_diffuse_specular();
            return _e215;
        }
    }
}

fn openpbr_calculate_lobe_pdf(lobe_4: OpenPBR_ComprehensiveMicrofacetReflectionTransmissionLobe, view_direction_3: vec3<f32>, light_direction_3: vec3<f32>) -> f32 {
    var idotn_5: f32;
    var odotn_3: f32;
    var half_vector_5: vec3<f32>;
    var idoth_10: f32;
    var D_3: f32;
    var other_terms_3: f32;
    var F_prob: f32;
    var F_prob_D_other_terms: f32;
    var G_masking: f32;
    var F_prob_D_other_terms_1: vec3<f32>;
    var channel_1: i32 = 0i;
    var half_vector_6: vec3<f32>;
    var idoth_11: f32;
    var odoth_2: f32;
    var D_4: f32;
    var other_terms_4: f32;
    var F_prob_1: f32;
    var G_masking_1: f32;
    var half_vector_7: vec3<f32>;
    var idoth_12: f32;
    var odoth_3: f32;
    var D_5: f32;
    var other_terms_5: f32;
    var F_prob_2: f32;
    var F_prob_D_other_terms_2: f32;
    var G_masking_2: f32;

    idotn_5 = dot(lobe_4.normal_ff, view_direction_3);
    odotn_3 = dot(lobe_4.normal_ff, light_direction_3);
    let _e12 = idotn_5;
    let _e13 = odotn_3;
    if ((_e12 * _e13) > 0f) {
        {
            let _e18 = openpbr_fast_normalize_1((view_direction_3 + light_direction_3));
            half_vector_5 = _e18;
            let _e20 = half_vector_5;
            idoth_10 = dot(view_direction_3, _e20);
            let _e24 = half_vector_5;
            let _e26 = openpbr_eval_ggx(lobe_4.microfacet_distr, _e24, lobe_4.normal_ff);
            D_3 = _e26;
            let _e30 = idotn_5;
            other_terms_3 = (1f / (4f * _e30));
            let _e36 = idoth_10;
            let _e38 = openpbr_reflection_probability(lobe_4.refl_trans_coeff, lobe_4.path_throughput, abs(_e36));
            F_prob = _e38;
            let _e40 = F_prob;
            let _e41 = D_3;
            let _e43 = other_terms_3;
            F_prob_D_other_terms = ((_e40 * _e41) * _e43);
            let _e47 = idotn_5;
            let _e48 = openpbr_eval_smith_g1_(lobe_4.microfacet_distr, view_direction_3, _e47);
            G_masking = _e48;
            let _e50 = G_masking;
            let _e51 = F_prob_D_other_terms;
            return (_e50 * _e51);
        }
    } else {
        let _e53 = idotn_5;
        let _e54 = odotn_3;
        if (EnableTranslucency && ((_e53 * _e54) < 0f)) {
            {
                if EnableDispersion {
                    {
                        loop {
                            let _e62 = channel_1;
                            if !((_e62 < OpenPBR_NumRgbChannels)) {
                                break;
                            }
                            {
                                let _e68 = channel_1;
                                let _e73 = openpbr_fast_normalize_1((view_direction_3 + (light_direction_3 * lobe_4.eta_t_over_eta_i[_e68])));
                                half_vector_6 = -(_e73);
                                let _e76 = half_vector_6;
                                let _e77 = openpbr_validate_half_vector_for_transmission(lobe_4, _e76);
                                if !(_e77) {
                                    {
                                        let _e79 = channel_1;
                                        F_prob_D_other_terms_1[_e79] = 0f;
                                        continue;
                                    }
                                }
                                let _e82 = half_vector_6;
                                idoth_11 = dot(view_direction_3, _e82);
                                let _e85 = half_vector_6;
                                odoth_2 = dot(light_direction_3, _e85);
                                let _e88 = idoth_11;
                                let _e89 = odoth_2;
                                if ((_e88 * _e89) >= 0f) {
                                    {
                                        let _e93 = channel_1;
                                        F_prob_D_other_terms_1[_e93] = 0f;
                                        continue;
                                    }
                                }
                                let _e97 = half_vector_6;
                                let _e99 = openpbr_eval_ggx(lobe_4.microfacet_distr, _e97, lobe_4.normal_ff);
                                D_4 = _e99;
                                let _e101 = channel_1;
                                let _e104 = openpbr_square(lobe_4.eta_t_over_eta_i[_e101]);
                                let _e105 = idoth_11;
                                let _e108 = odoth_2;
                                let _e111 = idoth_11;
                                let _e112 = channel_1;
                                let _e115 = odoth_2;
                                let _e118 = openpbr_square((_e111 + (lobe_4.eta_t_over_eta_i[_e112] * _e115)));
                                let _e119 = idotn_5;
                                other_terms_4 = (((_e104 * abs(_e105)) * abs(_e108)) / (_e118 * _e119));
                                let _e125 = idoth_11;
                                let _e127 = openpbr_transmission_probability(lobe_4.refl_trans_coeff, lobe_4.path_throughput, abs(_e125));
                                F_prob_1 = _e127;
                                let _e129 = channel_1;
                                let _e131 = F_prob_1;
                                let _e132 = D_4;
                                let _e134 = other_terms_4;
                                F_prob_D_other_terms_1[_e129] = ((_e131 * _e132) * _e134);
                            }
                            continuing {
                                let _e65 = channel_1;
                                channel_1 = (_e65 + 1i);
                            }
                        }
                        let _e137 = idotn_5;
                        let _e138 = openpbr_eval_smith_g1_(lobe_4.microfacet_distr, view_direction_3, _e137);
                        G_masking_1 = _e138;
                        let _e140 = G_masking_1;
                        let _e141 = F_prob_D_other_terms_1;
                        let _e142 = openpbr_channel_probabilities(lobe_4);
                        return (_e140 * dot(_e141, _e142));
                    }
                } else {
                    {
                        let _e149 = openpbr_fast_normalize_1((view_direction_3 + (light_direction_3 * lobe_4.eta_t_over_eta_i.x)));
                        half_vector_7 = -(_e149);
                        let _e152 = half_vector_7;
                        let _e153 = openpbr_validate_half_vector_for_transmission(lobe_4, _e152);
                        if !(_e153) {
                            return 0f;
                        }
                        let _e156 = half_vector_7;
                        idoth_12 = dot(view_direction_3, _e156);
                        let _e159 = half_vector_7;
                        odoth_3 = dot(light_direction_3, _e159);
                        let _e162 = idoth_12;
                        let _e163 = odoth_3;
                        if ((_e162 * _e163) >= 0f) {
                            return 0f;
                        }
                        let _e169 = half_vector_7;
                        let _e171 = openpbr_eval_ggx(lobe_4.microfacet_distr, _e169, lobe_4.normal_ff);
                        D_5 = _e171;
                        let _e175 = openpbr_square(lobe_4.eta_t_over_eta_i.x);
                        let _e176 = idoth_12;
                        let _e179 = odoth_3;
                        let _e182 = idoth_12;
                        let _e185 = odoth_3;
                        let _e188 = openpbr_square((_e182 + (lobe_4.eta_t_over_eta_i.x * _e185)));
                        let _e189 = idotn_5;
                        other_terms_5 = (((_e175 * abs(_e176)) * abs(_e179)) / (_e188 * _e189));
                        let _e195 = idoth_12;
                        let _e197 = openpbr_transmission_probability(lobe_4.refl_trans_coeff, lobe_4.path_throughput, abs(_e195));
                        F_prob_2 = _e197;
                        let _e199 = F_prob_2;
                        let _e200 = D_5;
                        let _e202 = other_terms_5;
                        F_prob_D_other_terms_2 = ((_e199 * _e200) * _e202);
                        let _e206 = idotn_5;
                        let _e207 = openpbr_eval_smith_g1_(lobe_4.microfacet_distr, view_direction_3, _e206);
                        G_masking_2 = _e207;
                        let _e209 = G_masking_2;
                        let _e210 = F_prob_D_other_terms_2;
                        return (_e209 * _e210);
                    }
                }
            }
        } else {
            return 0f;
        }
    }
}

fn openpbr_sample_lobe(lobe_5: OpenPBR_ComprehensiveMicrofacetReflectionTransmissionLobe, rand_3: vec3<f32>, view_direction_4: vec3<f32>, light_direction_4: ptr<function, vec3<f32>>, weight_1: ptr<function, OpenPBR_DiffuseSpecular>, pdf_1: ptr<function, f32>, sampled_type_1: ptr<function, u32>) -> bool {
    var idotn_6: f32;
    var half_vector_8: vec3<f32>;
    var idoth_13: f32;
    var coeffs_and_probs: OpenPBR_AllCoefficientsAndProbabilities;
    var F_refl: vec3<f32>;
    var F_trans: vec3<f32>;
    var P_refl: f32;
    var P_trans: f32;
    var odotn_4: f32;
    var G_shadowing: f32;
    var D_6: f32;
    var G_masking_3: f32;
    var remapped_rand_z: f32;
    var selected_color_channel: i32;
    var color_channel_probabilities: vec3<f32>;
    var odotn_5: f32;
    var bsdf_cos: OpenPBR_DiffuseSpecular;
    var odotn_6: f32;
    var odoth_4: f32;
    var G_shadowing_1: f32;
    var D_7: f32;
    var G_masking_4: f32;

    idotn_6 = dot(view_direction_4, lobe_5.normal_ff);
    let _e15 = openpbr_sample_ggx_smith_vndf(lobe_5.microfacet_distr, view_direction_4, lobe_5.normal_ff, rand_3.xy);
    half_vector_8 = _e15;
    let _e17 = half_vector_8;
    idoth_13 = dot(view_direction_4, _e17);
    let _e20 = idoth_13;
    if (_e20 < 0f) {
        {
            openpbr_clear_lobe_sampling_output(light_direction_4, weight_1, pdf_1, sampled_type_1);
            return false;
        }
    }
    let _e26 = idoth_13;
    let _e27 = openpbr_all_coefficients_and_probabilities(lobe_5.refl_trans_coeff, lobe_5.path_throughput, _e26);
    coeffs_and_probs = _e27;
    let _e29 = coeffs_and_probs;
    F_refl = _e29.reflection_coefficient;
    let _e32 = coeffs_and_probs;
    F_trans = _e32.transmission_coefficient;
    let _e35 = coeffs_and_probs;
    P_refl = _e35.reflection_probability;
    let _e38 = coeffs_and_probs;
    P_trans = _e38.transmission_probability;
    let _e41 = P_refl;
    let _e42 = P_trans;
    if ((_e41 + _e42) == 0f) {
        {
            openpbr_clear_lobe_sampling_output(light_direction_4, weight_1, pdf_1, sampled_type_1);
            return false;
        }
    }
    let _e49 = P_refl;
    if (!(EnableTranslucency) || (rand_3.z < _e49)) {
        {
            let _e53 = half_vector_8;
            let _e56 = idoth_13;
            let _e59 = openpbr_fast_normalize_1((-(view_direction_4) + ((_e53 * 2f) * _e56)));
            (*light_direction_4) = _e59;
            let _e61 = (*light_direction_4);
            odotn_4 = dot(lobe_5.normal_ff, _e61);
            let _e64 = idotn_6;
            let _e65 = odotn_4;
            if ((_e64 * _e65) <= 0f) {
                {
                    openpbr_clear_lobe_sampling_output(light_direction_4, weight_1, pdf_1, sampled_type_1);
                    return false;
                }
            }
            let _e71 = (*light_direction_4);
            let _e72 = odotn_4;
            let _e73 = openpbr_eval_smith_g1_(lobe_5.microfacet_distr, _e71, _e72);
            G_shadowing = _e73;
            let _e75 = F_refl;
            let _e77 = P_refl;
            let _e80 = G_shadowing;
            let _e82 = openpbr_make_diffuse_specular_from_specular(((_e75 * (1f / _e77)) * _e80));
            (*weight_1) = _e82;
            let _e84 = half_vector_8;
            let _e86 = openpbr_eval_ggx(lobe_5.microfacet_distr, _e84, lobe_5.normal_ff);
            D_6 = _e86;
            let _e88 = D_6;
            if (_e88 <= 0f) {
                {
                    openpbr_clear_lobe_sampling_output(light_direction_4, weight_1, pdf_1, sampled_type_1);
                    return false;
                }
            }
            let _e93 = idotn_6;
            let _e94 = openpbr_eval_smith_g1_(lobe_5.microfacet_distr, view_direction_4, _e93);
            G_masking_3 = _e94;
            let _e96 = P_refl;
            let _e97 = D_6;
            let _e99 = G_masking_3;
            let _e102 = idotn_6;
            (*pdf_1) = (((_e96 * _e97) * _e99) / (4f * _e102));
            (*sampled_type_1) = 9u;
            return true;
        }
    } else {
        {
            if EnableDispersion {
                {
                    let _e108 = P_refl;
                    let _e110 = P_trans;
                    remapped_rand_z = ((rand_3.z - _e108) / _e110);
                    let _e114 = openpbr_channel_probabilities(lobe_5);
                    color_channel_probabilities = _e114;
                    let _e116 = remapped_rand_z;
                    let _e118 = color_channel_probabilities.x;
                    if (_e116 < _e118) {
                        selected_color_channel = 0i;
                    } else {
                        let _e121 = remapped_rand_z;
                        let _e123 = color_channel_probabilities.x;
                        let _e125 = color_channel_probabilities.y;
                        if (_e121 < (_e123 + _e125)) {
                            selected_color_channel = 1i;
                        } else {
                            selected_color_channel = 2i;
                        }
                    }
                    let _e130 = half_vector_8;
                    let _e131 = idoth_13;
                    let _e132 = selected_color_channel;
                    let _e135 = openpbr_refract(view_direction_4, _e130, _e131, lobe_5.eta_t_over_eta_i[_e132], light_direction_4);
                    if !(_e135) {
                        {
                            openpbr_clear_lobe_sampling_output(light_direction_4, weight_1, pdf_1, sampled_type_1);
                            return false;
                        }
                    }
                    let _e138 = (*light_direction_4);
                    odotn_5 = dot(_e138, lobe_5.normal_ff);
                    let _e142 = idotn_6;
                    let _e143 = odotn_5;
                    if ((_e142 * _e143) >= 0f) {
                        {
                            openpbr_clear_lobe_sampling_output(light_direction_4, weight_1, pdf_1, sampled_type_1);
                            return false;
                        }
                    }
                    let _e148 = (*light_direction_4);
                    let _e149 = openpbr_calculate_lobe_pdf(lobe_5, view_direction_4, _e148);
                    (*pdf_1) = _e149;
                    let _e150 = (*pdf_1);
                    if (_e150 == 0f) {
                        {
                            openpbr_clear_lobe_sampling_output(light_direction_4, weight_1, pdf_1, sampled_type_1);
                            return false;
                        }
                    }
                    let _e154 = (*light_direction_4);
                    let _e155 = openpbr_calculate_lobe_value(lobe_5, view_direction_4, _e154);
                    bsdf_cos = _e155;
                    let _e157 = bsdf_cos;
                    let _e159 = (*pdf_1);
                    let _e161 = openpbr_scale_diffuse_specular_1(_e157, (1f / _e159));
                    (*weight_1) = _e161;
                    (*sampled_type_1) = 10u;
                    return true;
                }
            } else {
                {
                    let _e164 = half_vector_8;
                    let _e165 = idoth_13;
                    let _e168 = openpbr_refract(view_direction_4, _e164, _e165, lobe_5.eta_t_over_eta_i.x, light_direction_4);
                    if !(_e168) {
                        {
                            openpbr_clear_lobe_sampling_output(light_direction_4, weight_1, pdf_1, sampled_type_1);
                            return false;
                        }
                    }
                    let _e171 = (*light_direction_4);
                    odotn_6 = dot(_e171, lobe_5.normal_ff);
                    let _e175 = idotn_6;
                    let _e176 = odotn_6;
                    if ((_e175 * _e176) >= 0f) {
                        {
                            openpbr_clear_lobe_sampling_output(light_direction_4, weight_1, pdf_1, sampled_type_1);
                            return false;
                        }
                    }
                    let _e181 = (*light_direction_4);
                    let _e182 = half_vector_8;
                    odoth_4 = dot(_e181, _e182);
                    let _e186 = (*light_direction_4);
                    let _e187 = odotn_6;
                    let _e188 = openpbr_eval_smith_g1_(lobe_5.microfacet_distr, _e186, _e187);
                    G_shadowing_1 = _e188;
                    let _e190 = F_trans;
                    let _e192 = P_trans;
                    let _e195 = G_shadowing_1;
                    let _e197 = openpbr_make_diffuse_specular_from_specular(((_e190 * (1f / _e192)) * _e195));
                    (*weight_1) = _e197;
                    let _e199 = half_vector_8;
                    let _e201 = openpbr_eval_ggx(lobe_5.microfacet_distr, _e199, lobe_5.normal_ff);
                    D_7 = _e201;
                    let _e203 = D_7;
                    if (_e203 <= 0f) {
                        {
                            openpbr_clear_lobe_sampling_output(light_direction_4, weight_1, pdf_1, sampled_type_1);
                            return false;
                        }
                    }
                    let _e208 = idotn_6;
                    let _e209 = openpbr_eval_smith_g1_(lobe_5.microfacet_distr, view_direction_4, _e208);
                    G_masking_4 = _e209;
                    let _e211 = P_trans;
                    let _e212 = D_7;
                    let _e214 = G_masking_4;
                    let _e218 = openpbr_square(lobe_5.eta_t_over_eta_i.x);
                    let _e220 = idoth_13;
                    let _e223 = odoth_4;
                    let _e226 = idoth_13;
                    let _e229 = odoth_4;
                    let _e232 = openpbr_square((_e226 + (lobe_5.eta_t_over_eta_i.x * _e229)));
                    let _e233 = idotn_6;
                    (*pdf_1) = ((((((_e211 * _e212) * _e214) * _e218) * abs(_e220)) * abs(_e223)) / (_e232 * _e233));
                    (*sampled_type_1) = 10u;
                    return true;
                }
            }
        }
    }
}

fn openpbr_estimate_lobe_contribution(lobe_6: OpenPBR_ComprehensiveMicrofacetReflectionTransmissionLobe, view_direction_5: vec3<f32>, path_throughput_7: vec3<f32>) -> f32 {
    var idotn_7: f32;

    idotn_7 = dot(view_direction_5, lobe_6.normal_ff);
    let _e7 = idotn_7;
    let _e9 = openpbr_get_isotropic_alpha(lobe_6.microfacet_distr);
    let _e10 = openpbr_estimate_weight_when_applied_to_ggx_microfacet_distribution(lobe_6.refl_trans_coeff, path_throughput_7, _e7, _e9);
    return _e10;
}

fn openpbr_ior_to_exact_index(ior: f32) -> f32 {
    var IorOne: f32 = 1f;
    var IorMaxMinusIorOne: f32;
    var InverseIorMaxMinusIorOne: f32;
    var HalfTableSize: i32 = 16i;
    var HalfTableSizeMinusOne: i32;
    var inverse_ior: f32;
    var fraction: f32;
    var fraction_1: f32;

    let _e4 = IorOne;
    IorMaxMinusIorOne = (OpenPBR_IorMax - _e4);
    let _e8 = IorMaxMinusIorOne;
    InverseIorMaxMinusIorOne = (1f / _e8);
    let _e13 = HalfTableSize;
    HalfTableSizeMinusOne = (_e13 - 1i);
    let _e17 = IorOne;
    if (ior < _e17) {
        {
            inverse_ior = (1f / ior);
            let _e22 = inverse_ior;
            let _e23 = IorOne;
            let _e25 = InverseIorMaxMinusIorOne;
            fraction = ((_e22 - _e23) * _e25);
            let _e28 = HalfTableSizeMinusOne;
            let _e29 = fraction;
            let _e30 = HalfTableSizeMinusOne;
            return (f32(_e28) - (_e29 * f32(_e30)));
        }
    } else {
        {
            let _e35 = IorOne;
            let _e37 = InverseIorMaxMinusIorOne;
            fraction_1 = ((ior - _e35) * _e37);
            let _e40 = HalfTableSize;
            let _e41 = fraction_1;
            let _e42 = HalfTableSizeMinusOne;
            return (f32(_e40) + (_e41 * f32(_e42)));
        }
    }
}

fn openpbr_alpha_to_exact_index(alpha_4: f32) -> f32 {
    var roughness: f32;
    var exact_index: f32;

    roughness = sqrt(alpha_4);
    let _e3 = roughness;
    exact_index = (_e3 * 31f);
    let _e7 = exact_index;
    return _e7;
}

fn openpbr_cos_theta_to_exact_index(cos_theta_1: f32) -> f32 {
    var exact_index_1: f32;

    exact_index_1 = (cos_theta_1 * 31f);
    let _e4 = exact_index_1;
    return _e4;
}

fn openpbr_remap_exact_index(exact_index_2: f32) -> f32 {
    var InverseTableSize: f32 = 0.03125f;
    var MinCoordinate: f32;
    var MaxCoordinate: f32;

    let _e4 = InverseTableSize;
    MinCoordinate = (0.5f * _e4);
    let _e8 = MinCoordinate;
    MaxCoordinate = (1f - _e8);
    let _e11 = MinCoordinate;
    let _e12 = InverseTableSize;
    let _e15 = MinCoordinate;
    let _e16 = MaxCoordinate;
    return clamp((_e11 + (exact_index_2 * _e12)), _e15, _e16);
}

fn openpbr_extrapolate_table_value_beyond_ior_max_if_needed(table_value: f32, ior_1: f32) -> f32 {
    var F0Max: f32;
    var F0ExtrapolationRange: f32;
    var InverseF0ExtrapolationRange: f32;
    var f0_4: f32;
    var progress_toward_zero: f32;

    if ((ior_1 > OpenPBR_IorMax) || (ior_1 < OpenPBR_InverseIorMax)) {
        {
            let _e7 = openpbr_f0_from_ior(OpenPBR_IorMax);
            F0Max = _e7;
            let _e10 = F0Max;
            F0ExtrapolationRange = (1f - _e10);
            let _e14 = F0ExtrapolationRange;
            InverseF0ExtrapolationRange = (1f / _e14);
            let _e17 = openpbr_f0_from_ior(ior_1);
            f0_4 = _e17;
            let _e19 = f0_4;
            let _e20 = F0Max;
            let _e22 = InverseF0ExtrapolationRange;
            progress_toward_zero = ((_e19 - _e20) * _e22);
            let _e26 = progress_toward_zero;
            return ((1f - _e26) * table_value);
        }
    } else {
        {
            return table_value;
        }
    }
}

fn openpbr_look_up_linear(lut_id: i32, exact_index_x: f32) -> f32 {
    var remapped_exact_index_x: f32;

    let _e2 = openpbr_remap_exact_index(exact_index_x);
    remapped_exact_index_x = _e2;
    let _e4 = remapped_exact_index_x;
    let _e7 = flat_table(lut_id, vec2<f32>(_e4, 0.5f));
    return _e7.x;
}

fn openpbr_look_up_bilinear(lut_id_1: i32, exact_index_x_1: f32, exact_index_y: f32) -> f32 {
    var remapped_exact_index_x_1: f32;
    var remapped_exact_index_y: f32;

    let _e3 = openpbr_remap_exact_index(exact_index_x_1);
    remapped_exact_index_x_1 = _e3;
    let _e5 = openpbr_remap_exact_index(exact_index_y);
    remapped_exact_index_y = _e5;
    let _e7 = remapped_exact_index_y;
    let _e8 = remapped_exact_index_x_1;
    let _e10 = flat_table(lut_id_1, vec2<f32>(_e7, _e8));
    return _e10.x;
}

fn openpbr_look_up_trilinear(lut_id_2: i32, exact_index_x_2: f32, exact_index_y_1: f32, exact_index_z: f32) -> f32 {
    var remapped_exact_index_x_2: f32;
    var remapped_exact_index_y_1: f32;
    var remapped_exact_index_z: f32;

    let _e4 = openpbr_remap_exact_index(exact_index_x_2);
    remapped_exact_index_x_2 = _e4;
    let _e6 = openpbr_remap_exact_index(exact_index_y_1);
    remapped_exact_index_y_1 = _e6;
    let _e8 = openpbr_remap_exact_index(exact_index_z);
    remapped_exact_index_z = _e8;
    let _e10 = remapped_exact_index_z;
    let _e11 = remapped_exact_index_y_1;
    let _e12 = remapped_exact_index_x_2;
    let _e14 = deep_table(lut_id_2, vec3<f32>(_e10, _e11, _e12));
    return _e14.x;
}

fn openpbr_look_up_ideal_dielectric_energy_complement(ior_2: f32, alpha_5: f32, cos_theta_2: f32) -> f32 {
    var exact_index_ior: f32;
    var exact_index_alpha: f32;
    var exact_index_cos_theta: f32;

    let _e3 = openpbr_ior_to_exact_index(ior_2);
    exact_index_ior = _e3;
    let _e5 = openpbr_alpha_to_exact_index(alpha_5);
    exact_index_alpha = _e5;
    let _e7 = openpbr_cos_theta_to_exact_index(cos_theta_2);
    exact_index_cos_theta = _e7;
    let _e10 = exact_index_ior;
    let _e11 = exact_index_alpha;
    let _e12 = exact_index_cos_theta;
    let _e13 = openpbr_look_up_trilinear(0i, _e10, _e11, _e12);
    return _e13;
}

fn openpbr_look_up_ideal_dielectric_average_energy_complement(ior_3: f32, alpha_6: f32) -> f32 {
    var exact_index_ior_1: f32;
    var exact_index_alpha_1: f32;

    let _e2 = openpbr_ior_to_exact_index(ior_3);
    exact_index_ior_1 = _e2;
    let _e4 = openpbr_alpha_to_exact_index(alpha_6);
    exact_index_alpha_1 = _e4;
    let _e7 = exact_index_ior_1;
    let _e8 = exact_index_alpha_1;
    let _e9 = openpbr_look_up_bilinear(1i, _e7, _e8);
    return _e9;
}

fn openpbr_look_up_ideal_dielectric_reflection_ratio(ior_4: f32, alpha_7: f32) -> f32 {
    var exact_index_ior_2: f32;
    var exact_index_alpha_2: f32;

    let _e2 = openpbr_ior_to_exact_index(ior_4);
    exact_index_ior_2 = _e2;
    let _e4 = openpbr_alpha_to_exact_index(alpha_7);
    exact_index_alpha_2 = _e4;
    let _e7 = exact_index_ior_2;
    let _e8 = exact_index_alpha_2;
    let _e9 = openpbr_look_up_bilinear(2i, _e7, _e8);
    return _e9;
}

fn openpbr_look_up_opaque_dielectric_energy_complement(ior_5: f32, alpha_8: f32, cos_theta_3: f32) -> f32 {
    var exact_index_ior_3: f32;
    var exact_index_alpha_3: f32;
    var exact_index_cos_theta_1: f32;
    var table_value_1: f32;

    let _e3 = openpbr_ior_to_exact_index(ior_5);
    exact_index_ior_3 = _e3;
    let _e5 = openpbr_alpha_to_exact_index(alpha_8);
    exact_index_alpha_3 = _e5;
    let _e7 = openpbr_cos_theta_to_exact_index(cos_theta_3);
    exact_index_cos_theta_1 = _e7;
    let _e10 = exact_index_ior_3;
    let _e11 = exact_index_alpha_3;
    let _e12 = exact_index_cos_theta_1;
    let _e13 = openpbr_look_up_trilinear(3i, _e10, _e11, _e12);
    table_value_1 = _e13;
    let _e15 = table_value_1;
    let _e16 = openpbr_extrapolate_table_value_beyond_ior_max_if_needed(_e15, ior_5);
    return _e16;
}

fn openpbr_look_up_opaque_dielectric_average_energy_complement(ior_6: f32, alpha_9: f32) -> f32 {
    var exact_index_ior_4: f32;
    var exact_index_alpha_4: f32;
    var table_value_2: f32;

    let _e2 = openpbr_ior_to_exact_index(ior_6);
    exact_index_ior_4 = _e2;
    let _e4 = openpbr_alpha_to_exact_index(alpha_9);
    exact_index_alpha_4 = _e4;
    let _e7 = exact_index_ior_4;
    let _e8 = exact_index_alpha_4;
    let _e9 = openpbr_look_up_bilinear(4i, _e7, _e8);
    table_value_2 = _e9;
    let _e11 = table_value_2;
    let _e12 = openpbr_extrapolate_table_value_beyond_ior_max_if_needed(_e11, ior_6);
    return _e12;
}

fn openpbr_look_up_ideal_metal_energy_complement(alpha_10: f32, cos_theta_4: f32) -> f32 {
    var exact_index_alpha_5: f32;
    var exact_index_cos_theta_2: f32;

    let _e2 = openpbr_alpha_to_exact_index(alpha_10);
    exact_index_alpha_5 = _e2;
    let _e4 = openpbr_cos_theta_to_exact_index(cos_theta_4);
    exact_index_cos_theta_2 = _e4;
    let _e7 = exact_index_alpha_5;
    let _e8 = exact_index_cos_theta_2;
    let _e9 = openpbr_look_up_bilinear(5i, _e7, _e8);
    return _e9;
}

fn openpbr_look_up_ideal_metal_average_energy_complement(alpha_11: f32) -> f32 {
    var exact_index_alpha_6: f32;

    let _e1 = openpbr_alpha_to_exact_index(alpha_11);
    exact_index_alpha_6 = _e1;
    let _e4 = exact_index_alpha_6;
    let _e5 = openpbr_look_up_linear(6i, _e4);
    return _e5;
}

fn openpbr_compute_dielectric_energy_reflected(ior_7: f32, alpha_12: f32, cos_theta_5: f32) -> f32 {
    if (alpha_12 == 0f) {
        let _e5 = openpbr_fresnel(ior_7, cos_theta_5);
        return _e5;
    } else {
        let _e7 = openpbr_look_up_opaque_dielectric_energy_complement(ior_7, alpha_12, cos_theta_5);
        return (1f - _e7);
    }
}

fn openpbr_E_FON_exact(mu: f32, roughness_1: f32) -> f32 {
    var AF: f32;
    var BF: f32;
    var clamped_mu: f32;
    var Si: f32;
    var G_3: f32;

    AF = (1f / (1f + (OpenPBR_FONConstantA * roughness_1)));
    let _e10 = AF;
    BF = (roughness_1 * _e10);
    clamped_mu = clamp(mu, 0f, 1f);
    let _e18 = clamped_mu;
    let _e19 = openpbr_square(_e18);
    Si = sqrt((1f - _e19));
    let _e23 = Si;
    let _e24 = clamped_mu;
    let _e26 = Si;
    let _e27 = clamped_mu;
    let _e32 = Si;
    let _e33 = clamped_mu;
    let _e36 = Si;
    let _e38 = Si;
    let _e39 = Si;
    let _e44 = Si;
    let _e47 = Si;
    G_3 = ((_e23 * (acos(_e24) - (_e26 * _e27))) + (0.6666667f * ((((_e32 * _e33) * ((1f + _e36) + (_e38 * _e39))) / (1f + _e44)) - _e47)));
    let _e52 = AF;
    let _e53 = BF;
    let _e55 = G_3;
    return (_e52 + ((_e53 * OpenPBR_RcpPi) * _e55));
}

fn openpbr_E_FON_approx(mu_1: f32, roughness_2: f32) -> f32 {
    var mucomp: f32;
    var g1_: f32 = 0.05710853f;
    var g2_: f32 = 0.49188188f;
    var g3_: f32 = -0.33218145f;
    var g4_: f32 = 0.071443f;
    var GoverPi: f32;

    mucomp = (1f - mu_1);
    let _e14 = mucomp;
    let _e15 = g1_;
    let _e16 = mucomp;
    let _e17 = g2_;
    let _e18 = mucomp;
    let _e19 = g3_;
    let _e20 = mucomp;
    let _e21 = g4_;
    GoverPi = (_e14 * (_e15 + (_e16 * (_e17 + (_e18 * (_e19 + (_e20 * _e21)))))));
    let _e31 = GoverPi;
    return ((1f + (roughness_2 * _e31)) / (1f + (OpenPBR_FONConstantA * roughness_2)));
}

fn openpbr_f_EON(rho: vec3<f32>, roughness_3: f32, wi_local: vec3<f32>, wo_local: vec3<f32>, exact: bool) -> vec3<f32> {
    var mu_i: f32;
    var mu_o: f32;
    var s_1: f32;
    var local_19: f32;
    var sovertF: f32;
    var AF_1: f32;
    var f_ss: vec3<f32>;
    var local_20: f32;
    var EFo: f32;
    var local_21: f32;
    var EFi: f32;
    var avgEF: f32;
    var rho_ms: vec3<f32>;
    var Eps: f32 = 0.0000001f;
    var f_ms: vec3<f32>;

    mu_i = wi_local.z;
    mu_o = wo_local.z;
    let _e13 = mu_i;
    let _e14 = mu_o;
    s_1 = (dot(wi_local, wo_local) - (_e13 * _e14));
    let _e18 = s_1;
    if (_e18 > 0f) {
        let _e21 = s_1;
        let _e22 = mu_i;
        let _e23 = mu_o;
        local_19 = (_e21 / max(_e22, _e23));
    } else {
        let _e26 = s_1;
        local_19 = _e26;
    }
    let _e28 = local_19;
    sovertF = _e28;
    AF_1 = (1f / (1f + (OpenPBR_FONConstantA * roughness_3)));
    let _e37 = AF_1;
    let _e40 = sovertF;
    f_ss = (((rho * OpenPBR_RcpPi) * _e37) * (1f + (roughness_3 * _e40)));
    if exact {
        let _e45 = mu_o;
        let _e46 = openpbr_E_FON_exact(_e45, roughness_3);
        local_20 = _e46;
    } else {
        let _e47 = mu_o;
        let _e48 = openpbr_E_FON_approx(_e47, roughness_3);
        local_20 = _e48;
    }
    let _e50 = local_20;
    EFo = _e50;
    if exact {
        let _e52 = mu_i;
        let _e53 = openpbr_E_FON_exact(_e52, roughness_3);
        local_21 = _e53;
    } else {
        let _e54 = mu_i;
        let _e55 = openpbr_E_FON_approx(_e54, roughness_3);
        local_21 = _e55;
    }
    let _e57 = local_21;
    EFi = _e57;
    let _e59 = AF_1;
    avgEF = (_e59 * (1f + (OpenPBR_FONConstantB * roughness_3)));
    let _e66 = avgEF;
    let _e71 = avgEF;
    rho_ms = (((rho * rho) * _e66) / (vec3(1f) - (rho * (1f - _e71))));
    let _e79 = rho_ms;
    let _e81 = Eps;
    let _e83 = EFo;
    let _e87 = Eps;
    let _e89 = EFi;
    let _e93 = Eps;
    let _e95 = avgEF;
    f_ms = ((((_e79 * OpenPBR_RcpPi) * max(_e81, (1f - _e83))) * max(_e87, (1f - _e89))) / vec3(max(_e93, (1f - _e95))));
    let _e101 = f_ss;
    let _e102 = f_ms;
    return (_e101 + _e102);
}

fn openpbr_diffuse_brdf_value_adjusted_for_specular_local(lobe_7: OpenPBR_EnergyConservingRoughDiffuseLobe, wi_local_1: vec3<f32>, wo_local_1: vec3<f32>) -> vec3<f32> {
    var Exact: bool = false;
    var brdf_value: vec3<f32>;
    var cos_out: f32;
    var specular_energy_compensation: f32;

    let _e7 = Exact;
    let _e8 = openpbr_f_EON(lobe_7.diffuse_albedo, lobe_7.diffuse_roughness, wi_local_1, wo_local_1, _e7);
    brdf_value = _e8;
    cos_out = wo_local_1.z;
    let _e15 = cos_out;
    let _e16 = openpbr_look_up_opaque_dielectric_energy_complement(lobe_7.specular_eta_t_over_eta_i, lobe_7.specular_alpha, _e15);
    specular_energy_compensation = (lobe_7.cached_specular_energy_compensation * _e16);
    let _e19 = brdf_value;
    let _e20 = specular_energy_compensation;
    return (_e19 * _e20);
}

fn openpbr_diffuse_brdf_value_adjusted_for_specular(lobe_8: OpenPBR_EnergyConservingRoughDiffuseLobe, view_direction_6: vec3<f32>, light_direction_5: vec3<f32>) -> vec3<f32> {
    var basis_7: OpenPBR_Basis;
    var wi_local_2: vec3<f32>;
    var wo_local_2: vec3<f32>;

    let _e4 = openpbr_make_basis(lobe_8.normal_ff);
    basis_7 = _e4;
    let _e6 = basis_7;
    let _e7 = openpbr_world_to_local(_e6, view_direction_6);
    wi_local_2 = _e7;
    let _e9 = basis_7;
    let _e10 = openpbr_world_to_local(_e9, light_direction_5);
    wo_local_2 = _e10;
    let _e12 = wi_local_2;
    let _e13 = wo_local_2;
    let _e14 = openpbr_diffuse_brdf_value_adjusted_for_specular_local(lobe_8, _e12, _e13);
    return _e14;
}

fn openpbr_initialize_lobe_1(lobe_9: ptr<function, OpenPBR_EnergyConservingRoughDiffuseLobe>, normal_ff_3: vec3<f32>, view_direction_7: vec3<f32>, diffuse_albedo: vec3<f32>, diffuse_roughness: f32, specular_alpha: f32, specular_eta_t_over_eta_i: f32) {
    var unclamped_cos_in: f32;
    var cos_in: f32;
    var untinted_numerator: f32;
    var untinted_denominator: f32;
    var untinted: f32;

    (*lobe_9).normal_ff = normal_ff_3;
    (*lobe_9).diffuse_albedo = diffuse_albedo;
    (*lobe_9).diffuse_roughness = diffuse_roughness;
    (*lobe_9).specular_alpha = specular_alpha;
    (*lobe_9).specular_eta_t_over_eta_i = specular_eta_t_over_eta_i;
    let _e12 = (*lobe_9);
    unclamped_cos_in = dot(view_direction_7, _e12.normal_ff);
    loop {
        {
        }
        if true {
            break;
        }
    }
    let _e18 = unclamped_cos_in;
    cos_in = max(0f, _e18);
    let _e21 = (*lobe_9);
    let _e23 = (*lobe_9);
    let _e25 = cos_in;
    let _e26 = openpbr_look_up_opaque_dielectric_energy_complement(_e21.specular_eta_t_over_eta_i, _e23.specular_alpha, _e25);
    untinted_numerator = _e26;
    let _e28 = (*lobe_9);
    let _e30 = (*lobe_9);
    let _e32 = openpbr_look_up_opaque_dielectric_average_energy_complement(_e28.specular_eta_t_over_eta_i, _e30.specular_alpha);
    untinted_denominator = _e32;
    let _e34 = untinted_numerator;
    let _e35 = untinted_denominator;
    let _e36 = openpbr_clamp_average_energy_complement_above_zero(_e35);
    untinted = (_e34 / _e36);
    let _e40 = untinted;
    (*lobe_9).cached_specular_energy_compensation = _e40;
    return;
}

fn openpbr_get_lobe_type(lobe_10: OpenPBR_EnergyConservingRoughDiffuseLobe) -> u32 {
    return 5u;
}

fn openpbr_calculate_lobe_value_1(lobe_11: OpenPBR_EnergyConservingRoughDiffuseLobe, view_direction_8: vec3<f32>, light_direction_6: vec3<f32>) -> OpenPBR_DiffuseSpecular {
    var cos_out_1: f32;

    cos_out_1 = dot(light_direction_6, lobe_11.normal_ff);
    let _e6 = cos_out_1;
    if (_e6 <= 0f) {
        let _e9 = openpbr_make_zero_diffuse_specular();
        return _e9;
    }
    let _e10 = openpbr_diffuse_brdf_value_adjusted_for_specular(lobe_11, view_direction_8, light_direction_6);
    let _e11 = cos_out_1;
    let _e13 = openpbr_make_diffuse_specular_from_diffuse((_e10 * _e11));
    return _e13;
}

fn openpbr_calculate_lobe_pdf_1(lobe_12: OpenPBR_EnergyConservingRoughDiffuseLobe, view_direction_9: vec3<f32>, light_direction_7: vec3<f32>) -> f32 {
    return (max(dot(light_direction_7, lobe_12.normal_ff), 0f) * OpenPBR_RcpPi);
}

fn openpbr_sample_lobe_1(lobe_13: OpenPBR_EnergyConservingRoughDiffuseLobe, rand_4: vec3<f32>, view_direction_10: vec3<f32>, light_direction_8: ptr<function, vec3<f32>>, weight_2: ptr<function, OpenPBR_DiffuseSpecular>, pdf_2: ptr<function, f32>, sampled_type_2: ptr<function, u32>) -> bool {
    var light_direction_local: vec3<f32>;
    var cos_out_2: f32;
    var basis_8: OpenPBR_Basis;
    var view_direction_local: vec3<f32>;

    let _e10 = openpbr_sample_unit_hemisphere_cosine(rand_4.xy);
    light_direction_local = _e10;
    let _e12 = light_direction_local;
    cos_out_2 = _e12.z;
    loop {
        {
        }
        if true {
            break;
        }
    }
    let _e16 = cos_out_2;
    if (_e16 == 0f) {
        {
            openpbr_clear_lobe_sampling_output(light_direction_8, weight_2, pdf_2, sampled_type_2);
            return false;
        }
    }
    let _e21 = openpbr_make_basis(lobe_13.normal_ff);
    basis_8 = _e21;
    let _e23 = basis_8;
    let _e24 = light_direction_local;
    let _e25 = openpbr_local_to_world(_e23, _e24);
    (*light_direction_8) = _e25;
    let _e26 = basis_8;
    let _e27 = openpbr_world_to_local(_e26, view_direction_10);
    view_direction_local = _e27;
    let _e29 = view_direction_local;
    let _e30 = light_direction_local;
    let _e31 = openpbr_diffuse_brdf_value_adjusted_for_specular_local(lobe_13, _e29, _e30);
    let _e33 = openpbr_make_diffuse_specular_from_diffuse((_e31 * OpenPBR_Pi));
    (*weight_2) = _e33;
    let _e34 = cos_out_2;
    (*pdf_2) = (_e34 * OpenPBR_RcpPi);
    let _e36 = openpbr_get_lobe_type(lobe_13);
    (*sampled_type_2) = _e36;
    return true;
}

fn openpbr_estimate_lobe_contribution_1(lobe_14: OpenPBR_EnergyConservingRoughDiffuseLobe, view_direction_11: vec3<f32>, path_throughput_8: vec3<f32>) -> f32 {
    let _e5 = openpbr_max_component_of_throughput_weighted_color(path_throughput_8, (lobe_14.diffuse_albedo * lobe_14.cached_specular_energy_compensation));
    return _e5;
}

fn openpbr_clamped_tabulated_factors(lobe_15: OpenPBR_DielectricMicrofacetMultipleScatteringLobe, odotn_7: f32) -> f32 {
    var odotn_8: f32;
    var ior_to_use: f32;
    var eta_i_over_eta_t_2: f32;
    var tabulated_factors: f32;

    odotn_8 = odotn_7;
    let _e4 = odotn_8;
    if (_e4 > 0f) {
        {
            ior_to_use = lobe_15.eta_t_over_eta_i;
        }
    } else {
        {
            let _e8 = odotn_8;
            odotn_8 = (_e8 * -1f);
            eta_i_over_eta_t_2 = (1f / lobe_15.eta_t_over_eta_i);
            let _e15 = eta_i_over_eta_t_2;
            ior_to_use = _e15;
        }
    }
    let _e17 = ior_to_use;
    let _e19 = odotn_8;
    let _e20 = openpbr_look_up_ideal_dielectric_energy_complement(_e17, lobe_15.alpha, _e19);
    let _e22 = ior_to_use;
    let _e24 = openpbr_look_up_ideal_dielectric_average_energy_complement(_e22, lobe_15.alpha);
    let _e25 = openpbr_clamp_average_energy_complement_above_zero(_e24);
    tabulated_factors = ((lobe_15.energy_complement_ti_idotn * _e20) / _e25);
    let _e28 = tabulated_factors;
    let _e30 = odotn_8;
    let _e32 = openpbr_safe_divide(1f, _e30, 0f);
    return min(_e28, _e32);
}

fn openpbr_clamped_tabulated_factors_including_ratio(lobe_16: OpenPBR_DielectricMicrofacetMultipleScatteringLobe, odotn_9: f32) -> f32 {
    var odotn_10: f32;
    var ior_to_use_1: f32;
    var ratio_to_use: f32;
    var eta_i_over_eta_t_3: f32;
    var tabulated_factors_1: f32;

    odotn_10 = odotn_9;
    let _e5 = odotn_10;
    if (_e5 > 0f) {
        {
            ior_to_use_1 = lobe_16.eta_t_over_eta_i;
            ratio_to_use = lobe_16.reflection_ratio_ti;
        }
    } else {
        {
            let _e10 = odotn_10;
            odotn_10 = (_e10 * -1f);
            eta_i_over_eta_t_3 = (1f / lobe_16.eta_t_over_eta_i);
            let _e17 = eta_i_over_eta_t_3;
            ior_to_use_1 = _e17;
            ratio_to_use = (1f - lobe_16.reflection_ratio_ti);
        }
    }
    let _e22 = ior_to_use_1;
    let _e24 = odotn_10;
    let _e25 = openpbr_look_up_ideal_dielectric_energy_complement(_e22, lobe_16.alpha, _e24);
    let _e27 = ior_to_use_1;
    let _e29 = openpbr_look_up_ideal_dielectric_average_energy_complement(_e27, lobe_16.alpha);
    let _e30 = openpbr_clamp_average_energy_complement_above_zero(_e29);
    tabulated_factors_1 = ((lobe_16.energy_complement_ti_idotn * _e25) / _e30);
    let _e33 = tabulated_factors_1;
    let _e34 = ratio_to_use;
    tabulated_factors_1 = (_e33 * _e34);
    let _e36 = tabulated_factors_1;
    let _e38 = odotn_10;
    let _e40 = openpbr_safe_divide(1f, _e38, 0f);
    return min(_e36, _e40);
}

fn openpbr_initialize_lobe_2(lobe_17: ptr<function, OpenPBR_DielectricMicrofacetMultipleScatteringLobe>, normal_ff_4: vec3<f32>, view_direction_12: vec3<f32>, alpha_13: f32, eta_t_over_eta_i_8: f32, scale_refl: vec3<f32>, scale_trans: vec3<f32>) {
    var idotn_8: f32;

    (*lobe_17).normal_ff = normal_ff_4;
    (*lobe_17).alpha = alpha_13;
    (*lobe_17).eta_t_over_eta_i = eta_t_over_eta_i_8;
    (*lobe_17).scale_refl = scale_refl;
    (*lobe_17).scale_trans = scale_trans;
    let _e13 = (*lobe_17);
    if (_e13.alpha < OpenPBR_MinAlphaWithVisibleEnergyLoss) {
        return;
    }
    let _e17 = (*lobe_17);
    let _e19 = (*lobe_17);
    let _e21 = openpbr_look_up_ideal_dielectric_reflection_ratio(_e17.eta_t_over_eta_i, _e19.alpha);
    (*lobe_17).reflection_ratio_ti = _e21;
    let _e22 = (*lobe_17);
    idotn_8 = dot(view_direction_12, _e22.normal_ff);
    let _e27 = (*lobe_17);
    let _e29 = (*lobe_17);
    let _e31 = idotn_8;
    let _e32 = openpbr_look_up_ideal_dielectric_energy_complement(_e27.eta_t_over_eta_i, _e29.alpha, _e31);
    (*lobe_17).energy_complement_ti_idotn = _e32;
    return;
}

fn openpbr_calculate_lobe_value_2(lobe_18: OpenPBR_DielectricMicrofacetMultipleScatteringLobe, view_direction_13: vec3<f32>, light_direction_9: vec3<f32>) -> OpenPBR_DiffuseSpecular {
    var odotn_11: f32;
    var unscaled: f32;
    var unscaled_cos: f32;

    if (lobe_18.alpha < OpenPBR_MinAlphaWithVisibleEnergyLoss) {
        let _e6 = openpbr_make_zero_diffuse_specular();
        return _e6;
    }
    odotn_11 = dot(light_direction_9, lobe_18.normal_ff);
    let _e10 = odotn_11;
    let _e11 = openpbr_clamped_tabulated_factors_including_ratio(lobe_18, _e10);
    unscaled = (_e11 * OpenPBR_RcpPi);
    let _e14 = unscaled;
    let _e15 = odotn_11;
    unscaled_cos = (_e14 * abs(_e15));
    let _e19 = odotn_11;
    if (_e19 > 0f) {
        {
            let _e23 = unscaled_cos;
            let _e25 = openpbr_make_diffuse_specular_from_specular((lobe_18.scale_refl * _e23));
            return _e25;
        }
    } else {
        {
            let _e27 = unscaled_cos;
            let _e29 = openpbr_make_diffuse_specular_from_specular((lobe_18.scale_trans * _e27));
            return _e29;
        }
    }
}

fn openpbr_calculate_lobe_pdf_2(lobe_19: OpenPBR_DielectricMicrofacetMultipleScatteringLobe, view_direction_14: vec3<f32>, light_direction_10: vec3<f32>) -> f32 {
    var odotn_12: f32;

    if (lobe_19.alpha < OpenPBR_MinAlphaWithVisibleEnergyLoss) {
        return 0f;
    }
    odotn_12 = dot(light_direction_10, lobe_19.normal_ff);
    let _e10 = odotn_12;
    if (_e10 > 0f) {
        {
            return (OpenPBR_RcpTwoPi * lobe_19.reflection_ratio_ti);
        }
    } else {
        {
            return (OpenPBR_RcpTwoPi * (1f - lobe_19.reflection_ratio_ti));
        }
    }
}

fn openpbr_sample_lobe_2(lobe_20: OpenPBR_DielectricMicrofacetMultipleScatteringLobe, rand_5: vec3<f32>, view_direction_15: vec3<f32>, light_direction_11: ptr<function, vec3<f32>>, weight_3: ptr<function, OpenPBR_DiffuseSpecular>, pdf_3: ptr<function, f32>, sampled_type_3: ptr<function, u32>) -> bool {
    var rand_x: f32;
    var z_5: f32;
    var horizontal: f32;
    var azimuth: f32;
    var y: f32;
    var x_11: f32;
    var odotn_13: f32;
    var unscaled_weight: f32;

    if (lobe_20.alpha < OpenPBR_MinAlphaWithVisibleEnergyLoss) {
        {
            openpbr_clear_lobe_sampling_output(light_direction_11, weight_3, pdf_3, sampled_type_3);
            return false;
        }
    }
    rand_x = rand_5.x;
    let _e15 = rand_x;
    if (_e15 < lobe_20.reflection_ratio_ti) {
        {
            let _e18 = rand_x;
            rand_x = (_e18 / lobe_20.reflection_ratio_ti);
            openpbr_clamp_remapped_random_number((&rand_x));
            let _e21 = rand_x;
            z_5 = _e21;
        }
    } else {
        {
            let _e22 = rand_x;
            rand_x = ((_e22 - lobe_20.reflection_ratio_ti) / (1f - lobe_20.reflection_ratio_ti));
            openpbr_clamp_remapped_random_number((&rand_x));
            let _e29 = rand_x;
            z_5 = -(_e29);
        }
    }
    let _e32 = z_5;
    let _e33 = openpbr_square(_e32);
    horizontal = sqrt((1f - _e33));
    azimuth = (OpenPBR_TwoPi * rand_5.y);
    let _e40 = azimuth;
    let _e42 = horizontal;
    y = (sin(_e40) * _e42);
    let _e45 = azimuth;
    let _e47 = horizontal;
    x_11 = (cos(_e45) * _e47);
    let _e51 = openpbr_make_basis(lobe_20.normal_ff);
    let _e52 = x_11;
    let _e53 = y;
    let _e54 = z_5;
    let _e56 = openpbr_local_to_world(_e51, vec3<f32>(_e52, _e53, _e54));
    (*light_direction_11) = _e56;
    let _e57 = (*light_direction_11);
    odotn_13 = dot(_e57, lobe_20.normal_ff);
    let _e62 = odotn_13;
    let _e65 = odotn_13;
    let _e66 = openpbr_clamped_tabulated_factors(lobe_20, _e65);
    unscaled_weight = ((2f * abs(_e62)) * _e66);
    let _e69 = odotn_13;
    if (_e69 > 0f) {
        {
            let _e73 = unscaled_weight;
            let _e75 = openpbr_make_diffuse_specular_from_specular((lobe_20.scale_refl * _e73));
            (*weight_3) = _e75;
            (*pdf_3) = (OpenPBR_RcpTwoPi * lobe_20.reflection_ratio_ti);
            (*sampled_type_3) = 9u;
        }
    } else {
        {
            let _e80 = unscaled_weight;
            let _e82 = openpbr_make_diffuse_specular_from_specular((lobe_20.scale_trans * _e80));
            (*weight_3) = _e82;
            (*pdf_3) = (OpenPBR_RcpTwoPi * (1f - lobe_20.reflection_ratio_ti));
            (*sampled_type_3) = 10u;
        }
    }
    return true;
}

fn openpbr_estimate_lobe_contribution_2(lobe_21: OpenPBR_DielectricMicrofacetMultipleScatteringLobe, view_direction_16: vec3<f32>, path_throughput_9: vec3<f32>) -> f32 {
    var weighted_average_scale: vec3<f32>;

    if (lobe_21.alpha < OpenPBR_MinAlphaWithVisibleEnergyLoss) {
        return 0f;
    }
    weighted_average_scale = ((lobe_21.scale_refl * lobe_21.reflection_ratio_ti) + (lobe_21.scale_trans * (1f - lobe_21.reflection_ratio_ti)));
    let _e16 = weighted_average_scale;
    let _e17 = openpbr_max_component_of_throughput_weighted_color(path_throughput_9, _e16);
    return (_e17 * lobe_21.energy_complement_ti_idotn);
}

fn openpbr_clamped_tabulated_factors_1(lobe_22: OpenPBR_MetalMicrofacetMultipleScatteringLobe, odotn_14: f32) -> f32 {
    var tabulated_factors_2: f32;

    let _e4 = openpbr_look_up_ideal_metal_energy_complement(lobe_22.alpha, odotn_14);
    let _e7 = openpbr_look_up_ideal_metal_average_energy_complement(lobe_22.alpha);
    let _e8 = openpbr_clamp_average_energy_complement_above_zero(_e7);
    tabulated_factors_2 = ((lobe_22.energy_complement_idotn * _e4) / _e8);
    let _e11 = tabulated_factors_2;
    let _e14 = openpbr_safe_divide(1f, odotn_14, 0f);
    return min(_e11, _e14);
}

fn openpbr_initialize_lobe_3(lobe_23: ptr<function, OpenPBR_MetalMicrofacetMultipleScatteringLobe>, normal_ff_5: vec3<f32>, view_direction_17: vec3<f32>, alpha_14: f32, scale_2: vec3<f32>) {
    var idotn_9: f32;

    (*lobe_23).normal_ff = normal_ff_5;
    (*lobe_23).alpha = alpha_14;
    (*lobe_23).scale = scale_2;
    let _e9 = (*lobe_23);
    if (_e9.alpha < OpenPBR_MinAlphaWithVisibleEnergyLoss) {
        return;
    }
    let _e12 = (*lobe_23);
    idotn_9 = dot(view_direction_17, _e12.normal_ff);
    let _e17 = (*lobe_23);
    let _e19 = idotn_9;
    let _e20 = openpbr_look_up_ideal_metal_energy_complement(_e17.alpha, _e19);
    (*lobe_23).energy_complement_idotn = _e20;
    return;
}

fn openpbr_get_lobe_type_1(lobe_24: OpenPBR_MetalMicrofacetMultipleScatteringLobe) -> u32 {
    return 9u;
}

fn openpbr_calculate_lobe_value_3(lobe_25: OpenPBR_MetalMicrofacetMultipleScatteringLobe, view_direction_18: vec3<f32>, light_direction_12: vec3<f32>) -> OpenPBR_DiffuseSpecular {
    var odotn_15: f32;
    var unscaled_1: f32;
    var unscaled_cos_1: f32;

    if (lobe_25.alpha < OpenPBR_MinAlphaWithVisibleEnergyLoss) {
        let _e6 = openpbr_make_zero_diffuse_specular();
        return _e6;
    }
    odotn_15 = dot(light_direction_12, lobe_25.normal_ff);
    let _e10 = odotn_15;
    if (_e10 > 0f) {
        {
            let _e13 = odotn_15;
            let _e14 = openpbr_clamped_tabulated_factors_1(lobe_25, _e13);
            unscaled_1 = (_e14 * OpenPBR_RcpPi);
            let _e17 = unscaled_1;
            let _e18 = odotn_15;
            unscaled_cos_1 = (_e17 * _e18);
            let _e22 = unscaled_cos_1;
            let _e24 = openpbr_make_diffuse_specular_from_specular((lobe_25.scale * _e22));
            return _e24;
        }
    } else {
        {
            let _e25 = openpbr_make_zero_diffuse_specular();
            return _e25;
        }
    }
}

fn openpbr_calculate_lobe_pdf_3(lobe_26: OpenPBR_MetalMicrofacetMultipleScatteringLobe, view_direction_19: vec3<f32>, light_direction_13: vec3<f32>) -> f32 {
    var odotn_16: f32;

    if (lobe_26.alpha < OpenPBR_MinAlphaWithVisibleEnergyLoss) {
        return 0f;
    }
    odotn_16 = dot(light_direction_13, lobe_26.normal_ff);
    let _e10 = odotn_16;
    if (_e10 > 0f) {
        {
            return OpenPBR_RcpTwoPi;
        }
    } else {
        {
            return 0f;
        }
    }
}

fn openpbr_sample_lobe_3(lobe_27: OpenPBR_MetalMicrofacetMultipleScatteringLobe, rand_6: vec3<f32>, view_direction_20: vec3<f32>, light_direction_14: ptr<function, vec3<f32>>, weight_4: ptr<function, OpenPBR_DiffuseSpecular>, pdf_4: ptr<function, f32>, sampled_type_4: ptr<function, u32>) -> bool {
    var z_6: f32;
    var horizontal_1: f32;
    var azimuth_1: f32;
    var y_1: f32;
    var x_12: f32;
    var odotn_17: f32;
    var unscaled_weight_1: f32;

    if (lobe_27.alpha < OpenPBR_MinAlphaWithVisibleEnergyLoss) {
        {
            openpbr_clear_lobe_sampling_output(light_direction_14, weight_4, pdf_4, sampled_type_4);
            return false;
        }
    }
    z_6 = rand_6.x;
    let _e15 = z_6;
    let _e16 = openpbr_square(_e15);
    horizontal_1 = sqrt((1f - _e16));
    azimuth_1 = (OpenPBR_TwoPi * rand_6.y);
    let _e23 = azimuth_1;
    let _e25 = horizontal_1;
    y_1 = (sin(_e23) * _e25);
    let _e28 = azimuth_1;
    let _e30 = horizontal_1;
    x_12 = (cos(_e28) * _e30);
    let _e34 = openpbr_make_basis(lobe_27.normal_ff);
    let _e35 = x_12;
    let _e36 = y_1;
    let _e37 = z_6;
    let _e39 = openpbr_local_to_world(_e34, vec3<f32>(_e35, _e36, _e37));
    (*light_direction_14) = _e39;
    let _e40 = (*light_direction_14);
    odotn_17 = dot(_e40, lobe_27.normal_ff);
    let _e45 = odotn_17;
    let _e47 = odotn_17;
    let _e48 = openpbr_clamped_tabulated_factors_1(lobe_27, _e47);
    unscaled_weight_1 = ((2f * _e45) * _e48);
    let _e52 = unscaled_weight_1;
    let _e54 = openpbr_make_diffuse_specular_from_specular((lobe_27.scale * _e52));
    (*weight_4) = _e54;
    (*pdf_4) = OpenPBR_RcpTwoPi;
    let _e55 = openpbr_get_lobe_type_1(lobe_27);
    (*sampled_type_4) = _e55;
    return true;
}

fn openpbr_estimate_lobe_contribution_3(lobe_28: OpenPBR_MetalMicrofacetMultipleScatteringLobe, view_direction_21: vec3<f32>, path_throughput_10: vec3<f32>) -> f32 {
    if (lobe_28.alpha < OpenPBR_MinAlphaWithVisibleEnergyLoss) {
        return 0f;
    }
    let _e7 = openpbr_max_component_of_throughput_weighted_color(path_throughput_10, lobe_28.scale);
    return (_e7 * lobe_28.energy_complement_idotn);
}

fn openpbr_initialize_lobe_4(lobe_29: ptr<function, OpenPBR_ThinWallDiffuseTransmissionLobe>, normal_ff_6: vec3<f32>, view_direction_22: vec3<f32>, diffuse_albedo_1: vec3<f32>, diffuse_roughness_1: f32, specular_alpha_1: f32, specular_eta_t_over_eta_i_1: f32) {
    var flipped_normal: vec3<f32>;
    var reflected_view: vec3<f32>;
    var dot_reflected_flipped: f32;

    flipped_normal = -(normal_ff_6);
    reflected_view = reflect(view_direction_22, normal_ff_6);
    let _e11 = reflected_view;
    let _e12 = flipped_normal;
    dot_reflected_flipped = dot(_e11, _e12);
    let _e15 = dot_reflected_flipped;
    if (_e15 < 0f) {
        {
            loop {
                {
                }
                if true {
                    break;
                }
            }
            let _e19 = reflected_view;
            reflected_view = (_e19 * -1f);
        }
    }
    let _e22 = flipped_normal;
    let _e23 = reflected_view;
    openpbr_initialize_lobe_1((&(*lobe_29).flipped_lobe), _e22, _e23, diffuse_albedo_1, diffuse_roughness_1, specular_alpha_1, specular_eta_t_over_eta_i_1);
    return;
}

fn openpbr_calculate_lobe_value_4(lobe_30: OpenPBR_ThinWallDiffuseTransmissionLobe, view_direction_23: vec3<f32>, light_direction_15: vec3<f32>) -> OpenPBR_DiffuseSpecular {
    var reflected_view_1: vec3<f32>;

    reflected_view_1 = reflect(view_direction_23, lobe_30.flipped_lobe.normal_ff);
    let _e8 = reflected_view_1;
    let _e9 = openpbr_calculate_lobe_value_1(lobe_30.flipped_lobe, _e8, light_direction_15);
    return _e9;
}

fn openpbr_calculate_lobe_pdf_4(lobe_31: OpenPBR_ThinWallDiffuseTransmissionLobe, view_direction_24: vec3<f32>, light_direction_16: vec3<f32>) -> f32 {
    var reflected_view_2: vec3<f32>;

    reflected_view_2 = reflect(view_direction_24, lobe_31.flipped_lobe.normal_ff);
    let _e8 = reflected_view_2;
    let _e9 = openpbr_calculate_lobe_pdf_1(lobe_31.flipped_lobe, _e8, light_direction_16);
    return _e9;
}

fn openpbr_sample_lobe_4(lobe_32: OpenPBR_ThinWallDiffuseTransmissionLobe, rand_7: vec3<f32>, view_direction_25: vec3<f32>, light_direction_17: ptr<function, vec3<f32>>, weight_5: ptr<function, OpenPBR_DiffuseSpecular>, pdf_5: ptr<function, f32>, sampled_type_5: ptr<function, u32>) -> bool {
    var reflected_view_3: vec3<f32>;

    reflected_view_3 = reflect(view_direction_25, lobe_32.flipped_lobe.normal_ff);
    let _e12 = reflected_view_3;
    let _e13 = openpbr_sample_lobe_1(lobe_32.flipped_lobe, rand_7, _e12, light_direction_17, weight_5, pdf_5, sampled_type_5);
    if !(_e13) {
        return false;
    }
    let _e16 = (*sampled_type_5);
    let _e17 = openpbr_swap_reflect_trans_flags(_e16);
    (*sampled_type_5) = _e17;
    return true;
}

fn openpbr_estimate_lobe_contribution_4(lobe_33: OpenPBR_ThinWallDiffuseTransmissionLobe, view_direction_26: vec3<f32>, path_throughput_11: vec3<f32>) -> f32 {
    var reflected_view_4: vec3<f32>;

    reflected_view_4 = reflect(view_direction_26, lobe_33.flipped_lobe.normal_ff);
    let _e8 = reflected_view_4;
    let _e9 = openpbr_estimate_lobe_contribution_1(lobe_33.flipped_lobe, _e8, path_throughput_11);
    return _e9;
}

fn openpbr_reflection_coefficient_1(refl_trans_coeff_10: OpenPBR_ConstantReflectionCoefficient, idoth_14: f32) -> vec3<f32> {
    return refl_trans_coeff_10.color;
}

fn openpbr_estimate_weight_1(refl_trans_coeff_11: OpenPBR_ConstantReflectionCoefficient, path_throughput_12: vec3<f32>, idotn_10: f32) -> f32 {
    let _e3 = openpbr_max_component_of_throughput_weighted_color(path_throughput_12, refl_trans_coeff_11.color);
    return _e3;
}

fn openpbr_estimate_weight_when_applied_to_ggx_microfacet_distribution_1(refl_trans_coeff_12: OpenPBR_ConstantReflectionCoefficient, path_throughput_13: vec3<f32>, idotn_11: f32, isotropic_alpha_2: f32) -> f32 {
    let _e3 = openpbr_estimate_weight_1(refl_trans_coeff_12, path_throughput_13, idotn_11);
    return _e3;
}

fn openpbr_initialize_lobe_5(lobe_34: ptr<function, OpenPBR_MinimalMicrofacetReflectionLobe_AnisotropicGGXSmithVNDFMicrofacetDistribution_ConstantReflectionCoefficient>, normal_ff_7: vec3<f32>, microfacet_distr_6: OpenPBR_AnisotropicGGXSmithVNDFMicrofacetDistribution, refl_trans_coeff_13: OpenPBR_ConstantReflectionCoefficient) {
    (*lobe_34) = OpenPBR_MinimalMicrofacetReflectionLobe_AnisotropicGGXSmithVNDFMicrofacetDistribution_ConstantReflectionCoefficient(normal_ff_7, microfacet_distr_6, refl_trans_coeff_13);
    return;
}

fn openpbr_get_lobe_type_2(lobe_35: OpenPBR_MinimalMicrofacetReflectionLobe_AnisotropicGGXSmithVNDFMicrofacetDistribution_ConstantReflectionCoefficient) -> u32 {
    return 9u;
}

fn openpbr_calculate_lobe_value_5(lobe_36: OpenPBR_MinimalMicrofacetReflectionLobe_AnisotropicGGXSmithVNDFMicrofacetDistribution_ConstantReflectionCoefficient, view_direction_27: vec3<f32>, light_direction_18: vec3<f32>) -> OpenPBR_DiffuseSpecular {
    var idotn_12: f32;
    var odotn_18: f32;
    var half_vector_9: vec3<f32>;
    var idoth_15: f32;
    var D_8: f32;
    var other_terms_6: f32;
    var F_3: vec3<f32>;
    var D_other_terms_F_3: vec3<f32>;
    var G_4: f32;

    idotn_12 = dot(lobe_36.normal_ff, view_direction_27);
    odotn_18 = dot(lobe_36.normal_ff, light_direction_18);
    let _e9 = idotn_12;
    let _e10 = odotn_18;
    if ((_e9 * _e10) > 0f) {
        {
            let _e15 = openpbr_fast_normalize_1((view_direction_27 + light_direction_18));
            half_vector_9 = _e15;
            let _e17 = half_vector_9;
            idoth_15 = dot(view_direction_27, _e17);
            let _e21 = half_vector_9;
            let _e23 = openpbr_eval_ggx(lobe_36.microfacet_distr, _e21, lobe_36.normal_ff);
            D_8 = _e23;
            let _e27 = idotn_12;
            other_terms_6 = (1f / (4f * _e27));
            let _e32 = idoth_15;
            let _e34 = openpbr_reflection_coefficient_1(lobe_36.refl_trans_coeff, abs(_e32));
            F_3 = _e34;
            let _e36 = D_8;
            let _e37 = other_terms_6;
            let _e39 = F_3;
            D_other_terms_F_3 = ((_e36 * _e37) * _e39);
            let _e43 = idotn_12;
            let _e44 = odotn_18;
            let _e45 = openpbr_eval_smith_g2_(lobe_36.microfacet_distr, view_direction_27, light_direction_18, _e43, _e44);
            G_4 = _e45;
            let _e47 = G_4;
            let _e48 = D_other_terms_F_3;
            let _e50 = openpbr_make_diffuse_specular_from_specular((_e47 * _e48));
            return _e50;
        }
    } else {
        {
            let _e51 = openpbr_make_zero_diffuse_specular();
            return _e51;
        }
    }
}

fn openpbr_calculate_lobe_pdf_5(lobe_37: OpenPBR_MinimalMicrofacetReflectionLobe_AnisotropicGGXSmithVNDFMicrofacetDistribution_ConstantReflectionCoefficient, view_direction_28: vec3<f32>, light_direction_19: vec3<f32>) -> f32 {
    var idotn_13: f32;
    var odotn_19: f32;
    var half_vector_10: vec3<f32>;
    var D_9: f32;
    var other_terms_7: f32;
    var D_other_terms: f32;
    var G_masking_5: f32;

    idotn_13 = dot(lobe_37.normal_ff, view_direction_28);
    odotn_19 = dot(lobe_37.normal_ff, light_direction_19);
    let _e9 = idotn_13;
    let _e10 = odotn_19;
    if ((_e9 * _e10) > 0f) {
        {
            let _e15 = openpbr_fast_normalize_1((view_direction_28 + light_direction_19));
            half_vector_10 = _e15;
            let _e18 = half_vector_10;
            let _e20 = openpbr_eval_ggx(lobe_37.microfacet_distr, _e18, lobe_37.normal_ff);
            D_9 = _e20;
            let _e24 = idotn_13;
            other_terms_7 = (1f / (4f * _e24));
            let _e28 = D_9;
            let _e29 = other_terms_7;
            D_other_terms = (_e28 * _e29);
            let _e33 = idotn_13;
            let _e34 = openpbr_eval_smith_g1_(lobe_37.microfacet_distr, view_direction_28, _e33);
            G_masking_5 = _e34;
            let _e36 = G_masking_5;
            let _e37 = D_other_terms;
            return (_e36 * _e37);
        }
    } else {
        {
            return 0f;
        }
    }
}

fn openpbr_sample_lobe_5(lobe_38: OpenPBR_MinimalMicrofacetReflectionLobe_AnisotropicGGXSmithVNDFMicrofacetDistribution_ConstantReflectionCoefficient, rand_8: vec3<f32>, view_direction_29: vec3<f32>, light_direction_20: ptr<function, vec3<f32>>, weight_6: ptr<function, OpenPBR_DiffuseSpecular>, pdf_6: ptr<function, f32>, sampled_type_6: ptr<function, u32>) -> bool {
    var idotn_14: f32;
    var half_vector_11: vec3<f32>;
    var idoth_16: f32;
    var odotn_20: f32;
    var F_refl_1: vec3<f32>;
    var G_shadowing_2: f32;
    var D_10: f32;
    var G_masking_6: f32;

    idotn_14 = dot(view_direction_29, lobe_38.normal_ff);
    let _e13 = openpbr_sample_ggx_smith_vndf(lobe_38.microfacet_distr, view_direction_29, lobe_38.normal_ff, rand_8.xy);
    half_vector_11 = _e13;
    let _e15 = half_vector_11;
    idoth_16 = dot(view_direction_29, _e15);
    let _e18 = idoth_16;
    if (_e18 < 0f) {
        {
            openpbr_clear_lobe_sampling_output(light_direction_20, weight_6, pdf_6, sampled_type_6);
            return false;
        }
    }
    let _e23 = half_vector_11;
    let _e26 = idoth_16;
    let _e29 = openpbr_fast_normalize_1((-(view_direction_29) + ((_e23 * 2f) * _e26)));
    (*light_direction_20) = _e29;
    let _e31 = (*light_direction_20);
    odotn_20 = dot(lobe_38.normal_ff, _e31);
    let _e34 = idotn_14;
    let _e35 = odotn_20;
    if ((_e34 * _e35) <= 0f) {
        {
            openpbr_clear_lobe_sampling_output(light_direction_20, weight_6, pdf_6, sampled_type_6);
            return false;
        }
    }
    let _e41 = idoth_16;
    let _e42 = openpbr_reflection_coefficient_1(lobe_38.refl_trans_coeff, _e41);
    F_refl_1 = _e42;
    let _e45 = (*light_direction_20);
    let _e46 = odotn_20;
    let _e47 = openpbr_eval_smith_g1_(lobe_38.microfacet_distr, _e45, _e46);
    G_shadowing_2 = _e47;
    let _e49 = F_refl_1;
    let _e50 = G_shadowing_2;
    let _e52 = openpbr_make_diffuse_specular_from_specular((_e49 * _e50));
    (*weight_6) = _e52;
    let _e54 = half_vector_11;
    let _e56 = openpbr_eval_ggx(lobe_38.microfacet_distr, _e54, lobe_38.normal_ff);
    D_10 = _e56;
    let _e58 = D_10;
    if (_e58 <= 0f) {
        {
            openpbr_clear_lobe_sampling_output(light_direction_20, weight_6, pdf_6, sampled_type_6);
            return false;
        }
    }
    let _e63 = idotn_14;
    let _e64 = openpbr_eval_smith_g1_(lobe_38.microfacet_distr, view_direction_29, _e63);
    G_masking_6 = _e64;
    let _e66 = D_10;
    let _e67 = G_masking_6;
    let _e70 = idotn_14;
    (*pdf_6) = ((_e66 * _e67) / (4f * _e70));
    let _e73 = openpbr_get_lobe_type_2(lobe_38);
    (*sampled_type_6) = _e73;
    return true;
}

fn openpbr_estimate_lobe_contribution_5(lobe_39: OpenPBR_MinimalMicrofacetReflectionLobe_AnisotropicGGXSmithVNDFMicrofacetDistribution_ConstantReflectionCoefficient, view_direction_30: vec3<f32>, path_throughput_14: vec3<f32>) -> f32 {
    var idotn_15: f32;

    idotn_15 = dot(view_direction_30, lobe_39.normal_ff);
    let _e7 = idotn_15;
    let _e9 = openpbr_get_isotropic_alpha(lobe_39.microfacet_distr);
    let _e10 = openpbr_estimate_weight_when_applied_to_ggx_microfacet_distribution_1(lobe_39.refl_trans_coeff, path_throughput_14, _e7, _e9);
    return _e10;
}

fn openpbr_initialize_lobe_6(lobe_40: ptr<function, OpenPBR_ThinWallSpecularTransmissionLobe>, normal_ff_8: vec3<f32>, microfacet_distr_7: OpenPBR_AnisotropicGGXSmithVNDFMicrofacetDistribution, trans_color: vec3<f32>) {
    var flipped_normal_1: vec3<f32>;
    var flipped_microfacet_distr: OpenPBR_AnisotropicGGXSmithVNDFMicrofacetDistribution;

    flipped_normal_1 = -(normal_ff_8);
    flipped_microfacet_distr = microfacet_distr_7;
    let _e9 = flipped_microfacet_distr;
    flipped_microfacet_distr.basis_ff.n = (_e9.basis_ff.n * -1f);
    let _e14 = flipped_normal_1;
    let _e15 = flipped_microfacet_distr;
    openpbr_initialize_lobe_5((&(*lobe_40).flipped_lobe), _e14, _e15, OpenPBR_ConstantReflectionCoefficient(trans_color));
    return;
}

fn openpbr_calculate_lobe_value_6(lobe_41: OpenPBR_ThinWallSpecularTransmissionLobe, view_direction_31: vec3<f32>, light_direction_21: vec3<f32>) -> OpenPBR_DiffuseSpecular {
    var reflected_view_5: vec3<f32>;

    reflected_view_5 = reflect(view_direction_31, lobe_41.flipped_lobe.normal_ff);
    let _e8 = reflected_view_5;
    let _e9 = openpbr_calculate_lobe_value_5(lobe_41.flipped_lobe, _e8, light_direction_21);
    return _e9;
}

fn openpbr_calculate_lobe_pdf_6(lobe_42: OpenPBR_ThinWallSpecularTransmissionLobe, view_direction_32: vec3<f32>, light_direction_22: vec3<f32>) -> f32 {
    var reflected_view_6: vec3<f32>;

    reflected_view_6 = reflect(view_direction_32, lobe_42.flipped_lobe.normal_ff);
    let _e8 = reflected_view_6;
    let _e9 = openpbr_calculate_lobe_pdf_5(lobe_42.flipped_lobe, _e8, light_direction_22);
    return _e9;
}

fn openpbr_sample_lobe_6(lobe_43: OpenPBR_ThinWallSpecularTransmissionLobe, rand_9: vec3<f32>, view_direction_33: vec3<f32>, light_direction_23: ptr<function, vec3<f32>>, weight_7: ptr<function, OpenPBR_DiffuseSpecular>, pdf_7: ptr<function, f32>, sampled_type_7: ptr<function, u32>) -> bool {
    var reflected_view_7: vec3<f32>;

    reflected_view_7 = reflect(view_direction_33, lobe_43.flipped_lobe.normal_ff);
    let _e12 = reflected_view_7;
    let _e13 = openpbr_sample_lobe_5(lobe_43.flipped_lobe, rand_9, _e12, light_direction_23, weight_7, pdf_7, sampled_type_7);
    if !(_e13) {
        return false;
    }
    let _e16 = (*sampled_type_7);
    let _e17 = openpbr_swap_reflect_trans_flags(_e16);
    (*sampled_type_7) = _e17;
    return true;
}

fn openpbr_estimate_lobe_contribution_6(lobe_44: OpenPBR_ThinWallSpecularTransmissionLobe, view_direction_34: vec3<f32>, path_throughput_15: vec3<f32>) -> f32 {
    var reflected_view_8: vec3<f32>;

    reflected_view_8 = reflect(view_direction_34, lobe_44.flipped_lobe.normal_ff);
    let _e8 = reflected_view_8;
    let _e9 = openpbr_estimate_lobe_contribution_5(lobe_44.flipped_lobe, _e8, path_throughput_15);
    return _e9;
}

fn openpbr_select_lobe(lobe_45: OpenPBR_AggregateLobe, rand_10: ptr<function, f32>, selected_lobe_weight: ptr<function, f32>, total_weight: ptr<function, f32>) -> i32 {
    var weight_so_far: f32 = 0f;
    var lobe_index: i32 = 0i;
    var OpenPBR_LastLobeIndex: i32 = 5i;

    (*total_weight) = 0f;
    let _e14 = (*total_weight);
    (*total_weight) = (_e14 + lobe_45.lobe_weights[0]);
    if EnableTranslucency {
        let _e18 = (*total_weight);
        (*total_weight) = (_e18 + lobe_45.lobe_weights[1]);
    }
    if EnableMetallic {
        let _e22 = (*total_weight);
        (*total_weight) = (_e22 + lobe_45.lobe_weights[2]);
    }
    if EnableThinWall {
        {
            let _e26 = (*total_weight);
            (*total_weight) = (_e26 + lobe_45.lobe_weights[3]);
            let _e30 = (*total_weight);
            (*total_weight) = (_e30 + lobe_45.lobe_weights[4]);
        }
    }
    let _e34 = (*total_weight);
    (*total_weight) = (_e34 + lobe_45.lobe_weights[5]);
    let _e38 = (*total_weight);
    if (_e38 <= OpenPBR_FloatMin) {
        {
            (*selected_lobe_weight) = 0f;
            return OpenPBR_InvalidLobeIndex;
        }
    }
    loop {
        {
        }
        if true {
            break;
        }
    }
    let _e42 = (*rand_10);
    let _e43 = (*total_weight);
    (*rand_10) = (_e42 * _e43);
    loop {
        {
        }
        if true {
            break;
        }
    }
    loop {
        let _e50 = lobe_index;
        if !((_e50 < 5i)) {
            break;
        }
        {
            let _e58 = lobe_index;
            let _e62 = lobe_index;
            let _e67 = lobe_index;
            let _e69 = lobe_index;
            if (((!(EnableTranslucency) && (_e58 == OpenPBR_DielectricMMSLobeIndex)) || (!(EnableMetallic) && (_e62 == OpenPBR_MetalMMSLobeIndex))) || (!(EnableThinWall) && ((_e67 == OpenPBR_ThinWallSpecularTransLobeIndex) || (_e69 == OpenPBR_ThinWallDiffuseTransLobeIndex)))) {
                continue;
            }
            let _e74 = lobe_index;
            (*selected_lobe_weight) = lobe_45.lobe_weights[_e74];
            let _e77 = (*rand_10);
            let _e78 = weight_so_far;
            let _e79 = (*selected_lobe_weight);
            if (_e77 < (_e78 + _e79)) {
                {
                    let _e82 = (*rand_10);
                    let _e83 = weight_so_far;
                    let _e85 = (*selected_lobe_weight);
                    (*rand_10) = ((_e82 - _e83) / _e85);
                    openpbr_clamp_remapped_random_number(rand_10);
                    let _e87 = lobe_index;
                    return _e87;
                }
            }
            let _e88 = weight_so_far;
            let _e89 = (*selected_lobe_weight);
            weight_so_far = (_e88 + _e89);
        }
        continuing {
            let _e54 = lobe_index;
            lobe_index = (_e54 + 1i);
        }
    }
    let _e93 = OpenPBR_LastLobeIndex;
    (*selected_lobe_weight) = lobe_45.lobe_weights[_e93];
    loop {
        {
        }
        if true {
            break;
        }
    }
    let _e97 = (*rand_10);
    let _e98 = weight_so_far;
    let _e100 = (*selected_lobe_weight);
    (*rand_10) = ((_e97 - _e98) / _e100);
    openpbr_clamp_remapped_random_number(rand_10);
    let _e102 = OpenPBR_LastLobeIndex;
    return _e102;
}

fn openpbr_initialize_lobe_7(lobe_46: ptr<function, OpenPBR_AggregateLobe>, view_direction_35: vec3<f32>, path_throughput_16: vec3<f32>) {
    let _e14 = (*lobe_46);
    let _e16 = openpbr_estimate_lobe_contribution(_e14.specular_lobe, view_direction_35, path_throughput_16);
    (*lobe_46).lobe_weights[OpenPBR_SpecularLobeIndex] = _e16;
    if EnableTranslucency {
        let _e19 = (*lobe_46);
        let _e21 = openpbr_estimate_lobe_contribution_2(_e19.dielectric_mms_lobe, view_direction_35, path_throughput_16);
        (*lobe_46).lobe_weights[OpenPBR_DielectricMMSLobeIndex] = _e21;
    }
    if EnableMetallic {
        let _e24 = (*lobe_46);
        let _e26 = openpbr_estimate_lobe_contribution_3(_e24.metal_mms_lobe, view_direction_35, path_throughput_16);
        (*lobe_46).lobe_weights[OpenPBR_MetalMMSLobeIndex] = _e26;
    }
    let _e29 = (*lobe_46);
    let _e31 = openpbr_estimate_lobe_contribution_1(_e29.diffuse_lobe, view_direction_35, path_throughput_16);
    (*lobe_46).lobe_weights[OpenPBR_DiffuseLobeIndex] = _e31;
    if EnableThinWall {
        {
            let _e34 = (*lobe_46);
            let _e36 = openpbr_estimate_lobe_contribution_6(_e34.thin_wall_specular_trans_lobe, view_direction_35, path_throughput_16);
            (*lobe_46).lobe_weights[OpenPBR_ThinWallSpecularTransLobeIndex] = _e36;
            let _e39 = (*lobe_46);
            let _e41 = openpbr_estimate_lobe_contribution_4(_e39.thin_wall_diffuse_trans_lobe, view_direction_35, path_throughput_16);
            (*lobe_46).lobe_weights[OpenPBR_ThinWallDiffuseTransLobeIndex] = _e41;
            return;
        }
    } else {
        return;
    }
}

fn openpbr_calculate_lobe_value_7(lobe_47: OpenPBR_AggregateLobe, view_direction_36: vec3<f32>, light_direction_24: vec3<f32>) -> OpenPBR_DiffuseSpecular {
    var result_1: OpenPBR_DiffuseSpecular;

    let _e6 = openpbr_make_zero_diffuse_specular();
    result_1 = _e6;
    let _e8 = result_1;
    let _e10 = openpbr_calculate_lobe_value(lobe_47.specular_lobe, view_direction_36, light_direction_24);
    let _e11 = openpbr_add_diffuse_specular(_e8, _e10);
    result_1 = _e11;
    if EnableTranslucency {
        let _e12 = result_1;
        let _e14 = openpbr_calculate_lobe_value_2(lobe_47.dielectric_mms_lobe, view_direction_36, light_direction_24);
        let _e15 = openpbr_add_diffuse_specular(_e12, _e14);
        result_1 = _e15;
    }
    if EnableMetallic {
        let _e16 = result_1;
        let _e18 = openpbr_calculate_lobe_value_3(lobe_47.metal_mms_lobe, view_direction_36, light_direction_24);
        let _e19 = openpbr_add_diffuse_specular(_e16, _e18);
        result_1 = _e19;
    }
    let _e20 = result_1;
    let _e22 = openpbr_calculate_lobe_value_1(lobe_47.diffuse_lobe, view_direction_36, light_direction_24);
    let _e23 = openpbr_add_diffuse_specular(_e20, _e22);
    result_1 = _e23;
    if EnableThinWall {
        {
            let _e24 = result_1;
            let _e26 = openpbr_calculate_lobe_value_6(lobe_47.thin_wall_specular_trans_lobe, view_direction_36, light_direction_24);
            let _e27 = openpbr_add_diffuse_specular(_e24, _e26);
            result_1 = _e27;
            let _e28 = result_1;
            let _e30 = openpbr_calculate_lobe_value_4(lobe_47.thin_wall_diffuse_trans_lobe, view_direction_36, light_direction_24);
            let _e31 = openpbr_add_diffuse_specular(_e28, _e30);
            result_1 = _e31;
        }
    }
    let _e32 = result_1;
    return _e32;
}

fn openpbr_calculate_lobe_pdf_7(lobe_48: OpenPBR_AggregateLobe, view_direction_37: vec3<f32>, light_direction_25: vec3<f32>) -> f32 {
    var sum: f32 = 0f;
    var total_weight_1: f32 = 0f;
    var weight_8: f32;
    var weight_9: f32;
    var weight_10: f32;
    var weight_11: f32;
    var weight_12: f32;
    var weight_13: f32;
    var local_22: f32;

    {
        weight_8 = lobe_48.lobe_weights[0];
        let _e13 = sum;
        let _e14 = weight_8;
        let _e16 = openpbr_calculate_lobe_pdf(lobe_48.specular_lobe, view_direction_37, light_direction_25);
        sum = (_e13 + (_e14 * _e16));
        let _e19 = total_weight_1;
        let _e20 = weight_8;
        total_weight_1 = (_e19 + _e20);
    }
    if EnableTranslucency {
        {
            weight_9 = lobe_48.lobe_weights[1];
            let _e25 = sum;
            let _e26 = weight_9;
            let _e28 = openpbr_calculate_lobe_pdf_2(lobe_48.dielectric_mms_lobe, view_direction_37, light_direction_25);
            sum = (_e25 + (_e26 * _e28));
            let _e31 = total_weight_1;
            let _e32 = weight_9;
            total_weight_1 = (_e31 + _e32);
        }
    }
    if EnableMetallic {
        {
            weight_10 = lobe_48.lobe_weights[2];
            let _e37 = sum;
            let _e38 = weight_10;
            let _e40 = openpbr_calculate_lobe_pdf_3(lobe_48.metal_mms_lobe, view_direction_37, light_direction_25);
            sum = (_e37 + (_e38 * _e40));
            let _e43 = total_weight_1;
            let _e44 = weight_10;
            total_weight_1 = (_e43 + _e44);
        }
    }
    {
        weight_11 = lobe_48.lobe_weights[5];
        let _e49 = sum;
        let _e50 = weight_11;
        let _e52 = openpbr_calculate_lobe_pdf_1(lobe_48.diffuse_lobe, view_direction_37, light_direction_25);
        sum = (_e49 + (_e50 * _e52));
        let _e55 = total_weight_1;
        let _e56 = weight_11;
        total_weight_1 = (_e55 + _e56);
    }
    if EnableThinWall {
        {
            {
                weight_12 = lobe_48.lobe_weights[3];
                let _e61 = sum;
                let _e62 = weight_12;
                let _e64 = openpbr_calculate_lobe_pdf_6(lobe_48.thin_wall_specular_trans_lobe, view_direction_37, light_direction_25);
                sum = (_e61 + (_e62 * _e64));
                let _e67 = total_weight_1;
                let _e68 = weight_12;
                total_weight_1 = (_e67 + _e68);
            }
            {
                weight_13 = lobe_48.lobe_weights[4];
                let _e73 = sum;
                let _e74 = weight_13;
                let _e76 = openpbr_calculate_lobe_pdf_4(lobe_48.thin_wall_diffuse_trans_lobe, view_direction_37, light_direction_25);
                sum = (_e73 + (_e74 * _e76));
                let _e79 = total_weight_1;
                let _e80 = weight_13;
                total_weight_1 = (_e79 + _e80);
            }
        }
    }
    let _e82 = total_weight_1;
    if (_e82 > 0f) {
        let _e85 = sum;
        let _e86 = total_weight_1;
        local_22 = (_e85 / _e86);
    } else {
        local_22 = 0f;
    }
    let _e90 = local_22;
    return _e90;
}

fn openpbr_sample_lobe_7(lobe_49: OpenPBR_AggregateLobe, rand_11: vec3<f32>, view_direction_38: vec3<f32>, light_direction_26: ptr<function, vec3<f32>>, weight_14: ptr<function, OpenPBR_DiffuseSpecular>, pdf_8: ptr<function, f32>, sampled_type_8: ptr<function, u32>) -> bool {
    var rand_x_1: f32;
    var selected_lobe_weight_1: f32;
    var total_weight_2: f32;
    var selected_lobe_index: i32;
    var remapped_rand: vec3<f32>;
    var valid_sample: bool = false;
    var bsdf_cos_1: OpenPBR_DiffuseSpecular;

    rand_x_1 = rand_11.x;
    let _e22 = openpbr_select_lobe(lobe_49, (&rand_x_1), (&selected_lobe_weight_1), (&total_weight_2));
    selected_lobe_index = _e22;
    let _e24 = selected_lobe_index;
    if (_e24 == OpenPBR_InvalidLobeIndex) {
        {
            openpbr_clear_lobe_sampling_output(light_direction_26, weight_14, pdf_8, sampled_type_8);
            return false;
        }
    }
    let _e27 = rand_x_1;
    remapped_rand = vec3<f32>(_e27, rand_11.y, rand_11.z);
    let _e34 = selected_lobe_index;
    if (_e34 == OpenPBR_SpecularLobeIndex) {
        let _e37 = remapped_rand;
        let _e38 = openpbr_sample_lobe(lobe_49.specular_lobe, _e37, view_direction_38, light_direction_26, weight_14, pdf_8, sampled_type_8);
        valid_sample = _e38;
    } else {
        let _e39 = selected_lobe_index;
        if (EnableTranslucency && (_e39 == OpenPBR_DielectricMMSLobeIndex)) {
            let _e43 = remapped_rand;
            let _e44 = openpbr_sample_lobe_2(lobe_49.dielectric_mms_lobe, _e43, view_direction_38, light_direction_26, weight_14, pdf_8, sampled_type_8);
            valid_sample = _e44;
        } else {
            let _e45 = selected_lobe_index;
            if (EnableMetallic && (_e45 == OpenPBR_MetalMMSLobeIndex)) {
                let _e49 = remapped_rand;
                let _e50 = openpbr_sample_lobe_3(lobe_49.metal_mms_lobe, _e49, view_direction_38, light_direction_26, weight_14, pdf_8, sampled_type_8);
                valid_sample = _e50;
            } else {
                let _e51 = selected_lobe_index;
                if (_e51 == OpenPBR_DiffuseLobeIndex) {
                    let _e54 = remapped_rand;
                    let _e55 = openpbr_sample_lobe_1(lobe_49.diffuse_lobe, _e54, view_direction_38, light_direction_26, weight_14, pdf_8, sampled_type_8);
                    valid_sample = _e55;
                } else {
                    let _e56 = selected_lobe_index;
                    if (EnableThinWall && (_e56 == OpenPBR_ThinWallSpecularTransLobeIndex)) {
                        let _e60 = remapped_rand;
                        let _e61 = openpbr_sample_lobe_6(lobe_49.thin_wall_specular_trans_lobe, _e60, view_direction_38, light_direction_26, weight_14, pdf_8, sampled_type_8);
                        valid_sample = _e61;
                    } else {
                        let _e62 = selected_lobe_index;
                        if (EnableThinWall && (_e62 == OpenPBR_ThinWallDiffuseTransLobeIndex)) {
                            let _e66 = remapped_rand;
                            let _e67 = openpbr_sample_lobe_4(lobe_49.thin_wall_diffuse_trans_lobe, _e66, view_direction_38, light_direction_26, weight_14, pdf_8, sampled_type_8);
                            valid_sample = _e67;
                        } else {
                            {
                                loop {
                                    {
                                    }
                                    if true {
                                        break;
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }
    let _e69 = valid_sample;
    if !(_e69) {
        return false;
    }
    let _e72 = (*sampled_type_8);
    if !(bool((_e72 & OpenPBR_BsdfLobeTypeSpecular))) {
        {
            loop {
                {
                }
                if true {
                    break;
                }
            }
            let _e77 = (*weight_14);
            let _e78 = (*pdf_8);
            let _e79 = openpbr_scale_diffuse_specular_1(_e77, _e78);
            bsdf_cos_1 = _e79;
            let _e81 = (*pdf_8);
            let _e82 = selected_lobe_weight_1;
            (*pdf_8) = (_e81 * _e82);
            let _e84 = selected_lobe_index;
            if (_e84 != OpenPBR_SpecularLobeIndex) {
                {
                    let _e86 = bsdf_cos_1;
                    let _e88 = (*light_direction_26);
                    let _e89 = openpbr_calculate_lobe_value(lobe_49.specular_lobe, view_direction_38, _e88);
                    let _e90 = openpbr_add_diffuse_specular(_e86, _e89);
                    bsdf_cos_1 = _e90;
                    let _e91 = (*pdf_8);
                    let _e95 = (*light_direction_26);
                    let _e96 = openpbr_calculate_lobe_pdf(lobe_49.specular_lobe, view_direction_38, _e95);
                    (*pdf_8) = (_e91 + (lobe_49.lobe_weights[0] * _e96));
                }
            }
            let _e99 = selected_lobe_index;
            if (EnableTranslucency && (_e99 != OpenPBR_DielectricMMSLobeIndex)) {
                {
                    let _e102 = bsdf_cos_1;
                    let _e104 = (*light_direction_26);
                    let _e105 = openpbr_calculate_lobe_value_2(lobe_49.dielectric_mms_lobe, view_direction_38, _e104);
                    let _e106 = openpbr_add_diffuse_specular(_e102, _e105);
                    bsdf_cos_1 = _e106;
                    let _e107 = (*pdf_8);
                    let _e111 = (*light_direction_26);
                    let _e112 = openpbr_calculate_lobe_pdf_2(lobe_49.dielectric_mms_lobe, view_direction_38, _e111);
                    (*pdf_8) = (_e107 + (lobe_49.lobe_weights[1] * _e112));
                }
            }
            let _e115 = selected_lobe_index;
            if (EnableMetallic && (_e115 != OpenPBR_MetalMMSLobeIndex)) {
                {
                    let _e118 = bsdf_cos_1;
                    let _e120 = (*light_direction_26);
                    let _e121 = openpbr_calculate_lobe_value_3(lobe_49.metal_mms_lobe, view_direction_38, _e120);
                    let _e122 = openpbr_add_diffuse_specular(_e118, _e121);
                    bsdf_cos_1 = _e122;
                    let _e123 = (*pdf_8);
                    let _e127 = (*light_direction_26);
                    let _e128 = openpbr_calculate_lobe_pdf_3(lobe_49.metal_mms_lobe, view_direction_38, _e127);
                    (*pdf_8) = (_e123 + (lobe_49.lobe_weights[2] * _e128));
                }
            }
            let _e131 = selected_lobe_index;
            if (_e131 != OpenPBR_DiffuseLobeIndex) {
                {
                    let _e133 = bsdf_cos_1;
                    let _e135 = (*light_direction_26);
                    let _e136 = openpbr_calculate_lobe_value_1(lobe_49.diffuse_lobe, view_direction_38, _e135);
                    let _e137 = openpbr_add_diffuse_specular(_e133, _e136);
                    bsdf_cos_1 = _e137;
                    let _e138 = (*pdf_8);
                    let _e142 = (*light_direction_26);
                    let _e143 = openpbr_calculate_lobe_pdf_1(lobe_49.diffuse_lobe, view_direction_38, _e142);
                    (*pdf_8) = (_e138 + (lobe_49.lobe_weights[5] * _e143));
                }
            }
            let _e146 = selected_lobe_index;
            if (EnableThinWall && (_e146 != OpenPBR_ThinWallSpecularTransLobeIndex)) {
                {
                    let _e149 = bsdf_cos_1;
                    let _e151 = (*light_direction_26);
                    let _e152 = openpbr_calculate_lobe_value_6(lobe_49.thin_wall_specular_trans_lobe, view_direction_38, _e151);
                    let _e153 = openpbr_add_diffuse_specular(_e149, _e152);
                    bsdf_cos_1 = _e153;
                    let _e154 = (*pdf_8);
                    let _e158 = (*light_direction_26);
                    let _e159 = openpbr_calculate_lobe_pdf_6(lobe_49.thin_wall_specular_trans_lobe, view_direction_38, _e158);
                    (*pdf_8) = (_e154 + (lobe_49.lobe_weights[3] * _e159));
                }
            }
            let _e162 = selected_lobe_index;
            if (EnableThinWall && (_e162 != OpenPBR_ThinWallDiffuseTransLobeIndex)) {
                {
                    let _e165 = bsdf_cos_1;
                    let _e167 = (*light_direction_26);
                    let _e168 = openpbr_calculate_lobe_value_4(lobe_49.thin_wall_diffuse_trans_lobe, view_direction_38, _e167);
                    let _e169 = openpbr_add_diffuse_specular(_e165, _e168);
                    bsdf_cos_1 = _e169;
                    let _e170 = (*pdf_8);
                    let _e174 = (*light_direction_26);
                    let _e175 = openpbr_calculate_lobe_pdf_4(lobe_49.thin_wall_diffuse_trans_lobe, view_direction_38, _e174);
                    (*pdf_8) = (_e170 + (lobe_49.lobe_weights[4] * _e175));
                }
            }
            let _e178 = (*pdf_8);
            let _e179 = total_weight_2;
            (*pdf_8) = (_e178 / _e179);
            let _e181 = bsdf_cos_1;
            let _e183 = (*pdf_8);
            let _e185 = openpbr_scale_diffuse_specular_1(_e181, (1f / _e183));
            (*weight_14) = _e185;
        }
    } else {
        {
            let _e186 = (*weight_14);
            let _e187 = total_weight_2;
            let _e188 = selected_lobe_weight_1;
            let _e190 = openpbr_scale_diffuse_specular_1(_e186, (_e187 / _e188));
            (*weight_14) = _e190;
        }
    }
    return true;
}

fn openpbr_estimate_lobe_contribution_7(lobe_50: OpenPBR_AggregateLobe, view_direction_39: vec3<f32>, path_throughput_17: vec3<f32>) -> f32 {
    var result_2: f32 = 0f;
    var lobe_index_1: i32 = 0i;

    loop {
        let _e13 = lobe_index_1;
        if !((_e13 < OpenPBR_NumBaseLobes)) {
            break;
        }
        {
            let _e20 = lobe_index_1;
            let _e24 = lobe_index_1;
            let _e29 = lobe_index_1;
            let _e31 = lobe_index_1;
            if (((!(EnableTranslucency) && (_e20 == OpenPBR_DielectricMMSLobeIndex)) || (!(EnableMetallic) && (_e24 == OpenPBR_MetalMMSLobeIndex))) || (!(EnableThinWall) && ((_e29 == OpenPBR_ThinWallSpecularTransLobeIndex) || (_e31 == OpenPBR_ThinWallDiffuseTransLobeIndex)))) {
                continue;
            }
            let _e36 = result_2;
            let _e37 = lobe_index_1;
            result_2 = (_e36 + lobe_50.lobe_weights[_e37]);
        }
        continuing {
            let _e16 = lobe_index_1;
            lobe_index_1 = (_e16 + 1i);
        }
    }
    let _e41 = result_2;
    return _e41;
}

fn openpbr_reflection_coefficient_2(refl_trans_coeff_14: OpenPBR_IorReflectionCoefficient, idoth_17: f32) -> vec3<f32> {
    let _e3 = openpbr_fresnel(refl_trans_coeff_14.eta_t_over_eta_i, idoth_17);
    return vec3(_e3);
}

fn openpbr_initialize_lobe_8(lobe_51: ptr<function, OpenPBR_MinimalMicrofacetReflectionLobe_AnisotropicGGXSmithVNDFMicrofacetDistribution_IorReflectionCoefficient>, normal_ff_9: vec3<f32>, microfacet_distr_8: OpenPBR_AnisotropicGGXSmithVNDFMicrofacetDistribution, refl_trans_coeff_15: OpenPBR_IorReflectionCoefficient) {
    (*lobe_51) = OpenPBR_MinimalMicrofacetReflectionLobe_AnisotropicGGXSmithVNDFMicrofacetDistribution_IorReflectionCoefficient(normal_ff_9, microfacet_distr_8, refl_trans_coeff_15);
    return;
}

fn openpbr_get_lobe_type_3(lobe_52: OpenPBR_MinimalMicrofacetReflectionLobe_AnisotropicGGXSmithVNDFMicrofacetDistribution_IorReflectionCoefficient) -> u32 {
    return 9u;
}

fn openpbr_calculate_lobe_value_8(lobe_53: OpenPBR_MinimalMicrofacetReflectionLobe_AnisotropicGGXSmithVNDFMicrofacetDistribution_IorReflectionCoefficient, view_direction_40: vec3<f32>, light_direction_27: vec3<f32>) -> OpenPBR_DiffuseSpecular {
    var idotn_16: f32;
    var odotn_21: f32;
    var half_vector_12: vec3<f32>;
    var idoth_18: f32;
    var D_11: f32;
    var other_terms_8: f32;
    var F_4: vec3<f32>;
    var D_other_terms_F_4: vec3<f32>;
    var G_5: f32;

    idotn_16 = dot(lobe_53.normal_ff, view_direction_40);
    odotn_21 = dot(lobe_53.normal_ff, light_direction_27);
    let _e9 = idotn_16;
    let _e10 = odotn_21;
    if ((_e9 * _e10) > 0f) {
        {
            let _e15 = openpbr_fast_normalize_1((view_direction_40 + light_direction_27));
            half_vector_12 = _e15;
            let _e17 = half_vector_12;
            idoth_18 = dot(view_direction_40, _e17);
            let _e21 = half_vector_12;
            let _e23 = openpbr_eval_ggx(lobe_53.microfacet_distr, _e21, lobe_53.normal_ff);
            D_11 = _e23;
            let _e27 = idotn_16;
            other_terms_8 = (1f / (4f * _e27));
            let _e32 = idoth_18;
            let _e34 = openpbr_reflection_coefficient_2(lobe_53.refl_trans_coeff, abs(_e32));
            F_4 = _e34;
            let _e36 = D_11;
            let _e37 = other_terms_8;
            let _e39 = F_4;
            D_other_terms_F_4 = ((_e36 * _e37) * _e39);
            let _e43 = idotn_16;
            let _e44 = odotn_21;
            let _e45 = openpbr_eval_smith_g2_(lobe_53.microfacet_distr, view_direction_40, light_direction_27, _e43, _e44);
            G_5 = _e45;
            let _e47 = G_5;
            let _e48 = D_other_terms_F_4;
            let _e50 = openpbr_make_diffuse_specular_from_specular((_e47 * _e48));
            return _e50;
        }
    } else {
        {
            let _e51 = openpbr_make_zero_diffuse_specular();
            return _e51;
        }
    }
}

fn openpbr_calculate_lobe_pdf_8(lobe_54: OpenPBR_MinimalMicrofacetReflectionLobe_AnisotropicGGXSmithVNDFMicrofacetDistribution_IorReflectionCoefficient, view_direction_41: vec3<f32>, light_direction_28: vec3<f32>) -> f32 {
    var idotn_17: f32;
    var odotn_22: f32;
    var half_vector_13: vec3<f32>;
    var D_12: f32;
    var other_terms_9: f32;
    var D_other_terms_1: f32;
    var G_masking_7: f32;

    idotn_17 = dot(lobe_54.normal_ff, view_direction_41);
    odotn_22 = dot(lobe_54.normal_ff, light_direction_28);
    let _e9 = idotn_17;
    let _e10 = odotn_22;
    if ((_e9 * _e10) > 0f) {
        {
            let _e15 = openpbr_fast_normalize_1((view_direction_41 + light_direction_28));
            half_vector_13 = _e15;
            let _e18 = half_vector_13;
            let _e20 = openpbr_eval_ggx(lobe_54.microfacet_distr, _e18, lobe_54.normal_ff);
            D_12 = _e20;
            let _e24 = idotn_17;
            other_terms_9 = (1f / (4f * _e24));
            let _e28 = D_12;
            let _e29 = other_terms_9;
            D_other_terms_1 = (_e28 * _e29);
            let _e33 = idotn_17;
            let _e34 = openpbr_eval_smith_g1_(lobe_54.microfacet_distr, view_direction_41, _e33);
            G_masking_7 = _e34;
            let _e36 = G_masking_7;
            let _e37 = D_other_terms_1;
            return (_e36 * _e37);
        }
    } else {
        {
            return 0f;
        }
    }
}

fn openpbr_sample_lobe_8(lobe_55: OpenPBR_MinimalMicrofacetReflectionLobe_AnisotropicGGXSmithVNDFMicrofacetDistribution_IorReflectionCoefficient, rand_12: vec3<f32>, view_direction_42: vec3<f32>, light_direction_29: ptr<function, vec3<f32>>, weight_15: ptr<function, OpenPBR_DiffuseSpecular>, pdf_9: ptr<function, f32>, sampled_type_9: ptr<function, u32>) -> bool {
    var idotn_18: f32;
    var half_vector_14: vec3<f32>;
    var idoth_19: f32;
    var odotn_23: f32;
    var F_refl_2: vec3<f32>;
    var G_shadowing_3: f32;
    var D_13: f32;
    var G_masking_8: f32;

    idotn_18 = dot(view_direction_42, lobe_55.normal_ff);
    let _e13 = openpbr_sample_ggx_smith_vndf(lobe_55.microfacet_distr, view_direction_42, lobe_55.normal_ff, rand_12.xy);
    half_vector_14 = _e13;
    let _e15 = half_vector_14;
    idoth_19 = dot(view_direction_42, _e15);
    let _e18 = idoth_19;
    if (_e18 < 0f) {
        {
            openpbr_clear_lobe_sampling_output(light_direction_29, weight_15, pdf_9, sampled_type_9);
            return false;
        }
    }
    let _e23 = half_vector_14;
    let _e26 = idoth_19;
    let _e29 = openpbr_fast_normalize_1((-(view_direction_42) + ((_e23 * 2f) * _e26)));
    (*light_direction_29) = _e29;
    let _e31 = (*light_direction_29);
    odotn_23 = dot(lobe_55.normal_ff, _e31);
    let _e34 = idotn_18;
    let _e35 = odotn_23;
    if ((_e34 * _e35) <= 0f) {
        {
            openpbr_clear_lobe_sampling_output(light_direction_29, weight_15, pdf_9, sampled_type_9);
            return false;
        }
    }
    let _e41 = idoth_19;
    let _e42 = openpbr_reflection_coefficient_2(lobe_55.refl_trans_coeff, _e41);
    F_refl_2 = _e42;
    let _e45 = (*light_direction_29);
    let _e46 = odotn_23;
    let _e47 = openpbr_eval_smith_g1_(lobe_55.microfacet_distr, _e45, _e46);
    G_shadowing_3 = _e47;
    let _e49 = F_refl_2;
    let _e50 = G_shadowing_3;
    let _e52 = openpbr_make_diffuse_specular_from_specular((_e49 * _e50));
    (*weight_15) = _e52;
    let _e54 = half_vector_14;
    let _e56 = openpbr_eval_ggx(lobe_55.microfacet_distr, _e54, lobe_55.normal_ff);
    D_13 = _e56;
    let _e58 = D_13;
    if (_e58 <= 0f) {
        {
            openpbr_clear_lobe_sampling_output(light_direction_29, weight_15, pdf_9, sampled_type_9);
            return false;
        }
    }
    let _e63 = idotn_18;
    let _e64 = openpbr_eval_smith_g1_(lobe_55.microfacet_distr, view_direction_42, _e63);
    G_masking_8 = _e64;
    let _e66 = D_13;
    let _e67 = G_masking_8;
    let _e70 = idotn_18;
    (*pdf_9) = ((_e66 * _e67) / (4f * _e70));
    let _e73 = openpbr_get_lobe_type_3(lobe_55);
    (*sampled_type_9) = _e73;
    return true;
}

fn openpbr_coat_passage_color_multiplier(lobe_56: OpenPBR_CoatingLobe_AggregateLobe, cosine: f32) -> vec3<f32> {
    var coat_transmission_at_normal_incidence: vec3<f32>;
    var MinRefractedCosineSquared: f32 = 0.000000000001f;
    var refracted_cosine: f32;
    var distance_scale: f32;
    var coat_transmission_along_refracted_ray: vec3<f32>;

    let _e5 = openpbr_min3_(lobe_56.tint);
    if ((cosine > 0f) && (_e5 < 1f)) {
        {
            coat_transmission_at_normal_incidence = sqrt(lobe_56.tint);
            let _e14 = MinRefractedCosineSquared;
            let _e17 = openpbr_square(cosine);
            let _e22 = openpbr_square(lobe_56.coat_reflection_lobe.refl_trans_coeff.eta_t_over_eta_i);
            refracted_cosine = sqrt(max(_e14, (1f - ((1f - _e17) / _e22))));
            let _e29 = refracted_cosine;
            distance_scale = (1f / _e29);
            let _e32 = coat_transmission_at_normal_incidence;
            let _e33 = distance_scale;
            let _e35 = openpbr_safe_pow_1(_e32, vec3(_e33));
            coat_transmission_along_refracted_ray = _e35;
            let _e39 = coat_transmission_along_refracted_ray;
            return mix(vec3(1f), _e39, vec3(lobe_56.presence));
        }
    } else {
        {
            return vec3(1f);
        }
    }
}

fn openpbr_proportion_reflected(lobe_57: OpenPBR_CoatingLobe_AggregateLobe, cosine_1: f32) -> f32 {
    var proportion_reflected_from_full_coat: f32;

    if (cosine_1 > 0f) {
        {
            let _e9 = openpbr_get_isotropic_alpha(lobe_57.coat_reflection_lobe.microfacet_distr);
            let _e10 = openpbr_compute_dielectric_energy_reflected(lobe_57.coat_reflection_lobe.refl_trans_coeff.eta_t_over_eta_i, _e9, cosine_1);
            proportion_reflected_from_full_coat = _e10;
            let _e12 = proportion_reflected_from_full_coat;
            return (_e12 * lobe_57.presence);
        }
    } else {
        {
            return 0f;
        }
    }
}

fn openpbr_base_layer_scale_one_side(lobe_58: OpenPBR_CoatingLobe_AggregateLobe, cosine_2: f32, proportion_reflected_from_this_side: f32) -> vec3<f32> {
    let _e3 = openpbr_coat_passage_color_multiplier(lobe_58, cosine_2);
    return (_e3 * (1f - proportion_reflected_from_this_side));
}

fn openpbr_base_layer_scale_incoming(lobe_59: OpenPBR_CoatingLobe_AggregateLobe) -> vec3<f32> {
    return lobe_59.in_base_layer_scale;
}

fn openpbr_base_layer_scale_outgoing(lobe_60: OpenPBR_CoatingLobe_AggregateLobe, light_direction_30: vec3<f32>) -> vec3<f32> {
    var odotn_24: f32;
    var out_reflected: f32 = 0f;

    odotn_24 = dot(light_direction_30, lobe_60.normal_ff);
    let _e7 = odotn_24;
    let _e8 = out_reflected;
    let _e9 = openpbr_base_layer_scale_one_side(lobe_60, _e7, _e8);
    return _e9;
}

fn openpbr_base_layer_scale_complete(lobe_61: OpenPBR_CoatingLobe_AggregateLobe, light_direction_31: vec3<f32>) -> vec3<f32> {
    var incoming_1: vec3<f32>;
    var outgoing: vec3<f32>;

    incoming_1 = lobe_61.in_base_layer_scale;
    let _e4 = openpbr_base_layer_scale_outgoing(lobe_61, light_direction_31);
    outgoing = _e4;
    let _e6 = incoming_1;
    let _e7 = outgoing;
    return (_e6 * _e7);
}

fn openpbr_coat_reflection_probability(lobe_62: OpenPBR_CoatingLobe_AggregateLobe, view_direction_43: vec3<f32>) -> f32 {
    var PlaceholderPathThroughput: vec3<f32> = vec3(1f);
    var coat_reflection_lobe_contribution: f32;
    var unscaled_base_lobe_contribution: f32;
    var base_lobe_scale: f32;
    var scaled_base_lobe_contribution: f32;

    coat_reflection_lobe_contribution = lobe_62.in_reflected;
    let _e8 = PlaceholderPathThroughput;
    let _e9 = openpbr_estimate_lobe_contribution_7(lobe_62.base_lobe, view_direction_43, _e8);
    unscaled_base_lobe_contribution = _e9;
    let _e12 = openpbr_max3_(lobe_62.in_base_layer_scale);
    base_lobe_scale = _e12;
    let _e14 = unscaled_base_lobe_contribution;
    let _e15 = base_lobe_scale;
    scaled_base_lobe_contribution = (_e14 * _e15);
    let _e18 = coat_reflection_lobe_contribution;
    let _e19 = coat_reflection_lobe_contribution;
    let _e20 = scaled_base_lobe_contribution;
    let _e23 = openpbr_safe_divide(_e18, (_e19 + _e20), 0.5f);
    return _e23;
}

fn openpbr_combine_coat_and_base_evals(lobe_63: OpenPBR_CoatingLobe_AggregateLobe, eval_coat: OpenPBR_DiffuseSpecular, eval_base: OpenPBR_DiffuseSpecular, light_direction_32: vec3<f32>) -> OpenPBR_DiffuseSpecular {
    let _e5 = openpbr_scale_diffuse_specular_1(eval_coat, lobe_63.presence);
    let _e6 = openpbr_base_layer_scale_complete(lobe_63, light_direction_32);
    let _e7 = openpbr_scale_diffuse_specular(eval_base, _e6);
    let _e8 = openpbr_add_diffuse_specular(_e5, _e7);
    return _e8;
}

fn openpbr_initialize_lobe_9(lobe_64: ptr<function, OpenPBR_CoatingLobe_AggregateLobe>, normal_ff_10: vec3<f32>, view_direction_44: vec3<f32>, tint: vec3<f32>, presence: f32, extra_base_layer_scale: vec3<f32>, inside: bool) {
    var idotn_19: f32;

    (*lobe_64).normal_ff = normal_ff_10;
    (*lobe_64).tint = tint;
    (*lobe_64).presence = presence;
    (*lobe_64).inside = inside;
    let _e11 = (*lobe_64);
    idotn_19 = dot(view_direction_44, _e11.normal_ff);
    let _e16 = (*lobe_64);
    let _e17 = idotn_19;
    let _e18 = openpbr_proportion_reflected(_e16, _e17);
    (*lobe_64).in_reflected = _e18;
    let _e20 = (*lobe_64);
    let _e21 = idotn_19;
    let _e22 = (*lobe_64);
    let _e24 = openpbr_base_layer_scale_one_side(_e20, _e21, _e22.in_reflected);
    (*lobe_64).in_base_layer_scale = (_e24 * extra_base_layer_scale);
    return;
}

fn openpbr_calculate_lobe_value_9(lobe_65: OpenPBR_CoatingLobe_AggregateLobe, view_direction_45: vec3<f32>, light_direction_33: vec3<f32>) -> OpenPBR_DiffuseSpecular {
    var odotn_25: f32;
    var base_layer_scale: vec3<f32>;

    if lobe_65.inside {
        {
            odotn_25 = dot(light_direction_33, lobe_65.normal_ff);
            let _e7 = odotn_25;
            let _e9 = openpbr_coat_passage_color_multiplier(lobe_65, -(_e7));
            base_layer_scale = _e9;
            let _e12 = openpbr_calculate_lobe_value_7(lobe_65.base_lobe, view_direction_45, light_direction_33);
            let _e13 = base_layer_scale;
            let _e14 = openpbr_scale_diffuse_specular(_e12, _e13);
            return _e14;
        }
    } else {
        {
            let _e16 = openpbr_calculate_lobe_value_8(lobe_65.coat_reflection_lobe, view_direction_45, light_direction_33);
            let _e18 = openpbr_calculate_lobe_value_7(lobe_65.base_lobe, view_direction_45, light_direction_33);
            let _e19 = openpbr_combine_coat_and_base_evals(lobe_65, _e16, _e18, light_direction_33);
            return _e19;
        }
    }
}

fn openpbr_calculate_lobe_pdf_9(lobe_66: OpenPBR_CoatingLobe_AggregateLobe, view_direction_46: vec3<f32>, light_direction_34: vec3<f32>) -> f32 {
    if lobe_66.inside {
        {
            let _e5 = openpbr_calculate_lobe_pdf_7(lobe_66.base_lobe, view_direction_46, light_direction_34);
            return _e5;
        }
    } else {
        {
            let _e7 = openpbr_calculate_lobe_pdf_8(lobe_66.coat_reflection_lobe, view_direction_46, light_direction_34);
            let _e9 = openpbr_calculate_lobe_pdf_7(lobe_66.base_lobe, view_direction_46, light_direction_34);
            let _e10 = openpbr_coat_reflection_probability(lobe_66, view_direction_46);
            let _e11 = openpbr_combine_coat_and_base_pdfs(_e7, _e9, _e10);
            return _e11;
        }
    }
}

fn openpbr_sample_lobe_9(lobe_67: OpenPBR_CoatingLobe_AggregateLobe, rand_13: vec3<f32>, view_direction_47: vec3<f32>, light_direction_35: ptr<function, vec3<f32>>, weight_16: ptr<function, OpenPBR_DiffuseSpecular>, pdf_10: ptr<function, f32>, sampled_type_10: ptr<function, u32>) -> bool {
    var success: bool;
    var odotn_26: f32;
    var base_layer_scale_1: vec3<f32>;
    var success_1: bool;
    var coat_reflection_prob_1: f32;
    var rand_x_2: f32;
    var inverse_coat_reflection_prob: f32;
    var bsdf_cos_2: OpenPBR_DiffuseSpecular;
    var base_prob: f32;
    var inverse_base_prob: f32;
    var bsdf_cos_3: OpenPBR_DiffuseSpecular;
    var remaining_scale_factors: vec3<f32>;

    if lobe_67.inside {
        {
            let _e10 = openpbr_sample_lobe_7(lobe_67.base_lobe, rand_13, view_direction_47, light_direction_35, weight_16, pdf_10, sampled_type_10);
            success = _e10;
            let _e12 = success;
            if _e12 {
                {
                    let _e13 = (*light_direction_35);
                    odotn_26 = dot(_e13, lobe_67.normal_ff);
                    let _e17 = odotn_26;
                    let _e19 = openpbr_coat_passage_color_multiplier(lobe_67, -(_e17));
                    base_layer_scale_1 = _e19;
                    let _e21 = (*weight_16);
                    let _e22 = base_layer_scale_1;
                    let _e23 = openpbr_scale_diffuse_specular(_e21, _e22);
                    (*weight_16) = _e23;
                }
            }
            let _e24 = success;
            return _e24;
        }
    } else {
        {
            let _e26 = openpbr_coat_reflection_probability(lobe_67, view_direction_47);
            coat_reflection_prob_1 = _e26;
            rand_x_2 = rand_13.x;
            let _e30 = rand_x_2;
            let _e31 = coat_reflection_prob_1;
            if (_e30 < _e31) {
                {
                    let _e34 = coat_reflection_prob_1;
                    inverse_coat_reflection_prob = (1f / _e34);
                    let _e37 = rand_x_2;
                    let _e38 = inverse_coat_reflection_prob;
                    rand_x_2 = (_e37 * _e38);
                    openpbr_clamp_remapped_random_number((&rand_x_2));
                    let _e41 = rand_x_2;
                    let _e45 = openpbr_sample_lobe_8(lobe_67.coat_reflection_lobe, vec3<f32>(_e41, rand_13.y, rand_13.z), view_direction_47, light_direction_35, weight_16, pdf_10, sampled_type_10);
                    success_1 = _e45;
                    let _e46 = success_1;
                    if _e46 {
                        {
                            let _e47 = (*sampled_type_10);
                            if !(bool((_e47 & OpenPBR_BsdfLobeTypeSpecular))) {
                                {
                                    let _e51 = (*weight_16);
                                    let _e52 = (*pdf_10);
                                    let _e53 = openpbr_scale_diffuse_specular_1(_e51, _e52);
                                    bsdf_cos_2 = _e53;
                                    let _e55 = bsdf_cos_2;
                                    let _e57 = (*light_direction_35);
                                    let _e58 = openpbr_calculate_lobe_value_7(lobe_67.base_lobe, view_direction_47, _e57);
                                    let _e59 = (*light_direction_35);
                                    let _e60 = openpbr_combine_coat_and_base_evals(lobe_67, _e55, _e58, _e59);
                                    bsdf_cos_2 = _e60;
                                    let _e61 = (*pdf_10);
                                    let _e63 = (*light_direction_35);
                                    let _e64 = openpbr_calculate_lobe_pdf_7(lobe_67.base_lobe, view_direction_47, _e63);
                                    let _e65 = coat_reflection_prob_1;
                                    let _e66 = openpbr_combine_coat_and_base_pdfs(_e61, _e64, _e65);
                                    (*pdf_10) = _e66;
                                    let _e67 = bsdf_cos_2;
                                    let _e69 = (*pdf_10);
                                    let _e71 = openpbr_scale_diffuse_specular_1(_e67, (1f / _e69));
                                    (*weight_16) = _e71;
                                }
                            } else {
                                {
                                    let _e72 = (*weight_16);
                                    let _e74 = inverse_coat_reflection_prob;
                                    let _e76 = openpbr_scale_diffuse_specular_1(_e72, (lobe_67.presence * _e74));
                                    (*weight_16) = _e76;
                                }
                            }
                        }
                    }
                }
            } else {
                {
                    let _e78 = coat_reflection_prob_1;
                    base_prob = (1f - _e78);
                    let _e82 = base_prob;
                    inverse_base_prob = (1f / _e82);
                    let _e85 = rand_x_2;
                    let _e86 = coat_reflection_prob_1;
                    let _e88 = inverse_base_prob;
                    rand_x_2 = ((_e85 - _e86) * _e88);
                    openpbr_clamp_remapped_random_number((&rand_x_2));
                    let _e91 = rand_x_2;
                    let _e95 = openpbr_sample_lobe_7(lobe_67.base_lobe, vec3<f32>(_e91, rand_13.y, rand_13.z), view_direction_47, light_direction_35, weight_16, pdf_10, sampled_type_10);
                    success_1 = _e95;
                    let _e96 = success_1;
                    if _e96 {
                        {
                            let _e97 = (*sampled_type_10);
                            if !(bool((_e97 & OpenPBR_BsdfLobeTypeSpecular))) {
                                {
                                    let _e101 = (*weight_16);
                                    let _e102 = (*pdf_10);
                                    let _e103 = openpbr_scale_diffuse_specular_1(_e101, _e102);
                                    bsdf_cos_3 = _e103;
                                    let _e106 = (*light_direction_35);
                                    let _e107 = openpbr_calculate_lobe_value_8(lobe_67.coat_reflection_lobe, view_direction_47, _e106);
                                    let _e108 = bsdf_cos_3;
                                    let _e109 = (*light_direction_35);
                                    let _e110 = openpbr_combine_coat_and_base_evals(lobe_67, _e107, _e108, _e109);
                                    bsdf_cos_3 = _e110;
                                    let _e112 = (*light_direction_35);
                                    let _e113 = openpbr_calculate_lobe_pdf_8(lobe_67.coat_reflection_lobe, view_direction_47, _e112);
                                    let _e114 = (*pdf_10);
                                    let _e115 = coat_reflection_prob_1;
                                    let _e116 = openpbr_combine_coat_and_base_pdfs(_e113, _e114, _e115);
                                    (*pdf_10) = _e116;
                                    let _e117 = bsdf_cos_3;
                                    let _e119 = (*pdf_10);
                                    let _e121 = openpbr_scale_diffuse_specular_1(_e117, (1f / _e119));
                                    (*weight_16) = _e121;
                                }
                            } else {
                                {
                                    let _e122 = (*light_direction_35);
                                    let _e123 = openpbr_base_layer_scale_complete(lobe_67, _e122);
                                    let _e124 = inverse_base_prob;
                                    remaining_scale_factors = (_e123 * _e124);
                                    let _e127 = (*weight_16);
                                    let _e128 = remaining_scale_factors;
                                    let _e129 = openpbr_scale_diffuse_specular(_e127, _e128);
                                    (*weight_16) = _e129;
                                }
                            }
                        }
                    }
                }
            }
            let _e130 = success_1;
            return _e130;
        }
    }
}

fn openpbr_estimate_lobe_contribution_8(lobe_68: OpenPBR_CoatingLobe_AggregateLobe, view_direction_48: vec3<f32>, path_throughput_18: vec3<f32>) -> f32 {
    var unscaled_base_lobe_contribution_1: f32;
    var coat_reflection_lobe_contribution_1: f32;
    var base_lobe_scale_1: f32;
    var scaled_base_lobe_contribution_1: f32;

    let _e4 = openpbr_estimate_lobe_contribution_7(lobe_68.base_lobe, view_direction_48, path_throughput_18);
    unscaled_base_lobe_contribution_1 = _e4;
    if lobe_68.inside {
        {
            let _e7 = unscaled_base_lobe_contribution_1;
            return _e7;
        }
    } else {
        {
            let _e8 = openpbr_max3_(path_throughput_18);
            coat_reflection_lobe_contribution_1 = (_e8 * lobe_68.in_reflected);
            let _e13 = openpbr_max3_(lobe_68.in_base_layer_scale);
            base_lobe_scale_1 = _e13;
            let _e15 = unscaled_base_lobe_contribution_1;
            let _e16 = base_lobe_scale_1;
            scaled_base_lobe_contribution_1 = (_e15 * _e16);
            let _e19 = coat_reflection_lobe_contribution_1;
            let _e20 = scaled_base_lobe_contribution_1;
            return (_e19 + _e20);
        }
    }
}

fn openpbr_disney_sheen_rotate_vector(v_9: vec3<f32>, wo_xy: vec2<f32>) -> vec3<f32> {
    var r2_: f32;
    var inv_r: f32;
    var sin_phi: f32;
    var cos_phi: f32;

    r2_ = dot(wo_xy, wo_xy);
    let _e4 = r2_;
    if (_e4 == 0f) {
        {
            return v_9;
        }
    }
    let _e7 = r2_;
    let _e8 = openpbr_fast_rcp_sqrt(_e7);
    inv_r = _e8;
    let _e11 = inv_r;
    sin_phi = (wo_xy.y * _e11);
    let _e15 = inv_r;
    cos_phi = (wo_xy.x * _e15);
    let _e18 = cos_phi;
    let _e21 = sin_phi;
    let _e26 = cos_phi;
    let _e29 = sin_phi;
    return vec3<f32>(((_e18 * v_9.x) + (_e21 * -(v_9.y))), ((_e26 * v_9.y) + (_e29 * v_9.x)), v_9.z);
}

fn openpbr_disney_sheen_eval_ltc(wi_local_3: vec3<f32>, ltc_coeffs: vec3<f32>) -> f32 {
    var a_inv: f32;
    var b_inv: f32;
    var wi_original_local: vec3<f32>;
    var z_7: f32;
    var len_squared: f32;
    var a_inv_over_len_squared: f32;

    a_inv = ltc_coeffs.x;
    b_inv = ltc_coeffs.y;
    let _e7 = a_inv;
    let _e10 = b_inv;
    let _e14 = a_inv;
    wi_original_local = vec3<f32>(((_e7 * wi_local_3.x) + (_e10 * wi_local_3.z)), (_e14 * wi_local_3.y), wi_local_3.z);
    z_7 = max(0f, wi_local_3.z);
    let _e24 = wi_original_local;
    let _e25 = wi_original_local;
    len_squared = dot(_e24, _e25);
    let _e28 = len_squared;
    let _e31 = a_inv;
    let _e35 = z_7;
    if (((_e28 == 0f) || (_e31 == 0f)) || (_e35 == 0f)) {
        return 0f;
    }
    let _e40 = a_inv;
    let _e41 = len_squared;
    a_inv_over_len_squared = (_e40 / _e41);
    let _e44 = z_7;
    let _e45 = a_inv_over_len_squared;
    let _e48 = a_inv_over_len_squared;
    return ((OpenPBR_RcpPi * (_e44 * _e45)) * _e48);
}

fn openpbr_disney_sheen_sample_ltc(ltc_coeffs_1: vec3<f32>, rand_14: vec2<f32>) -> vec3<f32> {
    var wi_original_local_1: vec3<f32>;
    var a_inv_1: f32;
    var b_inv_1: f32;
    var a_5: f32;
    var wi_local_4: vec3<f32>;

    let _e2 = openpbr_sample_unit_hemisphere_cosine(rand_14);
    wi_original_local_1 = _e2;
    a_inv_1 = ltc_coeffs_1.x;
    b_inv_1 = ltc_coeffs_1.y;
    let _e9 = a_inv_1;
    a_5 = (1f / _e9);
    let _e12 = wi_original_local_1;
    let _e14 = a_5;
    let _e16 = wi_original_local_1;
    let _e18 = b_inv_1;
    let _e20 = a_5;
    let _e23 = wi_original_local_1;
    let _e25 = a_5;
    let _e27 = wi_original_local_1;
    wi_local_4 = vec3<f32>(((_e12.x * _e14) - ((_e16.z * _e18) * _e20)), (_e23.y * _e25), _e27.z);
    let _e31 = wi_local_4;
    let _e32 = openpbr_fast_normalize_1(_e31);
    return _e32;
}

fn openpbr_disney_sheen_fetch_coeffs(lobe_69: OpenPBR_FuzzLobe_CoatingLobe_AggregateLobe, direction_local_2: vec3<f32>) -> vec3<f32> {
    var UVScale: f32 = 0.96875f;
    var UVOffset: f32 = 0.015625f;
    var uv_cos_theta: f32;
    var uv_2: vec2<f32>;

    let _e6 = openpbr_get_cos_theta_local(direction_local_2);
    uv_cos_theta = _e6;
    let _e8 = uv_cos_theta;
    let _e9 = UVScale;
    let _e11 = UVOffset;
    let _e14 = UVScale;
    let _e16 = UVOffset;
    uv_2 = vec2<f32>(((_e8 * _e9) + _e11), ((lobe_69.alpha * _e14) + _e16));
    let _e21 = uv_2;
    let _e22 = flat_table(7i, _e21);
    return _e22.xyz;
}

fn openpbr_disney_sheen_f(lobe_70: OpenPBR_FuzzLobe_CoatingLobe_AggregateLobe, wo_local_3: vec3<f32>, wi_local_5: vec3<f32>) -> vec3<f32> {
    var cos_theta_o: f32;
    var cos_theta_i_7: f32;
    var wi_std_local: vec3<f32>;
    var ltc_coeffs_2: vec3<f32>;
    var value: vec3<f32>;
    var r_8: f32;

    let _e3 = openpbr_get_cos_theta_local(wo_local_3);
    cos_theta_o = _e3;
    let _e5 = openpbr_get_cos_theta_local(wi_local_5);
    cos_theta_i_7 = _e5;
    let _e7 = cos_theta_o;
    let _e10 = cos_theta_i_7;
    if ((_e7 <= 0f) || (_e10 <= 0f)) {
        return vec3(0f);
    }
    let _e20 = openpbr_disney_sheen_rotate_vector(wi_local_5, vec2<f32>(wo_local_3.x, -(wo_local_3.y)));
    wi_std_local = _e20;
    let _e22 = openpbr_disney_sheen_fetch_coeffs(lobe_70, wo_local_3);
    ltc_coeffs_2 = _e22;
    let _e24 = wi_std_local;
    let _e25 = ltc_coeffs_2;
    let _e26 = openpbr_disney_sheen_eval_ltc(_e24, _e25);
    value = vec3(_e26);
    let _e30 = ltc_coeffs_2.z;
    r_8 = _e30;
    let _e32 = value;
    let _e34 = r_8;
    value = (_e32 * ((lobe_70.presence * _e34) * lobe_70.tint));
    let _e39 = value;
    return _e39;
}

fn openpbr_disney_sheen_sample_f(lobe_71: OpenPBR_FuzzLobe_CoatingLobe_AggregateLobe, rand_15: vec2<f32>, wo_local_4: vec3<f32>, wi_local_6: ptr<function, vec3<f32>>) -> bool {
    var cos_theta_o_1: f32;
    var wi_std_local_1: vec3<f32>;

    let _e4 = openpbr_get_cos_theta_local(wo_local_4);
    cos_theta_o_1 = _e4;
    let _e6 = cos_theta_o_1;
    if (_e6 <= 0f) {
        {
            (*wi_local_6) = vec3(0f);
            return false;
        }
    }
    let _e12 = openpbr_disney_sheen_fetch_coeffs(lobe_71, wo_local_4);
    let _e13 = openpbr_disney_sheen_sample_ltc(_e12, rand_15);
    wi_std_local_1 = _e13;
    let _e15 = wi_std_local_1;
    let _e19 = openpbr_disney_sheen_rotate_vector(_e15, vec2<f32>(wo_local_4.x, wo_local_4.y));
    (*wi_local_6) = _e19;
    let _e20 = (*wi_local_6);
    let _e21 = openpbr_are_in_same_hemisphere_local(wo_local_4, _e20);
    if !(_e21) {
        return false;
    }
    return true;
}

fn openpbr_disney_sheen_pdf(lobe_72: OpenPBR_FuzzLobe_CoatingLobe_AggregateLobe, wo_local_5: vec3<f32>, wi_local_7: vec3<f32>) -> f32 {
    var cos_theta_o_2: f32;
    var cos_theta_i_8: f32;
    var wi_std_local_2: vec3<f32>;

    let _e3 = openpbr_get_cos_theta_local(wo_local_5);
    cos_theta_o_2 = _e3;
    let _e5 = openpbr_get_cos_theta_local(wi_local_7);
    cos_theta_i_8 = _e5;
    let _e7 = cos_theta_o_2;
    let _e10 = cos_theta_i_8;
    if ((_e7 <= 0f) || (_e10 <= 0f)) {
        return 0f;
    }
    let _e19 = openpbr_disney_sheen_rotate_vector(wi_local_7, vec2<f32>(wo_local_5.x, -(wo_local_5.y)));
    wi_std_local_2 = _e19;
    let _e21 = wi_std_local_2;
    let _e22 = openpbr_disney_sheen_fetch_coeffs(lobe_72, wo_local_5);
    let _e23 = openpbr_disney_sheen_eval_ltc(_e21, _e22);
    return _e23;
}

fn openpbr_proportion_reflected_1(lobe_73: OpenPBR_FuzzLobe_CoatingLobe_AggregateLobe, direction_local_3: vec3<f32>) -> f32 {
    var cos_theta_6: f32;
    var ltc_coeffs_3: vec3<f32>;
    var r_9: f32;

    let _e2 = openpbr_get_cos_theta_local(direction_local_3);
    cos_theta_6 = _e2;
    let _e4 = cos_theta_6;
    if (_e4 <= 0f) {
        return 0f;
    }
    let _e8 = openpbr_disney_sheen_fetch_coeffs(lobe_73, direction_local_3);
    ltc_coeffs_3 = _e8;
    let _e11 = ltc_coeffs_3.z;
    r_9 = _e11;
    let _e14 = r_9;
    return (lobe_73.presence * _e14);
}

fn openpbr_base_layer_scale_incoming_1(lobe_74: OpenPBR_FuzzLobe_CoatingLobe_AggregateLobe) -> f32 {
    return (1f - lobe_74.view_reflected);
}

fn openpbr_base_layer_scale_outgoing_1(lobe_75: OpenPBR_FuzzLobe_CoatingLobe_AggregateLobe, light_direction_local_1: vec3<f32>) -> f32 {
    return 1f;
}

fn openpbr_base_layer_scale_complete_1(lobe_76: OpenPBR_FuzzLobe_CoatingLobe_AggregateLobe, light_direction_local_2: vec3<f32>) -> f32 {
    var incoming_2: f32;
    var outgoing_1: f32;

    let _e2 = openpbr_base_layer_scale_incoming_1(lobe_76);
    incoming_2 = _e2;
    let _e4 = openpbr_base_layer_scale_outgoing_1(lobe_76, light_direction_local_2);
    outgoing_1 = _e4;
    let _e6 = incoming_2;
    let _e7 = outgoing_1;
    return (_e6 * _e7);
}

fn openpbr_sheen_probability(lobe_77: OpenPBR_FuzzLobe_CoatingLobe_AggregateLobe, view_direction_49: vec3<f32>) -> f32 {
    var PlaceholderPathThroughput_1: vec3<f32> = vec3(1f);
    var sheen_contribution: f32;
    var unscaled_base_lobe_contribution_2: f32;
    var scaled_base_lobe_contribution_2: f32;

    let _e7 = openpbr_max3_(lobe_77.tint);
    sheen_contribution = (lobe_77.view_reflected * _e7);
    let _e11 = PlaceholderPathThroughput_1;
    let _e12 = openpbr_estimate_lobe_contribution_8(lobe_77.coating_lobe, view_direction_49, _e11);
    unscaled_base_lobe_contribution_2 = _e12;
    let _e14 = unscaled_base_lobe_contribution_2;
    let _e15 = openpbr_base_layer_scale_incoming_1(lobe_77);
    scaled_base_lobe_contribution_2 = (_e14 * _e15);
    let _e18 = sheen_contribution;
    let _e19 = sheen_contribution;
    let _e20 = scaled_base_lobe_contribution_2;
    let _e23 = openpbr_safe_divide(_e18, (_e19 + _e20), 0.5f);
    return _e23;
}

fn openpbr_initialize_lobe_10(lobe_78: ptr<function, OpenPBR_FuzzLobe_CoatingLobe_AggregateLobe>, normal_ff_11: vec3<f32>, view_direction_50: vec3<f32>, roughness_4: f32, tint_1: vec3<f32>, presence_1: f32) {
    (*lobe_78).alpha = roughness_4;
    (*lobe_78).tint = tint_1;
    (*lobe_78).presence = presence_1;
    let _e10 = openpbr_make_basis(normal_ff_11);
    (*lobe_78).basis = _e10;
    let _e12 = (*lobe_78);
    let _e14 = openpbr_world_to_local(_e12.basis, view_direction_50);
    (*lobe_78).view_dir_local = _e14;
    let _e16 = (*lobe_78);
    let _e17 = (*lobe_78);
    let _e19 = openpbr_proportion_reflected_1(_e16, _e17.view_dir_local);
    (*lobe_78).view_reflected = _e19;
    return;
}

fn openpbr_calculate_lobe_value_10(lobe_79: OpenPBR_FuzzLobe_CoatingLobe_AggregateLobe, view_direction_51: vec3<f32>, light_direction_36: vec3<f32>) -> OpenPBR_DiffuseSpecular {
    var base_value: OpenPBR_DiffuseSpecular;
    var light_dir_local: vec3<f32>;
    var sheen_value: vec3<f32>;

    let _e4 = openpbr_calculate_lobe_value_9(lobe_79.coating_lobe, view_direction_51, light_direction_36);
    base_value = _e4;
    let _e7 = openpbr_world_to_local(lobe_79.basis, light_direction_36);
    light_dir_local = _e7;
    let _e10 = light_dir_local;
    let _e11 = openpbr_disney_sheen_f(lobe_79, lobe_79.view_dir_local, _e10);
    sheen_value = _e11;
    let _e13 = base_value;
    let _e14 = light_dir_local;
    let _e15 = openpbr_base_layer_scale_complete_1(lobe_79, _e14);
    let _e16 = openpbr_scale_diffuse_specular_1(_e13, _e15);
    let _e17 = sheen_value;
    let _e18 = openpbr_make_diffuse_specular_from_specular(_e17);
    let _e19 = openpbr_add_diffuse_specular(_e16, _e18);
    return _e19;
}

fn openpbr_calculate_lobe_pdf_10(lobe_80: OpenPBR_FuzzLobe_CoatingLobe_AggregateLobe, view_direction_52: vec3<f32>, light_direction_37: vec3<f32>) -> f32 {
    var base_pdf: f32;
    var light_dir_local_1: vec3<f32>;
    var sheen_pdf: f32;
    var sheen_prob: f32;

    let _e4 = openpbr_calculate_lobe_pdf_9(lobe_80.coating_lobe, view_direction_52, light_direction_37);
    base_pdf = _e4;
    let _e7 = openpbr_world_to_local(lobe_80.basis, light_direction_37);
    light_dir_local_1 = _e7;
    let _e10 = light_dir_local_1;
    let _e11 = openpbr_disney_sheen_pdf(lobe_80, lobe_80.view_dir_local, _e10);
    sheen_pdf = _e11;
    let _e13 = openpbr_sheen_probability(lobe_80, view_direction_52);
    sheen_prob = _e13;
    let _e15 = base_pdf;
    let _e16 = sheen_pdf;
    let _e17 = sheen_prob;
    return mix(_e15, _e16, _e17);
}

fn openpbr_sample_lobe_10(lobe_81: OpenPBR_FuzzLobe_CoatingLobe_AggregateLobe, rand_16: vec3<f32>, view_direction_53: vec3<f32>, light_direction_38: ptr<function, vec3<f32>>, weight_17: ptr<function, OpenPBR_DiffuseSpecular>, pdf_11: ptr<function, f32>, sampled_type_11: ptr<function, u32>) -> bool {
    var sheen_prob_1: f32;
    var base_prob_1: f32;
    var rand_x_3: f32;
    var light_dir_local_2: vec3<f32>;
    var success_2: bool;
    var reciprocal_base_prob: f32;
    var success_3: bool;
    var light_dir_local_3: vec3<f32>;
    var bsdf_cos_4: OpenPBR_DiffuseSpecular;
    var sheen: vec3<f32>;

    let _e8 = openpbr_sheen_probability(lobe_81, view_direction_53);
    sheen_prob_1 = _e8;
    let _e11 = sheen_prob_1;
    base_prob_1 = (1f - _e11);
    rand_x_3 = rand_16.x;
    let _e16 = rand_x_3;
    let _e17 = sheen_prob_1;
    if (_e16 < _e17) {
        {
            let _e24 = openpbr_disney_sheen_sample_f(lobe_81, vec2<f32>(rand_16.y, rand_16.z), lobe_81.view_dir_local, (&light_dir_local_2));
            success_2 = _e24;
            let _e26 = success_2;
            if !(_e26) {
                {
                    openpbr_clear_lobe_sampling_output(light_direction_38, weight_17, pdf_11, sampled_type_11);
                    return false;
                }
            }
            let _e30 = light_dir_local_2;
            let _e31 = openpbr_local_to_world(lobe_81.basis, _e30);
            let _e32 = openpbr_fast_normalize_1(_e31);
            (*light_direction_38) = _e32;
            let _e34 = light_dir_local_2;
            let _e35 = openpbr_disney_sheen_pdf(lobe_81, lobe_81.view_dir_local, _e34);
            let _e36 = sheen_prob_1;
            (*pdf_11) = (_e35 * _e36);
            let _e38 = (*pdf_11);
            let _e40 = (*light_direction_38);
            let _e41 = openpbr_calculate_lobe_pdf_9(lobe_81.coating_lobe, view_direction_53, _e40);
            let _e42 = base_prob_1;
            (*pdf_11) = (_e38 + (_e41 * _e42));
            let _e45 = (*light_direction_38);
            let _e46 = openpbr_calculate_lobe_value_10(lobe_81, view_direction_53, _e45);
            let _e48 = (*pdf_11);
            let _e50 = openpbr_scale_diffuse_specular_1(_e46, (1f / _e48));
            (*weight_17) = _e50;
            (*sampled_type_11) = 5u;
        }
    } else {
        {
            let _e53 = base_prob_1;
            reciprocal_base_prob = (1f / _e53);
            let _e56 = rand_x_3;
            let _e57 = sheen_prob_1;
            let _e59 = reciprocal_base_prob;
            rand_x_3 = ((_e56 - _e57) * _e59);
            openpbr_clamp_remapped_random_number((&rand_x_3));
            let _e62 = rand_x_3;
            let _e66 = openpbr_sample_lobe_9(lobe_81.coating_lobe, vec3<f32>(_e62, rand_16.y, rand_16.z), view_direction_53, light_direction_38, weight_17, pdf_11, sampled_type_11);
            success_3 = _e66;
            let _e68 = success_3;
            if !(_e68) {
                return false;
            }
            let _e72 = (*light_direction_38);
            let _e73 = openpbr_world_to_local(lobe_81.basis, _e72);
            light_dir_local_3 = _e73;
            let _e75 = (*sampled_type_11);
            if !(bool((_e75 & OpenPBR_BsdfLobeTypeSpecular))) {
                {
                    let _e79 = (*weight_17);
                    let _e80 = (*pdf_11);
                    let _e81 = openpbr_scale_diffuse_specular_1(_e79, _e80);
                    bsdf_cos_4 = _e81;
                    let _e83 = bsdf_cos_4;
                    let _e84 = light_dir_local_3;
                    let _e85 = openpbr_base_layer_scale_complete_1(lobe_81, _e84);
                    let _e86 = openpbr_scale_diffuse_specular_1(_e83, _e85);
                    bsdf_cos_4 = _e86;
                    let _e88 = light_dir_local_3;
                    let _e89 = openpbr_disney_sheen_f(lobe_81, lobe_81.view_dir_local, _e88);
                    sheen = _e89;
                    let _e91 = bsdf_cos_4;
                    let _e92 = sheen;
                    let _e93 = openpbr_make_diffuse_specular_from_specular(_e92);
                    let _e94 = openpbr_add_diffuse_specular(_e91, _e93);
                    bsdf_cos_4 = _e94;
                    let _e95 = (*pdf_11);
                    let _e96 = base_prob_1;
                    (*pdf_11) = (_e95 * _e96);
                    let _e98 = (*pdf_11);
                    let _e100 = light_dir_local_3;
                    let _e101 = openpbr_disney_sheen_pdf(lobe_81, lobe_81.view_dir_local, _e100);
                    let _e102 = sheen_prob_1;
                    (*pdf_11) = (_e98 + (_e101 * _e102));
                    let _e105 = bsdf_cos_4;
                    let _e107 = (*pdf_11);
                    let _e109 = openpbr_scale_diffuse_specular_1(_e105, (1f / _e107));
                    (*weight_17) = _e109;
                }
            } else {
                {
                    let _e110 = (*weight_17);
                    let _e111 = light_dir_local_3;
                    let _e112 = openpbr_base_layer_scale_complete_1(lobe_81, _e111);
                    let _e113 = reciprocal_base_prob;
                    let _e115 = openpbr_scale_diffuse_specular_1(_e110, (_e112 * _e113));
                    (*weight_17) = _e115;
                }
            }
        }
    }
    return true;
}

fn openpbr_clamp_input_color(color: vec3<f32>) -> vec3<f32> {
    return max(color, vec3(0.001f));
}

fn openpbr_clamp_input_distance(distance_: vec3<f32>) -> vec3<f32> {
    return max(distance_, vec3(0.000000001f));
}

fn openpbr_clamp_input_distance_1(distance_1: f32) -> f32 {
    return max(distance_1, OpenPBR_MinDistance);
}

fn openpbr_clamp_input_anisotropy(anisotropy_4: f32) -> f32 {
    return clamp(anisotropy_4, -0.999f, OpenPBR_MaxAbsAnisotropy);
}

fn openpbr_create_subsurface_volume_from_openpbr_params(subsurface_radius: f32, subsurface_radius_scale: vec3<f32>, subsurface_color: vec3<f32>, subsurface_scatter_anisotropy: f32) -> OpenPBR_HomogeneousVolume {
    var extinction_mean_free_path: vec3<f32>;
    var extinction_coefficient_2: vec3<f32>;
    var clamped_subsurface_anisotropy: f32;
    var s_2: vec3<f32>;
    var single_scattering_albedo: vec3<f32>;
    var clamped_single_scattering_albedo: vec3<f32>;

    let _e5 = openpbr_clamp_input_distance((subsurface_radius * subsurface_radius_scale));
    extinction_mean_free_path = _e5;
    let _e9 = extinction_mean_free_path;
    extinction_coefficient_2 = (vec3(1f) / _e9);
    let _e12 = openpbr_clamp_input_anisotropy(subsurface_scatter_anisotropy);
    clamped_subsurface_anisotropy = _e12;
    let _e28 = openpbr_square_1(subsurface_color);
    s_2 = ((vec3(4.09712f) + (vec3(4.20863f) * subsurface_color)) - sqrt(((vec3(9.59217f) + (vec3(41.6808f) * subsurface_color)) + (vec3(17.7126f) * _e28))));
    let _e36 = s_2;
    let _e37 = openpbr_square_1(_e36);
    let _e41 = clamped_subsurface_anisotropy;
    let _e42 = s_2;
    let _e43 = openpbr_square_1(_e42);
    single_scattering_albedo = ((vec3(1f) - _e37) / (vec3(1f) - (_e41 * _e43)));
    let _e48 = single_scattering_albedo;
    clamped_single_scattering_albedo = clamp(_e48, vec3(0f), vec3(1f));
    let _e55 = extinction_coefficient_2;
    let _e56 = clamped_single_scattering_albedo;
    let _e57 = clamped_subsurface_anisotropy;
    let _e58 = openpbr_make_volume_from_extinction_coefficient_and_albedo_and_anisotropy(_e55, _e56, _e57);
    return _e58;
}

fn openpbr_create_volume_from_openpbr_params(transmission_color: vec3<f32>, transmission_depth: f32, transmission_scatter: vec3<f32>, transmission_anisotropy: f32) -> OpenPBR_HomogeneousVolume {
    var clamped_transmission_color: vec3<f32>;
    var clamped_transmission_depth: f32;
    var reciprocal_clamped_transmission_depth: f32;
    var extinction_coefficient_3: vec3<f32>;
    var scattering_coefficient_2: vec3<f32>;
    var absorption_coefficient_2: vec3<f32>;

    loop {
        {
        }
        if true {
            break;
        }
    }
    let _e5 = openpbr_min3_(transmission_color);
    let _e8 = openpbr_max3_(transmission_scatter);
    if ((_e5 >= 1f) && (_e8 <= 0f)) {
        let _e12 = openpbr_make_empty_volume();
        return _e12;
    }
    let _e13 = openpbr_clamp_input_color(transmission_color);
    clamped_transmission_color = _e13;
    let _e15 = openpbr_clamp_input_distance_1(transmission_depth);
    clamped_transmission_depth = _e15;
    let _e18 = clamped_transmission_depth;
    reciprocal_clamped_transmission_depth = (1f / _e18);
    let _e21 = clamped_transmission_color;
    let _e24 = reciprocal_clamped_transmission_depth;
    extinction_coefficient_3 = (-(log(_e21)) * _e24);
    let _e27 = reciprocal_clamped_transmission_depth;
    scattering_coefficient_2 = (transmission_scatter * _e27);
    let _e30 = extinction_coefficient_3;
    let _e31 = scattering_coefficient_2;
    absorption_coefficient_2 = (_e30 - _e31);
    let _e34 = absorption_coefficient_2;
    let _e35 = openpbr_min3_(_e34);
    if (_e35 < 0f) {
        let _e38 = absorption_coefficient_2;
        let _e39 = absorption_coefficient_2;
        let _e40 = openpbr_min3_(_e39);
        absorption_coefficient_2 = (_e38 - vec3(_e40));
    }
    let _e43 = absorption_coefficient_2;
    let _e44 = scattering_coefficient_2;
    let _e45 = openpbr_clamp_input_anisotropy(transmission_anisotropy);
    let _e46 = openpbr_make_volume_from_absorption_and_scattering_coefficients_and_anisotropy(_e43, _e44, _e45);
    return _e46;
}

fn openpbr_is_thin_walled(resolved_inputs: OpenPBR_ResolvedInputs) -> bool {
    return (EnableThinWall && resolved_inputs.geometry_thin_walled);
}

fn openpbr_prepare_volume(resolved_inputs_1: OpenPBR_ResolvedInputs, volume_derived_props: ptr<function, OpenPBR_VolumeDerivedProps>, prepared: ptr<function, OpenPBR_PreparedBsdf>, volumes_enabled: bool) {
    var thin_walled: bool;
    var subsurface_volume: OpenPBR_HomogeneousVolume;
    var transmission_volume: OpenPBR_HomogeneousVolume;
    var subsurface_fraction_of_dielectric: f32;
    var transmission_fraction_of_dielectric: f32;
    var subsurface_and_transmission_fraction_of_dielectric: f32;
    var reciprocal_of_subsurface_and_transmission_fraction_of_dielectric: f32;
    var combined_volume: OpenPBR_HomogeneousVolume;

    let _e4 = openpbr_is_thin_walled(resolved_inputs_1);
    thin_walled = _e4;
    if volumes_enabled {
        {
            let _e6 = openpbr_make_empty_volume();
            subsurface_volume = _e6;
            (*volume_derived_props).thin_wall_subsurface_color = vec3(0f);
            (*volume_derived_props).thin_wall_subsurface_anisotropy = 0f;
            if (resolved_inputs_1.subsurface_weight > 0f) {
                {
                    let _e16 = thin_walled;
                    if !(_e16) {
                        {
                            let _e22 = openpbr_create_subsurface_volume_from_openpbr_params(resolved_inputs_1.subsurface_radius, resolved_inputs_1.subsurface_radius_scale, resolved_inputs_1.subsurface_color, resolved_inputs_1.subsurface_scatter_anisotropy);
                            subsurface_volume = _e22;
                        }
                    } else {
                        {
                            (*volume_derived_props).thin_wall_subsurface_color = resolved_inputs_1.subsurface_color;
                            (*volume_derived_props).thin_wall_subsurface_anisotropy = resolved_inputs_1.subsurface_scatter_anisotropy;
                        }
                    }
                }
            }
            (*volume_derived_props).transmission_tint = vec3(1f);
            let _e30 = openpbr_make_empty_volume();
            transmission_volume = _e30;
            if (resolved_inputs_1.transmission_weight > 0f) {
                {
                    let _e38 = thin_walled;
                    if ((resolved_inputs_1.transmission_depth == 0f) || _e38) {
                        {
                            (*volume_derived_props).transmission_tint = resolved_inputs_1.transmission_color;
                        }
                    } else {
                        {
                            let _e46 = openpbr_create_volume_from_openpbr_params(resolved_inputs_1.transmission_color, resolved_inputs_1.transmission_depth, resolved_inputs_1.transmission_scatter, resolved_inputs_1.transmission_scatter_anisotropy);
                            transmission_volume = _e46;
                        }
                    }
                }
            }
            subsurface_fraction_of_dielectric = ((1f - resolved_inputs_1.transmission_weight) * resolved_inputs_1.subsurface_weight);
            transmission_fraction_of_dielectric = resolved_inputs_1.transmission_weight;
            let _e55 = subsurface_fraction_of_dielectric;
            let _e56 = transmission_fraction_of_dielectric;
            subsurface_and_transmission_fraction_of_dielectric = (_e55 + _e56);
            let _e60 = subsurface_and_transmission_fraction_of_dielectric;
            let _e62 = openpbr_safe_divide(1f, _e60, 0f);
            reciprocal_of_subsurface_and_transmission_fraction_of_dielectric = _e62;
            let _e64 = subsurface_volume;
            let _e65 = transmission_volume;
            let _e66 = subsurface_fraction_of_dielectric;
            let _e67 = reciprocal_of_subsurface_and_transmission_fraction_of_dielectric;
            let _e69 = transmission_fraction_of_dielectric;
            let _e70 = reciprocal_of_subsurface_and_transmission_fraction_of_dielectric;
            let _e72 = openpbr_add_volumes(_e64, _e65, (_e66 * _e67), (_e69 * _e70));
            combined_volume = _e72;
            let _e75 = combined_volume;
            (*prepared).volume = _e75;
            return;
        }
    } else {
        {
            let _e76 = thin_walled;
            if !(_e76) {
                {
                    (*volume_derived_props).thin_wall_subsurface_color = vec3(0f);
                    (*volume_derived_props).thin_wall_subsurface_anisotropy = 0f;
                }
            } else {
                {
                    (*volume_derived_props).thin_wall_subsurface_color = resolved_inputs_1.subsurface_color;
                    (*volume_derived_props).thin_wall_subsurface_anisotropy = resolved_inputs_1.subsurface_scatter_anisotropy;
                }
            }
            let _e90 = thin_walled;
            if ((resolved_inputs_1.transmission_depth == 0f) || _e90) {
                {
                    (*volume_derived_props).transmission_tint = resolved_inputs_1.transmission_color;
                }
            } else {
                {
                    (*volume_derived_props).transmission_tint = vec3(1f);
                }
            }
            let _e98 = openpbr_make_empty_volume();
            (*prepared).volume = _e98;
            return;
        }
    }
}

fn openpbr_compute_final_transmission_tint(transmission_tint: vec3<f32>, thin_wall: bool, cos_i: f32, relative_ior_for_refraction: f32) -> vec3<f32> {
    var sin2_i: f32;
    var sin2_t: f32;
    var cos_t: f32;
    var path_length: f32;

    if !(thin_wall) {
        {
            return transmission_tint;
        }
    }
    loop {
        {
        }
        if true {
            break;
        }
    }
    let _e7 = openpbr_square(cos_i);
    sin2_i = (1f - _e7);
    let _e10 = sin2_i;
    let _e11 = openpbr_square(relative_ior_for_refraction);
    sin2_t = (_e10 / _e11);
    let _e14 = sin2_t;
    if (_e14 >= 1f) {
        {
            return vec3(0f);
        }
    }
    let _e20 = sin2_t;
    cos_t = sqrt((1f - _e20));
    let _e25 = cos_t;
    path_length = (1f / _e25);
    let _e28 = path_length;
    return pow(transmission_tint, vec3(_e28));
}

fn openpbr_apply_anisotropy_rotation(basis_9: ptr<function, OpenPBR_Basis>, cos_sin_4: vec2<f32>) {
    var normalized_cos_sin: vec2<f32>;

    if all((cos_sin_4 == vec2(0f))) {
        return;
    }
    let _e6 = openpbr_fast_normalize(cos_sin_4);
    normalized_cos_sin = _e6;
    let _e8 = normalized_cos_sin;
    openpbr_rotate_basis_around_normal_1(basis_9, _e8);
    return;
}

fn openpbr_prepare_lobes(resolved_inputs_2: OpenPBR_ResolvedInputs, volume_derived_props_1: OpenPBR_VolumeDerivedProps, prepared_1: ptr<function, OpenPBR_PreparedBsdf>, path_throughput_19: vec3<f32>, rgb_wavelengths_nm: vec3<f32>, exterior_ior: f32, view_direction_54: vec3<f32>) {
    var cos_theta_7: f32;
    var thin_walled_1: bool;
    var back_facing: bool;
    var inside_1: bool;
    var specular_anisotropy_basis_ff: OpenPBR_Basis;
    var normal_ff_12: vec3<f32>;
    var coat_anisotropy_basis_ff: OpenPBR_Basis;
    var coat_normal_ff: vec3<f32>;
    var enter_coat: bool;
    var local_23: f32;
    var weighted_coat_ior: f32;
    var weighted_specular_ior: f32;
    var relative_ior_for_refraction_1: f32;
    var relative_ior_for_trans_reflection: f32;
    var relative_ior_for_opaque_reflection: f32;
    var relative_coat_ior: f32 = 1f;
    var MinRefractionIorAboveOne: f32 = 1.0001f;
    var InverseMinRefractionIorAboveOne: f32;
    var FuzzEffectOnUnderlyingRoughness: f32 = 0.005f;
    var fuzz_roughness_adjustment_factor: f32;
    var adjusted_coat_roughness: f32;
    var local_24: f32;
    var coat_roughness_adjustment_factor: f32;
    var adjusted_specular_roughness: f32;
    var DeltaSpecularSupported: bool = false;
    var MinMicrofacetRoughness: f32 = 0.001f;
    var MinMicrofacetAlpha: f32;
    var specular_alpha_2: f32;
    var anisotropic_specular_alpha: vec2<f32>;
    var coat_alpha: f32;
    var anisotropic_coat_alpha: vec2<f32>;
    var non_trans: f32;
    var non_sss: f32;
    var dielectric: f32;
    var opaque_dielectric: f32;
    var trans: f32;
    var sss: f32;
    var darkened_metal: f32;
    var weighted_base_color: vec3<f32>;
    var metal_average_fresnel: vec3<f32> = vec3(1f);
    var K_s: f32;
    var K_r: f32;
    var specularity_opaque_dielectric: f32;
    var specularity_sss_trans: f32;
    var specularity_dielectric: f32;
    var specularity_metal: f32;
    var specularity_base: f32;
    var effective_roughness_base: f32;
    var K: f32;
    var base_albedo_from_metal: vec3<f32>;
    var base_albedo_from_opaque_dielectric: vec3<f32>;
    var base_albedo_from_sss: vec3<f32>;
    var base_albedo_from_trans: vec3<f32>;
    var E_b: vec3<f32>;
    var Delta: vec3<f32>;
    var modulated_coat_darkening: vec3<f32>;
    var microfacet_distr_9: OpenPBR_AnisotropicGGXSmithVNDFMicrofacetDistribution;
    var trans_including_sss: f32;
    var scale_for_trans_reflection: vec3<f32>;
    var thin_wall_aware_scale_for_trans_reflection: vec3<f32>;
    var thin_wall_specular_transmission_albedo_scale: vec3<f32>;
    var scale_for_opaque_reflection: vec3<f32>;
    var dispersion: f32;
    var relative_ior_for_refraction_with_dispersion: vec3<f32>;
    var relative_ior_for_trans_reflection_with_dispersion: vec3<f32>;
    var relative_ior_for_opaque_reflection_with_dispersion: vec3<f32>;
    var channel_2: i32 = 0i;
    var wavelength: f32;
    var local_25: f32;
    var local_26: f32;
    var local_27: f32;
    var thin_wall_weight: f32;
    var non_thin_wall_weight: f32;
    var local_28: f32;
    var thin_wall_aware_cos_theta: f32;
    var final_transmission_tint: vec3<f32>;
    var tinted_trans: vec3<f32>;
    var tinted_trans_including_sss: vec3<f32>;
    var thin_wall_aware_tinted_trans_including_sss: vec3<f32>;
    var thin_film_exterior_ior: f32;
    var thin_film_interior_ior: vec3<f32>;
    var channel_3: i32 = 0i;
    var pane_ior: f32;
    var blur_of_pane: f32;
    var alpha_through_pane: f32;
    var anisotropic_alpha_through_pane: vec2<f32>;
    var thin_wall_specular_reflection_albedo: vec3<f32> = vec3(0f);
    var thin_wall_specular_transmission_albedo: vec3<f32> = vec3(0f);
    var front: f32;
    var back: f32;
    var crossed: vec3<f32>;
    var window_reflectance: vec3<f32>;
    var window_transmittance: vec3<f32>;
    var kept_in_front: f32;
    var kept_behind: f32;
    var thin_wall_subsurface_transmission_albedo: vec3<f32> = vec3(0f);
    var thin_wall_subsurface_reflection_albedo: vec3<f32> = vec3(0f);
    var thin_wall_subsurface_transmission_proportion: f32;
    var thin_wall_subsurface_reflection_proportion: f32;
    var thin_wall_subsurface_albedo: vec3<f32>;
    var thin_film_thickness_nm_2: f32;
    var refl_trans_coeff_16: OpenPBR_ComprehensiveReflectionTransmissionCoefficient;
    var leaving: f32;
    var after_all_bounces: vec3<f32>;
    var scale_for_metal_reflection: vec3<f32>;
    var diffuse_albedo_2: vec3<f32>;
    var thin_wall_aware_diffuse_albedo: vec3<f32>;
    var coat_refl_trans_coeff: OpenPBR_IorReflectionCoefficient;
    var coat_microfacet_distr: OpenPBR_AnisotropicGGXSmithVNDFMicrofacetDistribution;
    var unnormalized_fuzz_normal_ff: vec3<f32>;
    var fuzz_normal_ff: vec3<f32>;
    var local_29: f32;

    (*prepared_1).view_direction = view_direction_54;
    cos_theta_7 = dot(view_direction_54, resolved_inputs_2.geometry_basis.n);
    let _e19 = openpbr_is_thin_walled(resolved_inputs_2);
    thin_walled_1 = _e19;
    let _e21 = cos_theta_7;
    back_facing = (_e21 < 0f);
    let _e25 = back_facing;
    let _e26 = thin_walled_1;
    inside_1 = (_e25 && !(_e26));
    specular_anisotropy_basis_ff = resolved_inputs_2.geometry_basis;
    openpbr_apply_anisotropy_rotation((&specular_anisotropy_basis_ff), resolved_inputs_2.specular_anisotropy_rotation_cos_sin);
    let _e33 = back_facing;
    if _e33 {
        {
            openpbr_invert_basis((&specular_anisotropy_basis_ff));
        }
    }
    let _e34 = specular_anisotropy_basis_ff;
    normal_ff_12 = _e34.n;
    coat_anisotropy_basis_ff = resolved_inputs_2.geometry_coat_basis;
    openpbr_apply_anisotropy_rotation((&coat_anisotropy_basis_ff), resolved_inputs_2.coat_anisotropy_rotation_cos_sin);
    if (dot(view_direction_54, resolved_inputs_2.geometry_coat_basis.n) < 0f) {
        openpbr_invert_basis((&coat_anisotropy_basis_ff));
    }
    let _e45 = coat_anisotropy_basis_ff;
    coat_normal_ff = _e45.n;
    let _e51 = inside_1;
    enter_coat = ((resolved_inputs_2.coat_weight > 0f) && !(_e51));
    let _e55 = enter_coat;
    if _e55 {
        local_23 = mix(exterior_ior, resolved_inputs_2.coat_ior, resolved_inputs_2.coat_weight);
    } else {
        local_23 = exterior_ior;
    }
    let _e60 = local_23;
    weighted_coat_ior = _e60;
    let _e62 = weighted_coat_ior;
    let _e64 = weighted_coat_ior;
    let _e67 = openpbr_apply_specular_weight_to_ior((resolved_inputs_2.specular_ior / _e64), resolved_inputs_2.specular_weight);
    weighted_specular_ior = (_e62 * _e67);
    let _e75 = inside_1;
    if _e75 {
        {
            let _e76 = weighted_specular_ior;
            relative_ior_for_refraction_1 = (exterior_ior / _e76);
            let _e78 = relative_ior_for_refraction_1;
            relative_ior_for_trans_reflection = _e78;
            let _e79 = weighted_specular_ior;
            relative_ior_for_opaque_reflection = (_e79 / exterior_ior);
        }
    } else {
        {
            let _e81 = weighted_specular_ior;
            relative_ior_for_refraction_1 = (_e81 / exterior_ior);
            let _e83 = enter_coat;
            if _e83 {
                {
                    let _e84 = weighted_coat_ior;
                    let _e85 = weighted_specular_ior;
                    let _e87 = weighted_specular_ior;
                    if ((_e84 > _e85) && (_e87 >= exterior_ior)) {
                        {
                            let _e90 = weighted_coat_ior;
                            let _e91 = weighted_specular_ior;
                            relative_ior_for_trans_reflection = (_e90 / _e91);
                        }
                    } else {
                        {
                            let _e93 = weighted_specular_ior;
                            let _e94 = weighted_coat_ior;
                            relative_ior_for_trans_reflection = (_e93 / _e94);
                        }
                    }
                    relative_coat_ior = (resolved_inputs_2.coat_ior / exterior_ior);
                }
            } else {
                {
                    let _e98 = relative_ior_for_refraction_1;
                    relative_ior_for_trans_reflection = _e98;
                }
            }
            let _e99 = relative_ior_for_trans_reflection;
            relative_ior_for_opaque_reflection = _e99;
        }
    }
    let _e102 = relative_ior_for_refraction_1;
    if (_e102 >= 1f) {
        {
            let _e105 = relative_ior_for_refraction_1;
            let _e106 = MinRefractionIorAboveOne;
            relative_ior_for_refraction_1 = max(_e105, _e106);
        }
    } else {
        {
            let _e109 = MinRefractionIorAboveOne;
            InverseMinRefractionIorAboveOne = (1f / _e109);
            let _e112 = relative_ior_for_refraction_1;
            let _e113 = InverseMinRefractionIorAboveOne;
            relative_ior_for_refraction_1 = min(_e112, _e113);
        }
    }
    let _e118 = openpbr_average(resolved_inputs_2.fuzz_color);
    let _e121 = FuzzEffectOnUnderlyingRoughness;
    fuzz_roughness_adjustment_factor = ((_e118 * resolved_inputs_2.fuzz_roughness) * _e121);
    let _e127 = openpbr_fourth_power(resolved_inputs_2.coat_roughness);
    let _e128 = fuzz_roughness_adjustment_factor;
    let _e130 = openpbr_fourth_power(resolved_inputs_2.fuzz_roughness);
    let _e134 = openpbr_fourth_root(min(1f, (_e127 + (_e128 * _e130))));
    adjusted_coat_roughness = mix(resolved_inputs_2.coat_roughness, _e134, resolved_inputs_2.fuzz_weight);
    let _e140 = relative_coat_ior;
    if (_e140 >= 1f) {
        let _e144 = relative_coat_ior;
        local_24 = (1f / _e144);
    } else {
        let _e146 = relative_coat_ior;
        local_24 = _e146;
    }
    let _e148 = local_24;
    coat_roughness_adjustment_factor = mix(1f, 0f, _e148);
    let _e154 = openpbr_fourth_power(resolved_inputs_2.specular_roughness);
    let _e155 = coat_roughness_adjustment_factor;
    let _e156 = adjusted_coat_roughness;
    let _e157 = openpbr_fourth_power(_e156);
    let _e161 = openpbr_fourth_root(min(1f, (_e154 + (_e155 * _e157))));
    adjusted_specular_roughness = mix(resolved_inputs_2.specular_roughness, _e161, resolved_inputs_2.coat_weight);
    let _e169 = MinMicrofacetRoughness;
    let _e170 = openpbr_square(_e169);
    MinMicrofacetAlpha = _e170;
    let _e172 = adjusted_specular_roughness;
    let _e173 = openpbr_square(_e172);
    specular_alpha_2 = _e173;
    let _e175 = specular_alpha_2;
    let _e177 = DeltaSpecularSupported;
    let _e178 = MinMicrofacetAlpha;
    let _e179 = openpbr_compute_anisotropic_alpha(_e175, resolved_inputs_2.specular_roughness_anisotropy, _e177, _e178);
    anisotropic_specular_alpha = _e179;
    let _e181 = adjusted_coat_roughness;
    let _e182 = openpbr_square(_e181);
    coat_alpha = _e182;
    let _e184 = coat_alpha;
    let _e186 = DeltaSpecularSupported;
    let _e187 = MinMicrofacetAlpha;
    let _e188 = openpbr_compute_anisotropic_alpha(_e184, resolved_inputs_2.coat_roughness_anisotropy, _e186, _e187);
    anisotropic_coat_alpha = _e188;
    non_trans = (1f - resolved_inputs_2.transmission_weight);
    non_sss = (1f - resolved_inputs_2.subsurface_weight);
    dielectric = (1f - resolved_inputs_2.base_metalness);
    let _e202 = non_trans;
    let _e203 = non_sss;
    let _e205 = dielectric;
    opaque_dielectric = ((_e202 * _e203) * _e205);
    let _e208 = dielectric;
    trans = (_e208 * resolved_inputs_2.transmission_weight);
    let _e212 = non_trans;
    let _e213 = dielectric;
    sss = ((_e212 * _e213) * resolved_inputs_2.subsurface_weight);
    darkened_metal = (resolved_inputs_2.base_metalness * resolved_inputs_2.specular_weight);
    weighted_base_color = (resolved_inputs_2.base_color * resolved_inputs_2.base_weight);
    if EnableMetallic {
        {
            let _e229 = weighted_base_color;
            let _e231 = openpbr_metal_average_fresnel_with_f82_tint(_e229, resolved_inputs_2.specular_color);
            metal_average_fresnel = _e231;
        }
    }
    let _e232 = relative_coat_ior;
    let _e233 = openpbr_average_fresnel(_e232);
    K_s = _e233;
    let _e237 = relative_coat_ior;
    let _e238 = openpbr_average_fresnel(_e237);
    let _e240 = relative_coat_ior;
    let _e241 = openpbr_square(_e240);
    K_r = (1f - ((1f - _e238) / _e241));
    let _e245 = relative_ior_for_opaque_reflection;
    let _e246 = openpbr_average_fresnel(_e245);
    specularity_opaque_dielectric = _e246;
    let _e248 = relative_ior_for_trans_reflection;
    let _e249 = openpbr_average_fresnel(_e248);
    specularity_sss_trans = _e249;
    let _e251 = opaque_dielectric;
    let _e252 = specularity_opaque_dielectric;
    let _e254 = sss;
    let _e255 = trans;
    let _e257 = specularity_sss_trans;
    specularity_dielectric = ((_e251 * _e252) + ((_e254 + _e255) * _e257));
    specularity_metal = resolved_inputs_2.base_metalness;
    let _e263 = specularity_dielectric;
    let _e264 = specularity_metal;
    specularity_base = (_e263 + _e264);
    let _e268 = adjusted_specular_roughness;
    let _e269 = specularity_base;
    effective_roughness_base = mix(1f, _e268, _e269);
    let _e272 = K_s;
    let _e273 = K_r;
    let _e274 = effective_roughness_base;
    K = mix(_e272, _e273, _e274);
    let _e277 = darkened_metal;
    let _e278 = metal_average_fresnel;
    base_albedo_from_metal = (_e277 * _e278);
    let _e281 = opaque_dielectric;
    let _e282 = weighted_base_color;
    let _e285 = specularity_opaque_dielectric;
    base_albedo_from_opaque_dielectric = (_e281 * mix(_e282, vec3(1f), vec3(_e285)));
    let _e290 = sss;
    base_albedo_from_sss = (_e290 * resolved_inputs_2.subsurface_color);
    let _e294 = trans;
    base_albedo_from_trans = vec3(_e294);
    let _e297 = base_albedo_from_metal;
    let _e298 = base_albedo_from_opaque_dielectric;
    let _e300 = base_albedo_from_sss;
    let _e302 = base_albedo_from_trans;
    E_b = (((_e297 + _e298) + _e300) + _e302);
    let _e306 = K;
    let _e311 = E_b;
    let _e312 = K;
    Delta = (vec3((1f - _e306)) / (vec3(1f) - (_e311 * _e312)));
    let _e319 = Delta;
    modulated_coat_darkening = mix(vec3(1f), _e319, vec3((resolved_inputs_2.coat_weight * resolved_inputs_2.coat_darkening)));
    let _e326 = anisotropic_specular_alpha;
    let _e327 = specular_anisotropy_basis_ff;
    let _e328 = specular_alpha_2;
    microfacet_distr_9 = OpenPBR_AnisotropicGGXSmithVNDFMicrofacetDistribution(_e326, _e327, _e328);
    let _e331 = trans;
    let _e332 = sss;
    trans_including_sss = (_e331 + _e332);
    let _e339 = inside_1;
    if _e339 {
        {
            let _e340 = trans_including_sss;
            scale_for_trans_reflection = vec3(_e340);
            let _e342 = scale_for_trans_reflection;
            thin_wall_aware_scale_for_trans_reflection = _e342;
            thin_wall_specular_transmission_albedo_scale = vec3(0f);
            let _e346 = opaque_dielectric;
            scale_for_opaque_reflection = (resolved_inputs_2.specular_color * _e346);
        }
    } else {
        {
            let _e349 = trans_including_sss;
            scale_for_trans_reflection = (resolved_inputs_2.specular_color * _e349);
            let _e351 = thin_walled_1;
            if _e351 {
                {
                    let _e353 = sss;
                    thin_wall_aware_scale_for_trans_reflection = (resolved_inputs_2.specular_color * _e353);
                    let _e356 = trans;
                    thin_wall_specular_transmission_albedo_scale = (resolved_inputs_2.specular_color * _e356);
                }
            } else {
                {
                    let _e358 = scale_for_trans_reflection;
                    thin_wall_aware_scale_for_trans_reflection = _e358;
                    thin_wall_specular_transmission_albedo_scale = vec3(0f);
                }
            }
            let _e362 = opaque_dielectric;
            scale_for_opaque_reflection = (resolved_inputs_2.specular_color * _e362);
        }
    }
    if (((EnableDispersion && (resolved_inputs_2.transmission_dispersion_scale > 0f)) && (resolved_inputs_2.transmission_dispersion_abbe_number > 0f)) && (resolved_inputs_2.base_metalness < 1f)) {
        {
            let _e384 = openpbr_safe_divide(resolved_inputs_2.transmission_dispersion_abbe_number, resolved_inputs_2.transmission_dispersion_scale, 0f);
            let _e386 = openpbr_safe_divide(20f, _e384, 0f);
            dispersion = _e386;
            loop {
                let _e389 = channel_2;
                if !((_e389 < OpenPBR_NumRgbChannels)) {
                    break;
                }
                {
                    let _e395 = channel_2;
                    wavelength = rgb_wavelengths_nm[_e395];
                    let _e398 = channel_2;
                    let _e400 = relative_ior_for_refraction_1;
                    let _e401 = dispersion;
                    let _e402 = wavelength;
                    let _e403 = openpbr_dispersion_adjusted_ior(_e400, _e401, _e402);
                    relative_ior_for_refraction_with_dispersion[_e398] = _e403;
                    let _e404 = channel_2;
                    let _e406 = relative_ior_for_trans_reflection;
                    let _e407 = relative_ior_for_refraction_1;
                    if (_e406 == _e407) {
                        let _e409 = channel_2;
                        let _e411 = relative_ior_for_refraction_with_dispersion[_e409];
                        local_25 = _e411;
                    } else {
                        let _e412 = relative_ior_for_trans_reflection;
                        let _e413 = dispersion;
                        let _e414 = wavelength;
                        let _e415 = openpbr_dispersion_adjusted_ior(_e412, _e413, _e414);
                        local_25 = _e415;
                    }
                    let _e417 = local_25;
                    relative_ior_for_trans_reflection_with_dispersion[_e404] = _e417;
                    let _e418 = channel_2;
                    let _e420 = relative_ior_for_opaque_reflection;
                    let _e421 = relative_ior_for_trans_reflection;
                    if (_e420 == _e421) {
                        let _e423 = channel_2;
                        let _e425 = relative_ior_for_trans_reflection_with_dispersion[_e423];
                        local_26 = _e425;
                    } else {
                        let _e426 = relative_ior_for_opaque_reflection;
                        let _e427 = dispersion;
                        let _e428 = wavelength;
                        let _e429 = openpbr_dispersion_adjusted_ior(_e426, _e427, _e428);
                        local_26 = _e429;
                    }
                    let _e431 = local_26;
                    relative_ior_for_opaque_reflection_with_dispersion[_e418] = _e431;
                }
                continuing {
                    let _e392 = channel_2;
                    channel_2 = (_e392 + 1i);
                }
            }
        }
    } else {
        {
            dispersion = 0f;
            let _e433 = relative_ior_for_refraction_1;
            relative_ior_for_refraction_with_dispersion = vec3(_e433);
            let _e435 = relative_ior_for_trans_reflection;
            relative_ior_for_trans_reflection_with_dispersion = vec3(_e435);
            let _e437 = relative_ior_for_opaque_reflection;
            relative_ior_for_opaque_reflection_with_dispersion = vec3(_e437);
        }
    }
    let _e439 = thin_walled_1;
    if _e439 {
        local_27 = 1f;
    } else {
        local_27 = 0f;
    }
    let _e443 = local_27;
    thin_wall_weight = _e443;
    let _e446 = thin_wall_weight;
    non_thin_wall_weight = (1f - _e446);
    let _e449 = thin_walled_1;
    if _e449 {
        let _e450 = cos_theta_7;
        local_28 = abs(_e450);
    } else {
        let _e452 = cos_theta_7;
        local_28 = _e452;
    }
    let _e454 = local_28;
    thin_wall_aware_cos_theta = _e454;
    let _e457 = thin_walled_1;
    let _e458 = thin_wall_aware_cos_theta;
    let _e459 = relative_ior_for_refraction_1;
    let _e460 = openpbr_compute_final_transmission_tint(volume_derived_props_1.transmission_tint, _e457, _e458, _e459);
    final_transmission_tint = _e460;
    let _e462 = trans;
    let _e463 = final_transmission_tint;
    tinted_trans = (_e462 * _e463);
    let _e466 = tinted_trans;
    let _e467 = sss;
    tinted_trans_including_sss = (_e466 + vec3(_e467));
    let _e471 = non_thin_wall_weight;
    let _e472 = tinted_trans_including_sss;
    thin_wall_aware_tinted_trans_including_sss = (_e471 * _e472);
    let _e477 = inside_1;
    if _e477 {
        {
            let _e478 = weighted_specular_ior;
            thin_film_exterior_ior = _e478;
            let _e479 = weighted_coat_ior;
            thin_film_interior_ior = vec3(_e479);
        }
    } else {
        {
            let _e481 = weighted_coat_ior;
            thin_film_exterior_ior = _e481;
            let _e482 = weighted_specular_ior;
            thin_film_interior_ior = vec3(_e482);
            let _e484 = dispersion;
            if (EnableThinFilm && (_e484 > 0f)) {
                {
                    loop {
                        let _e490 = channel_3;
                        if !((_e490 < OpenPBR_NumRgbChannels)) {
                            break;
                        }
                        {
                            let _e496 = channel_3;
                            let _e498 = channel_3;
                            let _e500 = thin_film_interior_ior[_e498];
                            let _e501 = dispersion;
                            let _e502 = channel_3;
                            let _e504 = openpbr_dispersion_adjusted_ior(_e500, _e501, rgb_wavelengths_nm[_e502]);
                            thin_film_interior_ior[_e496] = _e504;
                        }
                        continuing {
                            let _e493 = channel_3;
                            channel_3 = (_e493 + 1i);
                        }
                    }
                }
            }
        }
    }
    let _e505 = relative_ior_for_refraction_1;
    let _e507 = relative_ior_for_refraction_1;
    pane_ior = max(_e505, (1f / _e507));
    let _e512 = pane_ior;
    let _e516 = pane_ior;
    let _e519 = openpbr_square((_e516 - 0.5f));
    let _e521 = pane_ior;
    let _e522 = openpbr_cube(_e521);
    blur_of_pane = (((3.4f * (_e512 - 1f)) * _e519) / _e522);
    let _e525 = blur_of_pane;
    let _e526 = specular_alpha_2;
    alpha_through_pane = min((_e525 * _e526), 1f);
    let _e531 = blur_of_pane;
    let _e532 = anisotropic_specular_alpha;
    let _e534 = MinMicrofacetAlpha;
    anisotropic_alpha_through_pane = clamp((_e531 * _e532), vec2(_e534), vec2(1f));
    let _e546 = thin_walled_1;
    if _e546 {
        {
            let _e547 = relative_ior_for_trans_reflection;
            let _e548 = thin_wall_aware_cos_theta;
            let _e549 = openpbr_fresnel(_e547, _e548);
            front = _e549;
            let _e551 = relative_ior_for_refraction_1;
            let _e552 = thin_wall_aware_cos_theta;
            let _e553 = openpbr_fresnel(_e551, _e552);
            back = _e553;
            let _e555 = final_transmission_tint;
            let _e557 = front;
            let _e562 = final_transmission_tint;
            let _e563 = openpbr_square_1(_e562);
            let _e564 = front;
            let _e566 = back;
            crossed = ((_e555 * (1f - _e557)) / (vec3(1f) - ((_e563 * _e564) * _e566)));
            let _e571 = front;
            let _e573 = crossed;
            let _e574 = back;
            let _e576 = final_transmission_tint;
            let _e579 = front;
            window_reflectance = (vec3(_e571) + (((_e573 * _e574) * _e576) * (1f - _e579)));
            let _e584 = crossed;
            let _e586 = back;
            window_transmittance = (_e584 * (1f - _e586));
            let _e591 = specular_alpha_2;
            let _e592 = thin_wall_aware_cos_theta;
            let _e593 = openpbr_look_up_ideal_metal_energy_complement(_e591, _e592);
            kept_in_front = (1f - _e593);
            let _e597 = alpha_through_pane;
            let _e598 = thin_wall_aware_cos_theta;
            let _e599 = openpbr_look_up_ideal_metal_energy_complement(_e597, _e598);
            kept_behind = (1f - _e599);
            let _e602 = thin_wall_specular_transmission_albedo_scale;
            let _e603 = window_reflectance;
            let _e605 = kept_in_front;
            thin_wall_specular_reflection_albedo = ((_e602 * _e603) / vec3(_e605));
            let _e608 = trans;
            let _e609 = window_transmittance;
            let _e611 = kept_behind;
            thin_wall_specular_transmission_albedo = ((_e608 * _e609) / vec3(_e611));
        }
    }
    let _e620 = thin_walled_1;
    if _e620 {
        {
            thin_wall_subsurface_transmission_proportion = ((volume_derived_props_1.thin_wall_subsurface_anisotropy + 1f) * 0.5f);
            let _e628 = thin_wall_subsurface_transmission_proportion;
            thin_wall_subsurface_reflection_proportion = (1f - _e628);
            let _e631 = sss;
            thin_wall_subsurface_albedo = (_e631 * volume_derived_props_1.thin_wall_subsurface_color);
            let _e635 = thin_wall_subsurface_albedo;
            let _e636 = thin_wall_subsurface_transmission_proportion;
            thin_wall_subsurface_transmission_albedo = (_e635 * _e636);
            let _e638 = thin_wall_subsurface_albedo;
            let _e639 = thin_wall_subsurface_reflection_proportion;
            thin_wall_subsurface_reflection_albedo = (_e638 * _e639);
        }
    }
    if EnableThinWall {
        {
            let _e641 = normal_ff_12;
            let _e642 = anisotropic_alpha_through_pane;
            let _e643 = specular_anisotropy_basis_ff;
            let _e644 = alpha_through_pane;
            let _e646 = thin_wall_specular_transmission_albedo;
            openpbr_initialize_lobe_6((&(*prepared_1).fuzz_lobe.coating_lobe.base_lobe.thin_wall_specular_trans_lobe), _e641, OpenPBR_AnisotropicGGXSmithVNDFMicrofacetDistribution(_e642, _e643, _e644), _e646);
            let _e651 = normal_ff_12;
            let _e652 = thin_wall_subsurface_transmission_albedo;
            let _e654 = specular_alpha_2;
            let _e655 = relative_ior_for_opaque_reflection;
            openpbr_initialize_lobe_4((&(*prepared_1).fuzz_lobe.coating_lobe.base_lobe.thin_wall_diffuse_trans_lobe), _e651, view_direction_54, _e652, resolved_inputs_2.base_diffuse_roughness, _e654, _e655);
        }
    }
    thin_film_thickness_nm_2 = (resolved_inputs_2.thin_film_thickness * 1000f);
    let _e664 = relative_ior_for_trans_reflection_with_dispersion;
    let _e665 = relative_ior_for_opaque_reflection_with_dispersion;
    let _e666 = thin_wall_aware_scale_for_trans_reflection;
    let _e667 = scale_for_opaque_reflection;
    let _e668 = thin_wall_aware_tinted_trans_including_sss;
    let _e669 = weighted_base_color;
    let _e671 = darkened_metal;
    let _e673 = thin_film_thickness_nm_2;
    let _e674 = thin_film_exterior_ior;
    let _e676 = thin_film_interior_ior;
    let _e677 = thin_wall_specular_reflection_albedo;
    refl_trans_coeff_16 = OpenPBR_ComprehensiveReflectionTransmissionCoefficient(_e664, _e665, _e666, _e667, _e668, _e669, resolved_inputs_2.specular_color, _e671, resolved_inputs_2.thin_film_weight, _e673, _e674, resolved_inputs_2.thin_film_ior, _e676, rgb_wavelengths_nm, _e677);
    let _e680 = normal_ff_12;
    let _e681 = microfacet_distr_9;
    let _e682 = refl_trans_coeff_16;
    let _e683 = relative_ior_for_refraction_with_dispersion;
    openpbr_initialize_lobe((&(*prepared_1).fuzz_lobe.coating_lobe.base_lobe.specular_lobe), _e680, _e681, _e682, _e683, path_throughput_19);
    if EnableTranslucency {
        {
            let _e688 = normal_ff_12;
            let _e689 = specular_alpha_2;
            let _e690 = relative_ior_for_refraction_1;
            let _e691 = non_thin_wall_weight;
            let _e692 = scale_for_trans_reflection;
            let _e694 = thin_wall_aware_tinted_trans_including_sss;
            openpbr_initialize_lobe_2((&(*prepared_1).fuzz_lobe.coating_lobe.base_lobe.dielectric_mms_lobe), _e688, view_direction_54, _e689, _e690, (_e691 * _e692), _e694);
        }
    }
    if EnableMetallic {
        {
            let _e700 = specular_alpha_2;
            let _e701 = openpbr_look_up_ideal_metal_average_energy_complement(_e700);
            leaving = (1f - _e701);
            let _e704 = leaving;
            let _e707 = metal_average_fresnel;
            let _e709 = leaving;
            after_all_bounces = (vec3(_e704) / (vec3(1f) - (_e707 * (1f - _e709))));
            let _e716 = metal_average_fresnel;
            let _e717 = openpbr_square_1(_e716);
            let _e718 = after_all_bounces;
            let _e720 = darkened_metal;
            scale_for_metal_reflection = ((_e717 * _e718) * _e720);
            let _e723 = normal_ff_12;
            let _e724 = specular_alpha_2;
            let _e725 = scale_for_metal_reflection;
            openpbr_initialize_lobe_3((&(*prepared_1).fuzz_lobe.coating_lobe.base_lobe.metal_mms_lobe), _e723, view_direction_54, _e724, _e725);
        }
    }
    let _e730 = weighted_base_color;
    let _e731 = opaque_dielectric;
    diffuse_albedo_2 = (_e730 * _e731);
    let _e734 = diffuse_albedo_2;
    let _e735 = thin_wall_subsurface_reflection_albedo;
    thin_wall_aware_diffuse_albedo = (_e734 + _e735);
    let _e738 = normal_ff_12;
    let _e739 = thin_wall_aware_diffuse_albedo;
    let _e741 = specular_alpha_2;
    let _e742 = relative_ior_for_opaque_reflection;
    openpbr_initialize_lobe_1((&(*prepared_1).fuzz_lobe.coating_lobe.base_lobe.diffuse_lobe), _e738, view_direction_54, _e739, resolved_inputs_2.base_diffuse_roughness, _e741, _e742);
    openpbr_initialize_lobe_7((&(*prepared_1).fuzz_lobe.coating_lobe.base_lobe), view_direction_54, path_throughput_19);
    if EnableSheenAndCoat {
        {
            let _e750 = relative_coat_ior;
            coat_refl_trans_coeff = OpenPBR_IorReflectionCoefficient(_e750);
            let _e753 = anisotropic_coat_alpha;
            let _e754 = coat_anisotropy_basis_ff;
            let _e755 = coat_alpha;
            coat_microfacet_distr = OpenPBR_AnisotropicGGXSmithVNDFMicrofacetDistribution(_e753, _e754, _e755);
            let _e758 = coat_normal_ff;
            let _e759 = coat_microfacet_distr;
            let _e760 = coat_refl_trans_coeff;
            openpbr_initialize_lobe_8((&(*prepared_1).fuzz_lobe.coating_lobe.coat_reflection_lobe), _e758, _e759, _e760);
            let _e764 = coat_normal_ff;
            let _e767 = modulated_coat_darkening;
            let _e768 = inside_1;
            openpbr_initialize_lobe_9((&(*prepared_1).fuzz_lobe.coating_lobe), _e764, view_direction_54, resolved_inputs_2.coat_color, resolved_inputs_2.coat_weight, _e767, _e768);
            let _e771 = normal_ff_12;
            let _e772 = coat_normal_ff;
            unnormalized_fuzz_normal_ff = mix(_e771, _e772, vec3(resolved_inputs_2.coat_weight));
            let _e777 = unnormalized_fuzz_normal_ff;
            let _e778 = openpbr_fast_normalize_1(_e777);
            fuzz_normal_ff = _e778;
            loop {
                {
                }
                if true {
                    break;
                }
            }
            let _e781 = fuzz_normal_ff;
            let _e784 = inside_1;
            if _e784 {
                local_29 = 0f;
            } else {
                local_29 = resolved_inputs_2.fuzz_weight;
            }
            let _e788 = local_29;
            openpbr_initialize_lobe_10((&(*prepared_1).fuzz_lobe), _e781, view_direction_54, resolved_inputs_2.fuzz_roughness, resolved_inputs_2.fuzz_color, _e788);
            return;
        }
    } else {
        return;
    }
}

fn openpbr_compute_emission(resolved_inputs_3: OpenPBR_ResolvedInputs, prepared_2: OpenPBR_PreparedBsdf) -> vec3<f32> {
    var cos_theta_8: f32;
    var back_facing_1: bool;
    var inside_2: bool;
    var result_3: vec3<f32>;

    if ((resolved_inputs_3.emission_luminance == 0f) || all((resolved_inputs_3.emission_color == vec3(0f)))) {
        return vec3(0f);
    }
    cos_theta_8 = dot(prepared_2.view_direction, resolved_inputs_3.geometry_basis.n);
    let _e19 = cos_theta_8;
    back_facing_1 = (_e19 < 0f);
    let _e23 = back_facing_1;
    let _e24 = openpbr_is_thin_walled(resolved_inputs_3);
    inside_2 = (_e23 && !(_e24));
    let _e28 = inside_2;
    if _e28 {
        return vec3(0f);
    }
    result_3 = (resolved_inputs_3.emission_luminance * resolved_inputs_3.emission_color);
    if EnableSheenAndCoat {
        {
            if (resolved_inputs_3.coat_weight > 0f) {
                let _e38 = result_3;
                let _e41 = openpbr_base_layer_scale_incoming(prepared_2.fuzz_lobe.coating_lobe);
                result_3 = (_e38 * _e41);
            }
            if (resolved_inputs_3.fuzz_weight > 0f) {
                let _e46 = result_3;
                let _e48 = openpbr_base_layer_scale_incoming_1(prepared_2.fuzz_lobe);
                result_3 = (_e46 * vec3(_e48));
            }
        }
    }
    let _e51 = result_3;
    return _e51;
}

fn openpbr_prepare_emission(resolved_inputs_4: OpenPBR_ResolvedInputs, prepared_3: ptr<function, OpenPBR_PreparedBsdf>) {
    let _e3 = (*prepared_3);
    let _e4 = openpbr_compute_emission(resolved_inputs_4, _e3);
    (*prepared_3).emission = _e4;
    return;
}

fn openpbr_prepare_impl(resolved_inputs_5: OpenPBR_ResolvedInputs, path_throughput_20: vec3<f32>, rgb_wavelengths_nm_1: vec3<f32>, exterior_ior_1: f32, view_direction_55: vec3<f32>) -> OpenPBR_PreparedBsdf {
    var prepared_4: OpenPBR_PreparedBsdf;
    var volume_derived_props_2: OpenPBR_VolumeDerivedProps;
    var VolumesEnabled: bool = true;

    let _e9 = VolumesEnabled;
    openpbr_prepare_volume(resolved_inputs_5, (&volume_derived_props_2), (&prepared_4), _e9);
    let _e10 = volume_derived_props_2;
    openpbr_prepare_lobes(resolved_inputs_5, _e10, (&prepared_4), path_throughput_20, rgb_wavelengths_nm_1, exterior_ior_1, view_direction_55);
    openpbr_prepare_emission(resolved_inputs_5, (&prepared_4));
    let _e11 = prepared_4;
    return _e11;
}

fn openpbr_eval_impl(prepared_5: OpenPBR_PreparedBsdf, light_direction_39: vec3<f32>) -> OpenPBR_DiffuseSpecular {
    var local_30: OpenPBR_DiffuseSpecular;

    if EnableSheenAndCoat {
        let _e5 = openpbr_calculate_lobe_value_10(prepared_5.fuzz_lobe, prepared_5.view_direction, light_direction_39);
        local_30 = _e5;
    } else {
        let _e10 = openpbr_calculate_lobe_value_7(prepared_5.fuzz_lobe.coating_lobe.base_lobe, prepared_5.view_direction, light_direction_39);
        local_30 = _e10;
    }
    let _e12 = local_30;
    return _e12;
}

fn openpbr_sample_impl(prepared_6: OpenPBR_PreparedBsdf, rand_17: vec3<f32>, light_direction_40: ptr<function, vec3<f32>>, weight_18: ptr<function, OpenPBR_DiffuseSpecular>, pdf_12: ptr<function, f32>, sampled_type_12: ptr<function, u32>) {
    var local_31: bool;
    var valid_sample_1: bool;

    if EnableSheenAndCoat {
        let _e9 = openpbr_sample_lobe_10(prepared_6.fuzz_lobe, rand_17, prepared_6.view_direction, light_direction_40, weight_18, pdf_12, sampled_type_12);
        local_31 = _e9;
    } else {
        let _e14 = openpbr_sample_lobe_7(prepared_6.fuzz_lobe.coating_lobe.base_lobe, rand_17, prepared_6.view_direction, light_direction_40, weight_18, pdf_12, sampled_type_12);
        local_31 = _e14;
    }
    let _e16 = local_31;
    valid_sample_1 = _e16;
    loop {
        {
        }
        if true {
            break;
        }
    }
    let _e19 = valid_sample_1;
    if !(_e19) {
        {
            (*pdf_12) = 0f;
            return;
        }
    } else {
        return;
    }
}

fn openpbr_pdf_impl(prepared_7: OpenPBR_PreparedBsdf, light_direction_41: vec3<f32>) -> f32 {
    var local_32: f32;

    if EnableSheenAndCoat {
        let _e5 = openpbr_calculate_lobe_pdf_10(prepared_7.fuzz_lobe, prepared_7.view_direction, light_direction_41);
        local_32 = _e5;
    } else {
        let _e10 = openpbr_calculate_lobe_pdf_7(prepared_7.fuzz_lobe.coating_lobe.base_lobe, prepared_7.view_direction, light_direction_41);
        local_32 = _e10;
    }
    let _e12 = local_32;
    return _e12;
}

fn openpbr_prepare(resolved_inputs_6: OpenPBR_ResolvedInputs, path_throughput_21: vec3<f32>, rgb_wavelengths_nm_2: vec3<f32>, exterior_ior_2: f32, view_direction_56: vec3<f32>) -> OpenPBR_PreparedBsdf {
    let _e5 = openpbr_prepare_impl(resolved_inputs_6, path_throughput_21, rgb_wavelengths_nm_2, exterior_ior_2, view_direction_56);
    return _e5;
}

fn openpbr_eval(prepared_8: OpenPBR_PreparedBsdf, light_direction_42: vec3<f32>) -> OpenPBR_DiffuseSpecular {
    let _e2 = openpbr_eval_impl(prepared_8, light_direction_42);
    return _e2;
}

fn openpbr_sample(prepared_9: OpenPBR_PreparedBsdf, rand_18: vec3<f32>, light_direction_43: ptr<function, vec3<f32>>, weight_19: ptr<function, OpenPBR_DiffuseSpecular>, pdf_13: ptr<function, f32>, sampled_type_13: ptr<function, u32>) {
    openpbr_sample_impl(prepared_9, rand_18, light_direction_43, weight_19, pdf_13, sampled_type_13);
    return;
}

fn openpbr_pdf(prepared_10: OpenPBR_PreparedBsdf, light_direction_44: vec3<f32>) -> f32 {
    let _e2 = openpbr_pdf_impl(prepared_10, light_direction_44);
    return _e2;
}
