#include "n3-hydra/src/stage.h"

#include <algorithm>
#include <utility>

#include <pxr/imaging/hd/retainedDataSource.h>
#include <pxr/imaging/hd/tokens.h>
#include <pxr/imaging/hdsi/velocityMotionResolvingSceneIndex.h>
#include <pxr/usd/pcp/errors.h>
#include <pxr/usd/usd/editContext.h>
#include <pxr/usd/usd/primRange.h>
#include <pxr/usd/usdGeom/metrics.h>
#include <pxr/usd/usdGeom/tokens.h>
#include <pxr/usd/usdGeom/xformCache.h>
#include <pxr/usd/usdGeom/xformable.h>
#include <pxr/usd/usdLux/lightAPI.h>
#include <pxr/usd/usdSkel/bindingAPI.h>
#include <pxr/usd/usdSkel/root.h>
#include <pxr/usd/usdSkel/skeleton.h>
#include <pxr/usdImaging/usdImaging/sceneIndexCreateArgsSchema.h>
#include <pxr/usdImaging/usdSkelImaging/extComputations.h>

#include "n3-hydra/src/ask.h"
#include "n3-hydra/src/bridge.rs.h"

using namespace pxr;

namespace n3::hydra {

BelowMaterials::BelowMaterials(const HdSceneIndexBaseRefPtr &scene) : scene_(scene) {
    scene_->AddObserver(HdSceneIndexObserverPtr(this));
}

BelowMaterials::~BelowMaterials() { scene_->RemoveObserver(HdSceneIndexObserverPtr(this)); }

bool BelowMaterials::is_something_new() {
    const auto above = std::exchange(above_, {});
    const auto materials = std::exchange(materials_, {});
    return std::any_of(above.begin(), above.end(),
                       [&](const SdfPath &path) {
                           return scene_->GetPrim(path).primType == HdPrimTypeTokens->material;
                       }) ||
           std::any_of(materials.begin(), materials.end(),
                       [&](const SdfPath &path) { return !scene_->GetChildPrimPaths(path).empty(); });
}

void BelowMaterials::PrimsAdded(const HdSceneIndexBase &, const AddedPrimEntries &entries) {
    for (const AddedPrimEntry &entry : entries) {
        if (entry.primType == HdPrimTypeTokens->material) {
            materials_.push_back(entry.primPath);
        }
        SdfPath path = entry.primPath.GetParentPath();
        while (!path.IsEmpty() && above_.insert(path).second) {
            path = path.GetParentPath();
        }
    }
}

void BelowMaterials::PrimsRemoved(const HdSceneIndexBase &, const RemovedPrimEntries &) {}

void BelowMaterials::PrimsDirtied(const HdSceneIndexBase &, const DirtiedPrimEntries &) {}

void BelowMaterials::PrimsRenamed(const HdSceneIndexBase &sender, const RenamedPrimEntries &entries) {
    ConvertPrimsRenamedToRemovedAndAdded(sender, entries, this);
}

Stage::Stage(const UsdStageRefPtr &stage) : stage_(stage), loops_(stage), frame_(stage->GetStartTimeCode()) {
    TfNotice::Register(TfCreateWeakPtr(this), &Stage::look_for_ids, UsdStageWeakPtr(stage_));
    make_hydra();
}

void Stage::make_hydra() {
    const auto arguments = HdRetainedContainerDataSource::New(
        UsdImagingSceneIndexCreateArgsSchema::GetSchemaToken(),
        UsdImagingSceneIndexCreateArgsSchema::Builder()
            .SetStage(HdRetainedTypedSampledDataSource<UsdStageRefPtr>::New(stage_))
            .SetAddDrawModeSceneIndex(HdRetainedTypedSampledDataSource<bool>::New(true))
            .Build());
    UsdImagingSceneIndex::SceneIndexAppendCallbacks between;
    between.overridesSceneIndexCallback = [&](const HdSceneIndexBaseRefPtr &scene,
                                              const HdContainerDataSourceHandle &) {
        mended_ = TfCreateRefPtr(new Mended(scene, stage_));
        completed_ = TfCreateRefPtr(new Completed(mended_, stage_));
        completed_->set_frame(frame_);
        // OpenUSD knows how far things get by their `velocities` between two samples, but does not
        // use it by itself.
        return HdsiVelocityMotionResolvingSceneIndex::New(completed_);
    };
    hydra_ = UsdImagingSceneIndex::New(arguments, between);
    // Hydra itself would start at frame 0.
    hydra_->SetTime(frame_);
    below_materials_ = std::make_unique<BelowMaterials>(hydra_);
    is_lost_ = false;
}

// OpenUSD throws when it still asks for something that is gone. What it says about the scene after
// that is worth nothing.
template <class Change> void Stage::try_on_hydra(Change change) {
    try {
        change();
    } catch (const std::exception &) {
        is_lost_ = true;
    }
}

std::unique_ptr<Hydra> Stage::hydra() const { return std::make_unique<Hydra>(hydra_, shows_cages_); }

double Stage::meters_per_unit() const { return UsdGeomGetStageMetersPerUnit(stage_); }

rust::String Stage::up_axis() const { return Text(UsdGeomGetStageUpAxis(stage_).GetString()); }

rust::Vec<Problem> Stage::problems() const {
    rust::Vec<Problem> out;
    for (const PcpErrorBasePtr &error : stage_->GetCompositionErrors()) {
        out.push_back({Text(error->rootSite.path), Text(error->ToString())});
    }
    return out;
}

// Which copies are hidden or switched off goes by their numbers, but Hydra never hears that
// those are others now.
void Stage::look_for_ids(const UsdNotice::ObjectsChanged &change, const UsdStageWeakPtr &) {
    const auto is_about_ids = [](const SdfPath &path) { return path.GetNameToken() == UsdGeomTokens->ids; };
    for (const auto &paths : {change.GetChangedInfoOnlyPaths(), change.GetResyncedPaths()}) {
        is_lost_ |= std::any_of(paths.begin(), paths.end(), is_about_ids);
    }
}

Frames Stage::frames() const {
    const double a_second = stage_->GetTimeCodesPerSecond();
    // USD would say 24 where the file says nothing.
    const bool counts_pictures = stage_->HasAuthoredMetadata(SdfFieldKeys->FramesPerSecond);
    return {stage_->GetStartTimeCode(), stage_->GetEndTimeCode(), a_second,
            counts_pictures ? stage_->GetFramesPerSecond() : a_second};
}

void Stage::show_frame(double frame) {
    frame_ = UsdTimeCode(frame);
    completed_->set_frame(frame_);
    try_on_hydra([&] {
        hydra_->SetTime(frame_);
        mended_->say_the_rest_of_a_frame();
    });
}

void Stage::hand_on_changes() {
    try_on_hydra([&] {
        is_lost_ |= loops_.is_in_the_way();
        if (!is_lost_) {
            hydra_->ApplyPendingUpdates();
            mended_->say_the_rest();
            is_lost_ = below_materials_->is_something_new();
        }
    });
    if (is_lost_) {
        make_hydra();
    }
}

UsdPrim Stage::something(rust::Str path) const {
    std::string problem;
    const UsdPrim prim = SdfPath::IsValidPathString(std::string(path), &problem)
                             ? stage_->GetPrimAtPath(PathOf(path))
                             : UsdPrim();
    if (!prim) {
        throw std::runtime_error("the file has nothing there");
    }
    return prim;
}

std::array<double, 16> Stage::to_world(rust::Str path) const {
    return OrThrow([&] { return Rows(UsdGeomXformCache(frame_).GetLocalToWorldTransform(something(path))); });
}

// All that is in an instance is shared with other copies. And what bones move stands where they want it,
// wherever it is put itself.
static UsdPrim Whole(UsdPrim prim) {
    if (UsdSkelBindingAPI(prim).GetInheritedSkeleton()) {
        if (const UsdSkelRoot figure = UsdSkelRoot::Find(prim)) {
            prim = figure.GetPrim();
        }
    }
    while (prim.IsInstanceProxy()) {
        prim = prim.GetParent();
    }
    return prim;
}

UsdPrim Stage::movable(rust::Str path) const {
    const UsdPrim prim = something(path);
    if (const UsdPrim whole = Whole(prim); whole != prim) {
        throw std::runtime_error("it is part of " + whole.GetPath().GetString() +
                                 ", which only moves as a whole");
    }
    if (!prim.IsA<UsdGeomXformable>()) {
        const std::string kind = prim.GetTypeName().GetString();
        throw std::runtime_error("it is " + (kind.empty() ? "only a group" : "a `" + kind + "`") +
                                 ", which has no place of its own");
    }
    return prim;
}

std::array<double, 16> Stage::parent_to_world(rust::Str path) const {
    return OrThrow([&] { return Rows(UsdGeomXformCache(frame_).GetParentToWorldTransform(movable(path))); });
}

// The step to its parent of what was put somewhere. It has a name of our own, so whatever the file has stays
// as it is and is only skipped.
static const TfToken &Ours() {
    static const TfToken ours("n3");
    return ours;
}

static const TfToken &OurStep() {
    static const TfToken name = UsdGeomXformOp::GetOpName(UsdGeomXformOp::TypeTransform, Ours());
    return name;
}

rust::Vec<double> Stage::placed(rust::Str path) const {
    rust::Vec<double> out;
    GfMatrix4d matrix;
    const SdfPath step = PathOf(path).AppendProperty(OurStep());
    if (stage_->GetSessionLayer()->HasField(step, SdfFieldKeys->Default, &matrix)) {
        std::copy_n(matrix.data(), 16, std::back_inserter(out));
    }
    return out;
}

void Stage::set_to_parent(rust::Str path, std::array<double, 16> rows) const {
    GfMatrix4d matrix;
    std::copy(rows.begin(), rows.end(), matrix.data());
    const bool done = OrThrow([&] {
        const UsdEditContext only_in_memory(stage_, stage_->GetSessionLayer());
        const UsdPrim prim = movable(path);
        const UsdGeomXformable thing(prim);
        bool skips_parent = false;
        const auto steps = thing.GetOrderedXformOps(&skips_parent);
        const bool known = !skips_parent && steps.size() == 1 && steps[0].GetOpName() == OurStep();
        const UsdAttribute before = prim.GetAttribute(OurStep());
        const UsdGeomXformOp step =
            before ? UsdGeomXformOp(before) : thing.AddTransformOp(UsdGeomXformOp::PrecisionDouble, Ours());
        // While somebody drags it, this is all that changes.
        return step.Set(matrix) && (known || thing.SetXformOpOrder({step}));
    });
    if (!done) {
        throw std::runtime_error("OpenUSD does not say why");
    }
}

void Stage::let_go(rust::Str path) const {
    OrThrow([&] {
        const UsdEditContext only_in_memory(stage_, stage_->GetSessionLayer());
        UsdPrim prim = something(path);
        // First what names the step, or it would name something that is not there.
        prim.RemoveProperty(UsdGeomTokens->xformOpOrder);
        return prim.RemoveProperty(OurStep());
    });
}

rust::String Stage::whole(rust::Str path) const { return Text(Whole(something(path)).GetPath()); }

rust::Vec<rust::String> Stage::lights() const {
    rust::Vec<rust::String> out;
    for (const UsdPrim &prim : UsdPrimRange::Stage(stage_, UsdTraverseInstanceProxies())) {
        if (prim.HasAPI<UsdLuxLightAPI>()) {
            out.push_back(Text(prim.GetPath()));
        }
    }
    return out;
}

void Stage::overlay(rust::Str text) {
    OrThrow([&] {
        if (!overlay_) {
            overlay_ = SdfLayer::CreateAnonymous(".usda");
            stage_->GetSessionLayer()->InsertSubLayerPath(overlay_->GetIdentifier());
        }
        return overlay_->ImportFromString(std::string(text));
    });
}

std::unique_ptr<Stage> Stage::again() const {
    return OrThrow([&] {
        auto stage = std::make_unique<Stage>(UsdStage::Open(stage_->GetRootLayer(), stage_->GetSessionLayer()));
        stage->show_frame(frame_.GetValue());
        stage->shows_cages_ = shows_cages_;
        return stage;
    });
}

// Bones also move the normals that a file has, but OpenUSD forgets them unless it is asked not to. That is a
// setting, and it reads those from the environment while it is loaded, before any line of ours. What it has
// read is kept here.
static void MoveNormals() {
    static bool &moves = const_cast<bool &>(TfGetEnvSetting(USDSKELIMAGING_ENABLE_NORMAL_COMPUTATIONS)) = true;
    (void)moves;
}

std::unique_ptr<Stage> open(rust::Str path) {
    MoveNormals();
    return OrThrow([&]() -> std::unique_ptr<Stage> {
        const UsdStageRefPtr stage = UsdStage::Open(std::string(path));
        if (!stage) {
            // OpenUSD has posted an error, which becomes an exception on the way out.
            return nullptr;
        }
        // Files that somebody still has open are not read again, although they could be different
        // by now.
        stage->Reload();
        return std::make_unique<Stage>(stage);
    });
}

} // namespace n3::hydra
