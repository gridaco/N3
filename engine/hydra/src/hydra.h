// What this crate asks of OpenUSD. The answers are described in bridge.rs.
#pragma once

#include <memory>

#include <pxr/imaging/hd/sceneIndex.h>
#include <pxr/usd/usd/stage.h>
#include <pxr/usdImaging/usdImaging/sceneIndex.h>

#include "rust/cxx.h"

namespace n3::hydra {

// Written by cxx from bridge.rs.
struct Camera;
struct Copies;
struct Light;
struct Mesh;
struct Prim;
struct Problem;
struct RenderSettings;
struct Solid;
struct Values;

class Scene {
  public:
    explicit Scene(const pxr::UsdStageRefPtr &stage);

    double meters_per_unit() const;
    rust::String up_axis() const;
    rust::Vec<Problem> problems() const;

    void show_frame(double frame) const;

    rust::Vec<Prim> prims() const;

    Mesh mesh(rust::Str path) const;
    Solid solid(rust::Str path) const;
    Values triples(rust::Str path, rust::Str name) const;
    Values singles(rust::Str path, rust::Str name) const;
    Copies copies(rust::Str instancer) const;
    rust::Vec<int32_t> copies_of(rust::Str instancer, rust::Str prototype) const;
    Light light(rust::Str path) const;
    Camera camera(rust::Str path) const;
    RenderSettings render_settings() const;

  private:
    pxr::UsdStageRefPtr stage_;
    pxr::UsdImagingSceneIndexRefPtr hydra_;
};

std::unique_ptr<Scene> open(rust::Str path);

std::array<float, 3> color_of_temperature(float kelvin);
bool make_linear_rec709(rust::Slice<float> colors, rust::Str from);

} // namespace n3::hydra
