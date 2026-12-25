#include "n3-hydra/src/completed.h"

#include <algorithm>
#include <vector>

#include <pxr/imaging/hd/instancerTopologySchema.h>
#include <pxr/imaging/hd/overlayContainerDataSource.h>
#include <pxr/imaging/hd/primvarsSchema.h>
#include <pxr/imaging/hd/retainedDataSource.h>
#include <pxr/imaging/hd/sceneIndexPrimView.h>
#include <pxr/imaging/hd/tokens.h>
#include <pxr/usd/usd/prim.h>
#include <pxr/usd/usdGeom/gprim.h>
#include <pxr/usd/usdGeom/pointInstancer.h>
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
        for (const TfToken &name : above.GetPrimvarNames()) {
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

// Which copies an instancer makes: what OpenUSD says, or what we say when it must not be asked. This
// must not hold on to the scene either.
class Copies : public HdContainerDataSource {
  public:
    HD_DECLARE_DATASOURCE(Copies);

    TfTokenVector GetNames() override { return topology_->GetNames(); }

    HdDataSourceBaseHandle Get(const TfToken &name) override {
        const HdDataSourceBaseHandle ours = scene_ ? scene_->own_lists(path_, name) : nullptr;
        return ours ? ours : topology_->Get(name);
    }

  private:
    Copies(const HdContainerDataSourceHandle &topology, const TfWeakPtr<const Completed> &scene, const SdfPath &path)
        : topology_(topology), scene_(scene), path_(path) {}

    HdContainerDataSourceHandle topology_;
    TfWeakPtr<const Completed> scene_;
    SdfPath path_;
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
    if (prim.primType == HdPrimTypeTokens->instancer) {
        prim.dataSource = with_own_lists(path, prim.dataSource);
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

HdContainerDataSourceHandle Completed::with_own_lists(const SdfPath &path,
                                                      const HdContainerDataSourceHandle &instancer) const {
    const auto lists = HdInstancerTopologySchema::GetFromParent(instancer).GetContainer();
    if (!lists) {
        return instancer;
    }
    const auto copies = Copies::New(lists, TfCreateWeakPtr(this), path);
    if (switches_copies_off(path)) {
        // OpenUSD only tells that something is animated after somebody has looked at it.
        copies->Get(HdInstancerTopologySchemaTokens->instanceIndices);
    }
    const auto ours = HdRetainedContainerDataSource::New(HdInstancerTopologySchema::GetSchemaToken(), copies);
    return HdOverlayContainerDataSource::New(ours, instancer);
}

// OpenUSD believes everything that these lists say. For a negative number in `protoIndices` it writes
// in front of a list, and a very large one takes all memory. And when some copies are switched off, but
// there are fewer `ids` than copies, it reads on behind their end and finds whatever lies there. Here a
// copy of nothing is none, and one without a number cannot be switched off.
HdDataSourceBaseHandle Completed::own_lists(const SdfPath &path, const TfToken &name) const {
    const bool wants_prototypes = name == HdInstancerTopologySchemaTokens->prototypes;
    const UsdGeomPointInstancer instancer(stage_->GetPrimAtPath(path));
    if (!instancer || (!wants_prototypes && name != HdInstancerTopologySchemaTokens->instanceIndices)) {
        return nullptr;
    }
    SdfPathVector prototypes;
    VtIntArray which;
    VtInt64Array ids;
    instancer.GetPrototypesRel().GetForwardedTargets(&prototypes);
    instancer.GetProtoIndicesAttr().Get(&which, frame_);
    instancer.GetIdsAttr().Get(&ids, frame_);
    const auto is_one = [&](int number) { return number >= 0 && size_t(number) < prototypes.size(); };
    const bool lacks_ids = !ids.empty() && ids.size() < which.size() && switches_copies_off(path);
    if (!lacks_ids && std::all_of(which.cbegin(), which.cend(), is_one)) {
        return nullptr;
    }
    if (wants_prototypes) {
        const VtArray<SdfPath> all(prototypes.begin(), prototypes.end());
        return HdRetainedTypedSampledDataSource<VtArray<SdfPath>>::New(all);
    }
    std::vector<VtIntArray> copies(prototypes.size());
    for (size_t copy = 0; copy < which.size(); ++copy) {
        if (is_one(which[copy])) {
            copies[which[copy]].push_back(copy);
        }
    }
    std::vector<HdDataSourceBaseHandle> lists;
    for (const VtIntArray &list : copies) {
        lists.push_back(HdRetainedTypedSampledDataSource<VtIntArray>::New(list));
    }
    return HdRetainedSmallVectorDataSource::New(lists.size(), lists.data());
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
