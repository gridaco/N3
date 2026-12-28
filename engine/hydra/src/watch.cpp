#include "n3-hydra/src/watch.h"

#include <algorithm>
#include <unordered_map>
#include <unordered_set>
#include <utility>

#include <pxr/imaging/hd/basisCurvesSchema.h>
#include <pxr/imaging/hd/cameraSchema.h>
#include <pxr/imaging/hd/capsuleSchema.h>
#include <pxr/imaging/hd/collectionsSchema.h>
#include <pxr/imaging/hd/coneSchema.h>
#include <pxr/imaging/hd/cubeSchema.h>
#include <pxr/imaging/hd/cylinderSchema.h>
#include <pxr/imaging/hd/geomSubsetSchema.h>
#include <pxr/imaging/hd/instancedBySchema.h>
#include <pxr/imaging/hd/instancerTopologySchema.h>
#include <pxr/imaging/hd/lightSchema.h>
#include <pxr/imaging/hd/materialBindingsSchema.h>
#include <pxr/imaging/hd/materialSchema.h>
#include <pxr/imaging/hd/meshSchema.h>
#include <pxr/imaging/hd/planeSchema.h>
#include <pxr/imaging/hd/primOriginSchema.h>
#include <pxr/imaging/hd/primvarsSchema.h>
#include <pxr/imaging/hd/purposeSchema.h>
#include <pxr/imaging/hd/sceneGlobalsSchema.h>
#include <pxr/imaging/hd/sceneIndexPrimView.h>
#include <pxr/imaging/hd/sphereSchema.h>
#include <pxr/imaging/hd/tokens.h>
#include <pxr/imaging/hd/visibilitySchema.h>
#include <pxr/imaging/hd/xformSchema.h>
#include <pxr/usdImaging/usdImaging/usdRenderSettingsSchema.h>
#include <pxr/usdImaging/usdSkelImaging/bindingSchema.h>

#include "n3-hydra/src/ask.h"
#include "n3-hydra/src/bridge.rs.h"

using namespace pxr;

namespace n3::hydra {
namespace {

enum Topic : unsigned {
    PRIM = 1 << 0,
    SHAPE = 1 << 1,
    PRIMVARS = 1 << 2,
    TOPOLOGY = 1 << 3,
    SHOWN = 1 << 4,
    STEPS = 1 << 5,
    LIGHT = 1 << 6,
    CAMERA = 1 << 7,
    SETTINGS = 1 << 8,
    MATERIAL = 1 << 9,
    FACES = 1 << 10,
    BONES = 1 << 11,
    NEW = 1 << 12,
    // A new thing has to be asked everything.
    ALL = (1 << 13) - 1,
};

HdDataSourceLocator PrimvarAt(const TfToken &name) { return HdPrimvarsSchema::GetDefaultLocator().Append(name); }

HdDataSourceLocator TopologyAt(const TfToken &name) {
    return HdInstancerTopologySchema::GetDefaultLocator().Append(name);
}

HdDataSourceLocator CollectionAt(const TfToken &name) {
    return HdCollectionsSchema::GetDefaultLocator().Append(name);
}

// Which questions have another answer when this part of a prim is different.
unsigned TopicsOf(const HdDataSourceLocatorSet &dirty) {
    static const std::pair<Topic, HdDataSourceLocatorSet> table[] = {
        {PRIM,
         {HdXformSchema::GetDefaultLocator(), HdVisibilitySchema::GetDefaultLocator(),
          HdPurposeSchema::GetDefaultLocator(), HdMaterialBindingsSchema::GetDefaultLocator(),
          HdInstancedBySchema::GetDefaultLocator(), HdPrimOriginSchema::GetDefaultLocator(),
          HdLightSchema::GetDefaultLocator()}},
        {SHAPE,
         {HdBasisCurvesSchema::GetDefaultLocator(), HdMeshSchema::GetDefaultLocator(), HdSphereSchema::GetDefaultLocator(),
          HdCubeSchema::GetDefaultLocator(), HdCylinderSchema::GetDefaultLocator(), HdConeSchema::GetDefaultLocator(),
          HdCapsuleSchema::GetDefaultLocator(), HdPlaneSchema::GetDefaultLocator()}},
        // Any of them. When a thing's own primvars change together with one that it inherits, OpenUSD
        // only tells about its own.
        {PRIMVARS, {HdPrimvarsSchema::GetDefaultLocator()}},
        {TOPOLOGY,
         {TopologyAt(HdInstancerTopologySchemaTokens->prototypes),
          TopologyAt(HdInstancerTopologySchemaTokens->instanceIndices),
          TopologyAt(HdInstancerTopologySchemaTokens->instanceLocations)}},
        // The mask is as long as the lists of indices, and goes by the numbers that the copies have.
        // Hydra never says that those are others now, but when there are other copies, they can be.
        {SHOWN,
         {TopologyAt(HdInstancerTopologySchemaTokens->mask),
          TopologyAt(HdInstancerTopologySchemaTokens->instanceIndices),
          PrimvarAt(HdInstancerTokens->instanceTranslations)}},
        {STEPS,
         {PrimvarAt(HdInstancerTokens->instanceTranslations), PrimvarAt(HdInstancerTokens->instanceRotations),
          PrimvarAt(HdInstancerTokens->instanceScales), PrimvarAt(HdInstancerTokens->instanceTransforms)}},
        {LIGHT,
         {HdLightSchema::GetDefaultLocator(), HdMaterialSchema::GetDefaultLocator(),
          CollectionAt(HdTokens->lightLink), CollectionAt(HdTokens->shadowLink)}},
        {CAMERA, {HdCameraSchema::GetDefaultLocator()}},
        {SETTINGS,
         {UsdImagingUsdRenderSettingsSchema::GetDefaultLocator(),
          HdSceneGlobalsSchema::GetActiveRenderSettingsPrimLocator()}},
        {MATERIAL, {HdMaterialSchema::GetDefaultLocator()}},
        // When the faces of a part change, OpenUSD forgets to say of what they are.
        {FACES,
         {HdGeomSubsetSchema::GetDefaultLocator(), HdDataSourceLocator(HdGeomSubsetSchemaTokens->indices),
          HdDataSourceLocator(HdGeomSubsetSchemaTokens->type)}},
        // Another pose is none of these. That only moves the points.
        {BONES,
         {UsdSkelImagingBindingSchema::GetDefaultLocator(),
          PrimvarAt(UsdSkelImagingBindingSchemaTokens->jointIndicesPrimvar),
          PrimvarAt(UsdSkelImagingBindingSchemaTokens->jointWeightsPrimvar)}},
    };
    unsigned topics = 0;
    for (const auto &[topic, locators] : table) {
        topics |= dirty.Intersects(locators) ? topic : 0;
    }
    return topics;
}

// Whether this can give other things another material. A file can say that what is in a
// collection gets a material, and Hydra does not tell those things when the collection changes,
// comes or goes.
bool Rebinds(const HdDataSourceLocatorSet &dirty) {
    static const HdDataSourceLocator collections = HdCollectionsSchema::GetDefaultLocator();
    for (const HdDataSourceLocator &locator : dirty) {
        if (locator.HasPrefix(collections) && locator != CollectionAt(HdTokens->lightLink) &&
            locator != CollectionAt(HdTokens->shadowLink)) {
            return true;
        }
    }
    return false;
}

Change Different(const SdfPath &path, unsigned topics) {
    const auto has = [&](Topic topic) { return (topics & topic) != 0; };
    return {Text(path), has(NEW),
            Topics{has(PRIM), has(SHAPE), has(PRIMVARS), has(TOPOLOGY), has(SHOWN), has(STEPS), has(LIGHT), has(CAMERA),
                   has(SETTINGS), has(MATERIAL), has(FACES), has(BONES)}};
}

// Knows what is part of a scene. When something becomes a material, OpenUSD says that everything
// below it is new, but the scene does not have it any more.
class Family {
  public:
    explicit Family(const HdSceneIndexBase &scene) : scene_(scene) {}

    bool has(const SdfPath &path) {
        if (path.IsAbsoluteRootPath()) {
            return true;
        }
        const SdfPath parent = path.GetParentPath();
        const auto [known, is_first] = children_.try_emplace(parent);
        Paths &children = known->second;
        if (is_first && has(parent)) {
            const SdfPathVector all = scene_.GetChildPrimPaths(parent);
            children.insert(all.begin(), all.end());
        }
        return children.count(path) > 0;
    }

  private:
    using Paths = std::unordered_set<SdfPath, SdfPath::Hash>;

    const HdSceneIndexBase &scene_;
    std::unordered_map<SdfPath, Paths, SdfPath::Hash> children_;
};

} // namespace

Watch::Watch(const HdSceneIndexBaseRefPtr &scene) : scene_(scene) {
    scene_->AddObserver(HdSceneIndexObserverPtr(this));
}

Watch::~Watch() { scene_->RemoveObserver(HdSceneIndexObserverPtr(this)); }

Changes Watch::changes() {
    Changes out;
    // One thing that is wrong must not stop the others.
    TfErrorMark errors;
    asked_ ? since_last_time(out) : everything(out);
    asked_ = true;
    out.complaints = Text(Complaints(errors));
    return out;
}

void Watch::everything(Changes &out) {
    for (const SdfPath &path : HdSceneIndexPrimView(scene_)) {
        look_for_collections(path);
        out.changed.push_back(Different(path, ALL));
    }
    rebound_ = false;
}

void Watch::look_for_collections(const SdfPath &path) {
    const auto collections = HdCollectionsSchema::GetFromParent(scene_->GetPrim(path).dataSource);
    HdDataSourceLocatorSet all;
    for (const TfToken &name : collections.GetCollectionNames()) {
        all.insert(CollectionAt(name));
    }
    if (Rebinds(all)) {
        collects_[path] = rebound_ = true;
    }
}

void Watch::forget_collections(const SdfPath &path) {
    const auto [from, to] = collects_.FindSubtreeRange(path);
    rebound_ |= std::any_of(from, to, [](const auto &entry) { return entry.second; });
    collects_.erase(path);
}

void Watch::since_last_time(Changes &out) {
    for (const SdfPath &path : gone_) {
        forget_collections(path);
    }
    for (const auto &[path, topics] : changed_) {
        if (topics & NEW) {
            look_for_collections(path);
        }
    }
    if (rebound_) {
        rebound_ = false;
        for (const SdfPath &path : HdSceneIndexPrimView(scene_)) {
            changed_[path] |= PRIM;
        }
    }
    for (const SdfPath &path : gone_) {
        out.gone.push_back(Text(path));
    }
    gone_.clear();
    // From the top down.
    Family family(*scene_);
    for (auto change = changed_.begin(); change != changed_.end();) {
        const auto &[path, topics] = *change;
        if ((topics & NEW) && !family.has(path)) {
            out.gone.push_back(Text(path));
            change = change.GetNextSubtree();
            continue;
        }
        // The table also has everything above a change.
        if (topics != 0) {
            out.changed.push_back(Different(path, topics));
        }
        ++change;
    }
    changed_.clear();
}

void Watch::PrimsAdded(const HdSceneIndexBase &, const AddedPrimEntries &entries) {
    for (const AddedPrimEntry &entry : entries) {
        if (asked_) {
            changed_[entry.primPath] = ALL;
        }
    }
}

void Watch::PrimsRemoved(const HdSceneIndexBase &, const RemovedPrimEntries &entries) {
    for (const RemovedPrimEntry &entry : entries) {
        if (asked_) {
            // What changed there before does not matter any more. What comes there now is new.
            changed_.erase(entry.primPath);
            gone_.push_back(entry.primPath);
        }
    }
}

void Watch::PrimsDirtied(const HdSceneIndexBase &, const DirtiedPrimEntries &entries) {
    for (const DirtiedPrimEntry &entry : entries) {
        if (asked_) {
            changed_[entry.primPath] |= TopicsOf(entry.dirtyLocators);
            rebound_ |= Rebinds(entry.dirtyLocators);
        }
    }
}

void Watch::PrimsRenamed(const HdSceneIndexBase &sender, const RenamedPrimEntries &entries) {
    ConvertPrimsRenamedToRemovedAndAdded(sender, entries, this);
}

} // namespace n3::hydra
