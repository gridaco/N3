// The USD side: an open file, and the few things we ever change about it.
#pragma once

#include <array>
#include <memory>
#include <unordered_set>

#include <pxr/base/tf/weakBase.h>
#include <pxr/imaging/hd/sceneIndexObserver.h>
#include <pxr/usd/usd/notice.h>
#include <pxr/usd/usd/stage.h>
#include <pxr/usdImaging/usdImaging/sceneIndex.h>

#include "n3-hydra/src/completed.h"
#include "n3-hydra/src/hydra.h"
#include "n3-hydra/src/loops.h"
#include "n3-hydra/src/mended.h"
#include "rust/cxx.h"

namespace n3::hydra {

// Written by cxx from bridge.rs.
struct Frames;
struct Problem;
struct PrimInfo;
struct Inspection;
struct SourceMesh;

// A material stands for all that the file has below it, so Hydra has nothing there. But OpenUSD can
// put something there when things change, or leave it there when something turns into a material.
// Copies can also be made of something that is kept there. That is there, but OpenUSD does not say
// that it is new when everything around it is. This notices all of it.
class BelowMaterials : public pxr::HdSceneIndexObserver {
  public:
    explicit BelowMaterials(const pxr::HdSceneIndexBaseRefPtr &scene);
    ~BelowMaterials() override;

    // Whether something could have come there since the last time.
    bool is_something_new();

    void PrimsAdded(const pxr::HdSceneIndexBase &sender, const AddedPrimEntries &entries) override;
    void PrimsRemoved(const pxr::HdSceneIndexBase &sender, const RemovedPrimEntries &entries) override;
    void PrimsDirtied(const pxr::HdSceneIndexBase &sender, const DirtiedPrimEntries &entries) override;
    void PrimsRenamed(const pxr::HdSceneIndexBase &sender, const RenamedPrimEntries &entries) override;

  private:
    pxr::HdSceneIndexBaseRefPtr scene_;
    // All that is above anything that came.
    std::unordered_set<pxr::SdfPath, pxr::SdfPath::Hash> above_;
    // The materials that came.
    pxr::SdfPathVector materials_;
};

class Stage : public pxr::TfWeakBase {
  public:
    explicit Stage(const pxr::UsdStageRefPtr &stage);

    std::unique_ptr<Hydra> hydra() const;
    double meters_per_unit() const;
    rust::String up_axis() const;
    rust::Vec<Problem> problems() const;
    rust::Vec<PrimInfo> children(rust::Str path) const;
    Inspection inspect(rust::Str path) const;
    SourceMesh source_mesh(rust::Str path, int64_t copy, rust::Str inside) const;
    bool session_empty() const;

    Frames frames() const;
    void show_frame(double frame);
    void show_cages() { shows_cages_ = true; }
    void hand_on_changes();

    std::array<double, 16> to_world(rust::Str path) const;
    std::array<double, 16> parent_to_world(rust::Str path) const;
    rust::Vec<double> placed(rust::Str path) const;
    void set_to_parent(rust::Str path, std::array<double, 16> rows) const;
    void let_go(rust::Str path) const;
    rust::String whole(rust::Str path) const;

    // For tests only.
    void overlay(rust::Str text);
    std::unique_ptr<Stage> again() const;

  private:
    void make_hydra();
    void look_for_ids(const pxr::UsdNotice::ObjectsChanged &change, const pxr::UsdStageWeakPtr &sender);
    template <class Change> void try_on_hydra(Change change);
    pxr::UsdPrim something(rust::Str path) const;
    pxr::UsdPrim movable(rust::Str path) const;

    pxr::UsdStageRefPtr stage_;
    Loops loops_;
    pxr::UsdImagingSceneIndexRefPtr hydra_;
    pxr::TfRefPtr<Mended> mended_;
    pxr::TfRefPtr<Completed> completed_;
    std::unique_ptr<BelowMaterials> below_materials_;
    // OpenUSD has lost track of what Hydra has to know.
    bool is_lost_ = false;
    pxr::UsdTimeCode frame_;
    bool shows_cages_ = false;
    pxr::SdfLayerRefPtr overlay_;
};

std::unique_ptr<Stage> open(rust::Str path);

} // namespace n3::hydra
