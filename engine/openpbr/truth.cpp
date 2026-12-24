// Runs Adobe's OpenPBR code as C++ on the processor and writes down what the graphics card
// must find as well. It also packs the lookup tables for the card.
//
//     truth TABLES CASES
//
// TABLES gets half floats: eight flat tables of 32 by 32 entries with four numbers each, in
// the order of Adobe's IDs, and then two deep ones of 32 by 32 by 32 with one number each.
// The flat tables 0 and 3 are the deep ones and stay empty.
//
// CASES gets floats: for each case first what goes in, and then what comes out.

#include <algorithm>
#include <cstdint>
#include <cstdio>
#include <vector>

#include <glm/glm.hpp>

#include "openpbr.h"

namespace {

constexpr int SIDE = 32;
constexpr int KINDS = 10;
constexpr int EACH = 32;

using Half = _Float16;

// The same numbers on every computer (SplitMix64).
class Random {
  public:
    float unit()
    {
        state_ += 0x9e3779b97f4a7c15;
        uint64_t z = state_;
        z = (z ^ (z >> 30)) * 0xbf58476d1ce4e5b9;
        z = (z ^ (z >> 27)) * 0x94d049bb133111eb;
        return float((z ^ (z >> 31)) >> 40) / float(1 << 24);
    }
    float within(float low, float high) { return low + (high - low) * unit(); }
    float or_nothing() { return unit() < 0.5f ? 0.0f : unit(); }
    // Smoother than this, a reflection is so sharp that single precision cannot tell how
    // likely a direction is.
    float roughness() { return within(0.03f, 1.0f); }
    vec3 color()
    {
        float r = unit(), g = unit(), b = unit();
        return vec3(r, g, b);
    }
    vec3 direction(bool can_be_below)
    {
        float z = within(can_be_below ? -0.999f : 0.02f, 0.999f);
        float angle = 6.2831853f * unit();
        float across = sqrtf(1.0f - z * z);
        return vec3(across * cosf(angle), across * sinf(angle), z);
    }

  private:
    uint64_t state_ = 7;
};

enum Kind { PLASTIC, METAL, COAT, FUZZ, GLASS, THIN_WALL, FILM, DISPERSION, SKIN, EVERYTHING };

// A material that surely has what its kind is about.
OpenPBR_ResolvedInputs material(Kind kind, Random& random)
{
    auto weight = [&](bool is_it) {
        bool has = is_it || (kind == EVERYTHING && random.unit() < 0.5f);
        return has ? random.within(0.05f, 1.0f) : 0.0f;
    };
    OpenPBR_ResolvedInputs m = openpbr_make_default_resolved_inputs();
    m.base_weight = random.within(0.5f, 1.0f);
    m.base_color = random.color();
    m.base_diffuse_roughness = random.unit();
    m.base_metalness = weight(kind == METAL);
    m.subsurface_weight = weight(kind == SKIN);
    m.subsurface_color = random.color();
    m.subsurface_radius = random.within(0.01f, 2.0f);
    m.subsurface_radius_scale = random.color();
    m.subsurface_scatter_anisotropy = random.within(-0.9f, 0.9f);
    m.specular_weight = random.within(0.2f, 1.0f);
    m.specular_color = random.color();
    m.specular_roughness = random.roughness();
    m.specular_roughness_anisotropy = random.or_nothing();
    m.specular_ior = random.within(1.05f, 2.4f);
    m.coat_weight = weight(kind == COAT);
    m.coat_color = random.color();
    m.coat_roughness = random.roughness();
    m.coat_roughness_anisotropy = random.or_nothing();
    m.coat_ior = random.within(1.05f, 2.0f);
    m.coat_darkening = random.unit();
    m.fuzz_weight = weight(kind == FUZZ);
    m.fuzz_color = random.color();
    m.fuzz_roughness = random.within(0.05f, 1.0f);
    m.transmission_weight = weight(kind == GLASS || kind == THIN_WALL || kind == DISPERSION);
    m.transmission_color = random.color();
    m.transmission_depth = random.unit() < 0.5f ? 0.0f : random.within(0.01f, 2.0f);
    m.transmission_scatter = random.color();
    m.transmission_scatter_anisotropy = random.within(-0.9f, 0.9f);
    m.transmission_dispersion_scale = weight(kind == DISPERSION);
    m.transmission_dispersion_abbe_number = random.within(10.0f, 60.0f);
    m.thin_film_weight = weight(kind == FILM);
    m.thin_film_thickness = random.within(0.05f, 1.0f);
    m.thin_film_ior = random.within(1.1f, 2.2f);
    m.emission_luminance = random.within(0.0f, 10.0f);
    m.emission_color = random.color();
    m.geometry_thin_walled = kind == THIN_WALL || (kind == EVERYTHING && random.unit() < 0.3f);
    return m;
}

class File {
  public:
    explicit File(const char* path) : file_(fopen(path, "wb")) {}
    ~File() { fclose(file_); }
    template <typename Number>
    void put(const std::vector<Number>& numbers)
    {
        fwrite(numbers.data(), sizeof(Number), numbers.size(), file_);
    }
    void put(float number) { fwrite(&number, sizeof number, 1, file_); }
    void put(vec3 color)
    {
        put(color.x);
        put(color.y);
        put(color.z);
    }

  private:
    FILE* file_;
};

// In the order of `Material` in material.wgsl.
void put(File& file, const OpenPBR_ResolvedInputs& m)
{
    file.put(m.base_color);
    file.put(m.base_weight);
    file.put(m.specular_color);
    file.put(m.specular_weight);
    file.put(m.coat_color);
    file.put(m.coat_weight);
    file.put(m.fuzz_color);
    file.put(m.fuzz_weight);
    file.put(m.transmission_color);
    file.put(m.transmission_weight);
    file.put(m.transmission_scatter);
    file.put(m.transmission_depth);
    file.put(m.subsurface_color);
    file.put(m.subsurface_weight);
    file.put(m.subsurface_radius_scale);
    file.put(m.subsurface_radius);
    file.put(m.emission_color);
    file.put(m.emission_luminance);
    file.put(m.base_diffuse_roughness);
    file.put(m.base_metalness);
    file.put(m.specular_roughness);
    file.put(m.specular_roughness_anisotropy);
    file.put(m.specular_ior);
    file.put(m.coat_roughness);
    file.put(m.coat_roughness_anisotropy);
    file.put(m.coat_ior);
    file.put(m.coat_darkening);
    file.put(m.fuzz_roughness);
    file.put(m.subsurface_scatter_anisotropy);
    file.put(m.transmission_scatter_anisotropy);
    file.put(m.transmission_dispersion_scale);
    file.put(m.transmission_dispersion_abbe_number);
    file.put(m.thin_film_weight);
    file.put(m.thin_film_thickness);
    file.put(m.thin_film_ior);
    file.put(m.geometry_opacity);
    file.put(m.geometry_thin_walled ? 1.0f : 0.0f);
    file.put(0.0f);
}

// Everything Adobe's code says about one material and one direction of view.
struct Answer {
    vec3 direction = vec3(0.0f);
    vec3 weight = vec3(0.0f);
    float chance = 0.0f;
    vec3 elsewhere;
    float chance_elsewhere;
    vec3 emission;
    // What light meets behind the surface.
    vec3 extinction;
    vec3 albedo;
    float anisotropy;
};

Answer answer(const OpenPBR_ResolvedInputs& settings, vec3 view, vec3 random, vec3 elsewhere)
{
    OpenPBR_PreparedBsdf prepared =
        openpbr_prepare(settings, vec3(1.0f), OpenPBR_BaseRgbWavelengths_nm, OpenPBR_VacuumIor, view);
    Answer answer;
    vec3 direction;
    OpenPBR_DiffuseSpecular weight;
    OpenPBR_BsdfLobeType lobe;
    openpbr_sample(prepared, random, direction, weight, answer.chance, lobe);
    if (answer.chance > 0.0f) {
        answer.direction = direction;
        answer.weight = weight.diffuse + weight.specular;
    }
    OpenPBR_DiffuseSpecular there = openpbr_eval(prepared, elsewhere);
    answer.elsewhere = there.diffuse + there.specular;
    answer.chance_elsewhere = openpbr_pdf(prepared, elsewhere);
    answer.emission = prepared.emission;
    answer.extinction = prepared.volume.extinction_coefficient;
    answer.albedo = prepared.volume.albedo;
    answer.anisotropy = prepared.volume.anisotropy;
    return answer;
}

bool are_close(vec3 a, vec3 b)
{
    float size = std::max({1e-3f, fabsf(a.x), fabsf(a.y), fabsf(a.z)});
    vec3 off = abs(a - b) / size;
    return std::max({off.x, off.y, off.z}) < 0.005f;
}

// Random numbers choose the layer that sends the light on. Close to the border between two
// of them, and where light just grazes the surface, rounding decides. Such a case would say
// nothing about the code.
bool hinges_on_rounding(const OpenPBR_ResolvedInputs& settings, vec3 view, vec3 random, vec3 elsewhere)
{
    Answer right = answer(settings, view, random, elsewhere);
    for (float step : {-3e-4f, 3e-4f}) {
        vec3 beside = clamp(random + step, 0.0f, 0.9999f);
        Answer other = answer(settings, view, beside, elsewhere);
        if (!are_close(right.direction, other.direction) || !are_close(right.weight, other.weight)
            || !are_close(vec3(right.chance), vec3(other.chance)))
            return true;
    }
    return false;
}

void write_cases(const char* path)
{
    File file(path);
    Random random;
    for (int i = 0; i < KINDS * EACH; ++i) {
        Kind kind = Kind(i / EACH);
        bool can_be_below = kind == GLASS || kind == THIN_WALL || kind == DISPERSION || kind == EVERYTHING;
        OpenPBR_ResolvedInputs settings;
        vec3 view, numbers, elsewhere;
        do {
            settings = material(kind, random);
            view = random.direction(can_be_below);
            numbers = random.color();
            elsewhere = random.direction(can_be_below);
        } while (hinges_on_rounding(settings, view, numbers, elsewhere));

        put(file, settings);
        file.put(view);
        file.put(numbers);
        file.put(elsewhere);
        Answer right = answer(settings, view, numbers, elsewhere);
        file.put(right.direction);
        file.put(right.weight);
        file.put(right.chance);
        file.put(right.elsewhere);
        file.put(right.chance_elsewhere);
        file.put(right.emission);
        file.put(right.extinction);
        file.put(right.albedo);
        file.put(right.anisotropy);
    }
}

void write_tables(const char* path)
{
    constexpr int FLAT = SIDE * SIDE;
    constexpr int DEEP = FLAT * SIDE;
    auto share = [](auto entry) { return Half(float(entry) / 65535.0f); };

    std::vector<Half> flat(8 * FLAT * 4, Half(0));
    auto lay = [&](int id, const auto& table, int length) {
        for (int i = 0; i < FLAT; ++i)
            flat[(id * FLAT + i) * 4] = share(table[i % length]);
    };
    lay(OpenPBR_LutId_IdealDielectricAverageEnergyComplement, OpenPBR_IdealDielectricAverageEnergyComplement_Array, FLAT);
    lay(OpenPBR_LutId_IdealDielectricReflectionRatio, OpenPBR_IdealDielectricReflectionRatio_Array, FLAT);
    lay(OpenPBR_LutId_OpaqueDielectricAverageEnergyComplement, OpenPBR_OpaqueDielectricAverageEnergyComplement_Array, FLAT);
    lay(OpenPBR_LutId_IdealMetalEnergyComplement, OpenPBR_IdealMetalEnergyComplement_Array, FLAT);
    // This one is a single line, so all lines are the same.
    lay(OpenPBR_LutId_IdealMetalAverageEnergyComplement, OpenPBR_IdealMetalAverageEnergyComplement_Array, SIDE);
    for (int i = 0; i < FLAT; ++i)
        for (int number = 0; number < 3; ++number)
            flat[(OpenPBR_LutId_LTC * FLAT + i) * 4 + number] = Half(OpenPBR_LTC_Array[i][number]);

    std::vector<Half> deep;
    for (int i = 0; i < DEEP; ++i)
        deep.push_back(share(OpenPBR_IdealDielectricEnergyComplement_Array[i]));
    for (int i = 0; i < DEEP; ++i)
        deep.push_back(share(OpenPBR_OpaqueDielectricEnergyComplement_Array[i]));

    File file(path);
    file.put(flat);
    file.put(deep);
}

} // namespace

int main(int count, char** names)
{
    if (count != 3)
        return 2;
    write_tables(names[1]);
    write_cases(names[2]);
}
