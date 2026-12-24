// The USD side: an open file, and the few things we ever change about it.
#pragma once

#include <array>
#include <memory>

#include <pxr/usd/usd/stage.h>
#include <pxr/usdImaging/usdImaging/sceneIndex.h>

#include "n3-hydra/src/hydra.h"
#include "rust/cxx.h"

namespace n3::hydra {

// Written by cxx from bridge.rs.
struct Problem;

class Stage {
  public:
    explicit Stage(const pxr::UsdStageRefPtr &stage);

    std::unique_ptr<Hydra> hydra() const;
    double meters_per_unit() const;
    rust::String up_axis() const;
    rust::Vec<Problem> problems() const;

    void show_frame(double frame);
    void hand_on_changes() const;

    std::array<double, 16> to_world(rust::Str path) const;
    std::array<double, 16> parent_to_world(rust::Str path) const;
    void set_to_parent(rust::Str path, std::array<double, 16> rows) const;
    rust::String outermost(rust::Str path) const;

    // For tests only.
    void overlay(rust::Str text);
    std::unique_ptr<Stage> again() const;

  private:
    pxr::UsdPrim something(rust::Str path) const;
    pxr::UsdPrim movable(rust::Str path) const;

    pxr::UsdStageRefPtr stage_;
    pxr::UsdImagingSceneIndexRefPtr hydra_;
    pxr::UsdTimeCode frame_;
    pxr::SdfLayerRefPtr overlay_;
};

std::unique_ptr<Stage> open(rust::Str path);

} // namespace n3::hydra
