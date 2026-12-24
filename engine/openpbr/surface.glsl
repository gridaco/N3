// Adobe's OpenPBR code the way the renderer uses it. make.py turns this into WGSL.

#define OPENPBR_LANGUAGE_TARGET_GLSL 1
#define OPENPBR_USE_TEXTURE_LUTS 1
#define OPENPBR_SAMPLE_2D_TEXTURE(id, uv) flat_table(id, uv)
#define OPENPBR_SAMPLE_3D_TEXTURE(id, uvw) deep_table(id, uvw)
#define OPENPBR_GET_SPECIALIZATION_CONSTANT(name) name

// Every material works while all of them are on. A program that leaves out what its
// materials do not use is up to twenty times as fast.
layout(constant_id = 0) const bool EnableSheenAndCoat = true;
layout(constant_id = 1) const bool EnableDispersion = true;
layout(constant_id = 2) const bool EnableTranslucency = true;
layout(constant_id = 3) const bool EnableMetallic = true;
layout(constant_id = 4) const bool EnableThinFilm = true;
layout(constant_id = 5) const bool EnableThinWall = true;

layout(set = 1, binding = 10) uniform texture2DArray openpbr_flat_tables;
layout(set = 1, binding = 11) uniform texture3D openpbr_ideal_table;
layout(set = 1, binding = 12) uniform texture3D openpbr_opaque_table;
layout(set = 1, binding = 13) uniform sampler openpbr_between;

vec4 flat_table(int id, vec2 uv)
{
    return textureLod(sampler2DArray(openpbr_flat_tables, openpbr_between), vec3(uv, float(id)), 0.0);
}

vec4 deep_table(int id, vec3 uvw)
{
    if (id == 0)
        return textureLod(sampler3D(openpbr_ideal_table, openpbr_between), uvw, 0.0);
    return textureLod(sampler3D(openpbr_opaque_table, openpbr_between), uvw, 0.0);
}

#include "openpbr.h"

layout(local_size_x = 1) in;

// Only calls everything that the renderer needs. What is not reached from here is left
// out, and in the end so is this function.
void main()
{
    OpenPBR_ResolvedInputs inputs = openpbr_make_default_resolved_inputs();
    OpenPBR_PreparedBsdf prepared = openpbr_prepare(inputs, vec3(1.0), OpenPBR_BaseRgbWavelengths_nm, OpenPBR_VacuumIor, vec3(0.0, 0.0, 1.0));
    vec3 light_direction;
    OpenPBR_DiffuseSpecular weight;
    float pdf;
    OpenPBR_BsdfLobeType sampled_type;
    openpbr_sample(prepared, vec3(0.5), light_direction, weight, pdf, sampled_type);
    weight = openpbr_eval(prepared, light_direction);
    pdf = openpbr_pdf(prepared, light_direction);
}
