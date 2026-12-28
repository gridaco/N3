// What this crate asks of a Hydra scene, wherever it comes from. The answers are described
// in bridge.rs.
#pragma once

#include <memory>
#include <vector>

#include <pxr/base/gf/matrix4d.h>
#include <pxr/base/gf/quatf.h>
#include <pxr/base/gf/quath.h>
#include <pxr/base/gf/vec3f.h>
#include <pxr/base/vt/array.h>
#include <pxr/base/vt/value.h>
#include <pxr/imaging/hd/dataSource.h>
#include <pxr/imaging/hd/sceneIndex.h>

#include "rust/cxx.h"

namespace n3::hydra {

// Written by cxx from bridge.rs.
struct Bones;
struct Camera;
struct Light;
struct Curves;
struct Mesh;
struct Network;
struct Prim;
struct Prototype;
struct RenderSettings;
struct Solid;
struct Topology;
struct Values;

class Watch;

// Some of the primvars of a thing.
class Primvars {
  public:
    Primvars(const pxr::HdContainerDataSourceHandle &thing, rust::Slice<const rust::Str> names);

    bool same(const Primvars &other, rust::Str name) const;
    size_t count(rust::Str name) const;
    Values values(rust::Str name) const;
    rust::Vec<int32_t> indices(rust::Str name) const;

  private:
    struct Primvar {
        pxr::TfToken name;
        // As the file has it. With indices, these say which value each place gets.
        pxr::VtValue value;
        pxr::VtIntArray indices;
        // Works out one value for each place.
        pxr::HdSampledDataSourceHandle spread_out;
        pxr::TfToken spread;
        pxr::TfToken color_space;
    };

    const Primvar &named(rust::Str name) const;

    std::vector<Primvar> all_;
};

// The lists that place the copies of an instancer.
class Steps {
  public:
    explicit Steps(const pxr::HdContainerDataSourceHandle &instancer);

    rust::Slice<const float> translations() const;
    rust::Slice<const float> scales() const;
    rust::Slice<const double> matrices() const;
    size_t turns() const;
    std::array<float, 4> turn(size_t place) const;
    rust::Slice<const uint8_t> turns_as_bytes() const;

  private:
    pxr::VtVec3fArray translations_;
    pxr::VtVec3fArray scales_;
    pxr::VtMatrix4dArray matrices_;
    // At most one of the two has something.
    pxr::VtQuathArray half_turns_;
    pxr::VtQuatfArray float_turns_;
};

class Hydra {
  public:
    // Meshes that are to be smoothed can be shown as the cages they are in the file.
    Hydra(const pxr::HdSceneIndexBaseRefPtr &scene, bool shows_cages);

    std::unique_ptr<Watch> watch() const;
    bool is_same(const Hydra &other) const { return given_ == other.given_; }

    Prim prim(rust::Str path) const;
    Mesh mesh(rust::Str path) const;
    Curves curves(rust::Str path) const;
    Solid solid(rust::Str path) const;
    std::unique_ptr<Primvars> primvars(rust::Str path, rust::Slice<const rust::Str> names) const;
    Bones bones(rust::Str path) const;
    rust::Vec<rust::String> wrong_about_animation(rust::Str path) const;
    Topology topology(rust::Str instancer) const;
    rust::Vec<bool> shown(rust::Str instancer) const;
    std::unique_ptr<Steps> steps(rust::Str instancer) const;
    Light light(rust::Str path) const;
    Camera camera(rust::Str path) const;
    RenderSettings render_settings() const;
    rust::Vec<Network> networks(rust::Str material) const;
    rust::Vec<int32_t> faces(rust::Str part) const;

  private:
    pxr::HdSceneIndexBaseRefPtr given_;
    // The same, but points that a skeleton moves are where it has moved them.
    pxr::HdSceneIndexBaseRefPtr scene_;
    bool shows_cages_;
};

std::array<float, 3> color_of_temperature(float kelvin);
bool make_linear_rec709(rust::Slice<float> colors, rust::Str from);
std::array<uint64_t, 2> fingerprint(rust::Slice<const uint8_t> bytes, std::array<uint64_t, 2> before);

} // namespace n3::hydra
