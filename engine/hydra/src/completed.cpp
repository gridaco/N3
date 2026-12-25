#include "n3-hydra/src/completed.h"

#include <vector>

#include <pxr/imaging/hd/instancerTopologySchema.h>
#include <pxr/imaging/hd/overlayContainerDataSource.h>
#include <pxr/imaging/hd/primvarsSchema.h>
#include <pxr/imaging/hd/retainedDataSource.h>
#include <pxr/imaging/hd/sceneIndexPrimView.h>
#include <pxr/imaging/hd/tokens.h>
#include <pxr/usd/usd/prim.h>
#include <pxr/usd/usdGeom/gprim.h>
#include <pxr/usd/usdGeom/tokens.h>

using namespace pxr;

namespace n3::hydra {
namespace {

bool IsOneForAll(HdPrimvarSchema primvar) {
    const auto spread = primvar.GetInterpolation();
    return spread && spread->GetTypedValue(0.0f) == HdPrimvarSchemaTokens->constant;
}

// USD hands a single value down to everything below. But where something has a value for each
// copy or corner, this ends what comes from further above. OpenUSD lets that through. A primvar
// without a value stops it, on everything that has none of its own.
//
// This must not hold on to the scene or the stage. OpenUSD throws it away on another thread, and
// a stage that closes there breaks when somebody still changes one of its files.
class Below : public HdContainerDataSource {
  public:
    HD_DECLARE_DATASOURCE(Below);

    TfTokenVector GetNames() override { return thing_->GetNames(); }

    HdDataSourceBaseHandle Get(const TfToken &name) override {
        const HdDataSourceBaseHandle own = thing_->Get(name);
        if (name != HdPrimvarsSchema::GetSchemaToken()) {
            return own;
        }
        return HdOverlayContainerDataSource::OverlayedContainerDataSources(HdContainerDataSource::Cast(own),
                                                                          what_ends_above());
    }

  private:
    Below(const HdContainerDataSourceHandle &thing, const HdContainerDataSourceHandle &above)
        : thing_(thing), above_(above) {}

    HdContainerDataSourceHandle what_ends_above() const {
        static const HdDataSourceBaseHandle no_value =
            HdPrimvarSchema::Builder()
                .SetInterpolation(HdPrimvarSchema::BuildInterpolationDataSource(HdPrimvarSchemaTokens->constant))
                .Build();
        const HdPrimvarsSchema above = HdPrimvarsSchema::GetFromParent(above_);
        std::vector<TfToken> names;
        for (const TfToken &name : {HdTokens->displayColor, HdTokens->displayOpacity}) {
            const HdPrimvarSchema primvar = above.GetPrimvar(name);
            if (primvar.IsDefined() && !IsOneForAll(primvar)) {
                names.push_back(name);
            }
        }
        if (names.empty()) {
            return nullptr;
        }
        const std::vector<HdDataSourceBaseHandle> values(names.size(), no_value);
        return HdRetainedContainerDataSource::New(names.size(), names.data(), values.data());
    }

    HdContainerDataSourceHandle thing_;
    HdContainerDataSourceHandle above_;
};

} // namespace

Completed::Completed(const HdSceneIndexBaseRefPtr &scene, const UsdStageRefPtr &stage)
    : HdSingleInputFilteringSceneIndexBase(scene), stage_(stage) {}

HdSceneIndexPrim Completed::GetPrim(const SdfPath &path) const {
    const HdSceneIndexBaseRefPtr &scene = _GetInputSceneIndex();
    HdSceneIndexPrim prim = scene->GetPrim(path);
    if (!prim.dataSource || path.IsAbsoluteRootPath()) {
        return prim;
    }
    if (prim.primType.IsEmpty() && prim.dataSource->GetNames().empty()) {
        // OpenUSD says nothing at all about shapes that it does not know, such as
        // `HermiteCurves`. They would look like a group.
        const UsdPrim shape = stage_->GetPrimAtPath(path);
        if (shape && shape.IsA<UsdGeomGprim>()) {
            prim.primType = shape.GetTypeName();
        }
    }
    if (prim.primType == HdPrimTypeTokens->instancer && switches_copies_off(path)) {
        // OpenUSD only tells that something is animated after somebody has looked at it.
        HdInstancerTopologySchema::GetFromParent(prim.dataSource).GetInstanceIndices();
    }
    const SdfPath above = path.GetParentPath();
    // The root hands nothing down. And its data holds on to the stage.
    if (!above.IsAbsoluteRootPath()) {
        prim.dataSource = Below::New(prim.dataSource, scene->GetPrim(above).dataSource);
    }
    return prim;
}

SdfPathVector Completed::GetChildPrimPaths(const SdfPath &path) const {
    return _GetInputSceneIndex()->GetChildPrimPaths(path);
}

// Whether an instancer has `inactiveIds`. OpenUSD leaves out a prototype while all its copies are
// switched off, but never says that the list of prototypes is another one now.
bool Completed::switches_copies_off(const SdfPath &path) const {
    const UsdPrim prim = stage_->GetPrimAtPath(path);
    return prim && prim.HasMetadata(UsdGeomTokens->inactiveIds);
}

// Which of the values that have changed everything below inherits. OpenUSD tells it when there is
// more to a primvar than another value, but not that a value is animated.
HdDataSourceLocatorSet Completed::handed_down(const SdfPath &path, const HdDataSourceLocatorSet &changed) const {
    HdDataSourceLocatorSet out;
    for (const HdDataSourceLocator &locator : changed.Intersection(HdPrimvarsSchema::GetDefaultLocator())) {
        if (locator.GetElementCount() > 2) {
            const auto primvars = HdPrimvarsSchema::GetFromParent(_GetInputSceneIndex()->GetPrim(path).dataSource);
            if (IsOneForAll(primvars.GetPrimvar(locator.GetElement(1)))) {
                out.insert(locator);
            }
        }
    }
    return out;
}

void Completed::_PrimsAdded(const HdSceneIndexBase &, const HdSceneIndexObserver::AddedPrimEntries &entries) {
    _SendPrimsAdded(entries);
}

void Completed::_PrimsRemoved(const HdSceneIndexBase &, const HdSceneIndexObserver::RemovedPrimEntries &entries) {
    _SendPrimsRemoved(entries);
}

void Completed::_PrimsDirtied(const HdSceneIndexBase &, const HdSceneIndexObserver::DirtiedPrimEntries &entries) {
    static const HdDataSourceLocator topology = HdInstancerTopologySchema::GetDefaultLocator();
    static const HdDataSourceLocator prototypes = topology.Append(HdInstancerTopologySchemaTokens->prototypes);
    // Which copies are switched off goes by their numbers, and OpenUSD never says that those are
    // others now. But then there are other copies as well.
    static const HdDataSourceLocatorSet copies{
        topology, HdPrimvarsSchema::GetDefaultLocator().Append(HdInstancerTokens->instanceTranslations)};
    auto all = entries;
    for (const auto &[path, changed] : entries) {
        if (changed.Intersects(copies) && switches_copies_off(path)) {
            all.emplace_back(path, prototypes);
        }
        const HdDataSourceLocatorSet down = handed_down(path, changed);
        if (!down.IsEmpty()) {
            for (const SdfPath &child : GetChildPrimPaths(path)) {
                for (const SdfPath &below : HdSceneIndexPrimView(_GetInputSceneIndex(), child)) {
                    all.emplace_back(below, down);
                }
            }
        }
    }
    _SendPrimsDirtied(all);
}

} // namespace n3::hydra
