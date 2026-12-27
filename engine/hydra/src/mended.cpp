#include "n3-hydra/src/mended.h"

#include <algorithm>
#include <functional>
#include <utility>
#include <vector>

#include <pxr/imaging/hd/geomSubsetSchema.h>
#include <pxr/imaging/hd/lazyContainerDataSource.h>
#include <pxr/imaging/hd/materialNetworkSchema.h>
#include <pxr/imaging/hd/materialNodeParameterSchema.h>
#include <pxr/imaging/hd/materialNodeSchema.h>
#include <pxr/imaging/hd/materialSchema.h>
#include <pxr/imaging/hd/overlayContainerDataSource.h>
#include <pxr/imaging/hd/primvarsSchema.h>
#include <pxr/imaging/hd/retainedDataSource.h>
#include <pxr/imaging/hd/sceneIndexPrimView.h>
#include <pxr/imaging/hd/systemMessages.h>
#include <pxr/imaging/hd/tokens.h>
#include <pxr/usd/usd/tokens.h>
#include <pxr/usd/usdGeom/subset.h>
#include <pxr/usd/usdShade/nodeGraph.h>
#include <pxr/usd/usdShade/shader.h>
#include <pxr/usdImaging/usdSkelImaging/animationSchema.h>
#include <pxr/usdImaging/usdSkelImaging/blendShapeSchema.h>
#include <pxr/usdImaging/usdSkelImaging/tokens.h>

#include "n3-hydra/src/around.h"
#include "n3-hydra/src/ask.h"

using namespace pxr;

namespace n3::hydra {
namespace {

// No mesh has as many points.
constexpr int MOST_POINTS = 1 << 26;

// Others keep these objects while the file changes, so they look everything up for every question.
// They must not keep the scene or the stage alive. OpenUSD throws them away on another thread, and a
// stage that closes there breaks when somebody still changes one of its files.

// A part of a mesh.
class Part : public HdContainerDataSource {
  public:
    HD_DECLARE_DATASOURCE(Part);

    TfTokenVector GetNames() override {
        const HdContainerDataSourceHandle now = look();
        return now ? now->GetNames() : TfTokenVector();
    }

    HdDataSourceBaseHandle Get(const TfToken &name) override {
        if (mended_ && name == HdGeomSubsetSchema::GetSchemaToken()) {
            mended_->looks_at_part(path_);
        }
        const HdContainerDataSourceHandle now = look();
        return now ? now->Get(name) : nullptr;
    }

  private:
    Part(const HdSceneIndexBasePtr &scene, const TfWeakPtr<const Mended> &mended, const SdfPath &path)
        : scene_(scene), mended_(mended), path_(path) {}

    HdContainerDataSourceHandle look() const { return scene_ ? scene_->GetPrim(path_).dataSource : nullptr; }

    HdSceneIndexBasePtr scene_;
    TfWeakPtr<const Mended> mended_;
    SdfPath path_;
};

// Things with names, which can hold others of their kind.
class Tree {
  public:
    void add(const TfToken &name, const HdDataSourceBaseHandle &what) {
        names_.push_back(name);
        all_.push_back(what);
    }

    bool is_empty() const { return names_.empty(); }

    HdContainerDataSourceHandle container() const {
        return HdRetainedContainerDataSource::New(names_.size(), names_.data(), all_.data());
    }

  private:
    TfTokenVector names_;
    std::vector<HdDataSourceBaseHandle> all_;
};

// The color spaces that the textures of a material name themselves, at their place in Hydra.
HdContainerDataSourceHandle ColorSpacesOf(const HdMaterialSchema &material, const UsdStageWeakPtr &stage,
                                          const SdfPath &path) {
    static const TfToken name_in_file("sourceColorSpace");
    if (!stage) {
        return nullptr;
    }
    Tree networks;
    for (const TfToken &renderers : material.GetRenderContexts()) {
        if (renderers == HdMaterialSchemaTokens->all) {
            continue; // nobody asks for these
        }
        Tree nodes;
        for (const TfToken &node : material.GetMaterialNetwork(renderers).GetNodes().GetNames()) {
            const UsdShadeShader shader(stage->GetPrimAtPath(SdfPath(node).MakeAbsolutePath(path)));
            const UsdShadeInput input = shader ? shader.GetInput(name_in_file) : UsdShadeInput();
            if (!input) {
                continue;
            }
            TfToken space;
            for (const UsdAttribute &source : input.GetValueProducingAttributes()) {
                if (source.Get(&space)) {
                    break;
                }
            }
            if (space.IsEmpty()) {
                continue;
            }
            const auto value = HdRetainedTypedSampledDataSource<TfToken>::New(space);
            const auto parameter = HdMaterialNodeParameterSchema::Builder().SetValue(value).Build();
            nodes.add(node, HdMaterialNodeSchema::Builder()
                                .SetParameters(HdRetainedContainerDataSource::New(name_in_file, parameter))
                                .Build());
        }
        if (!nodes.is_empty()) {
            networks.add(renderers, HdMaterialNetworkSchema::Builder().SetNodes(nodes.container()).Build());
        }
    }
    return networks.container();
}

// A material together with the color spaces of its textures.
class Material : public HdContainerDataSource {
  public:
    HD_DECLARE_DATASOURCE(Material);

    TfTokenVector GetNames() override { return prim_->GetNames(); }

    HdDataSourceBaseHandle Get(const TfToken &name) override {
        const HdDataSourceBaseHandle found = prim_->Get(name);
        const auto material = HdContainerDataSource::Cast(found);
        if (name != HdMaterialSchema::GetSchemaToken() || !material) {
            return found;
        }
        const auto spaces = HdLazyContainerDataSource::New([material, stage = stage_, path = path_] {
            return ColorSpacesOf(HdMaterialSchema(material), stage, path);
        });
        return HdOverlayContainerDataSource::New(spaces, material);
    }

  private:
    Material(const HdContainerDataSourceHandle &prim, const UsdStageWeakPtr &stage, const SdfPath &path)
        : prim_(prim), stage_(stage), path_(path) {}

    HdContainerDataSourceHandle prim_;
    UsdStageWeakPtr stage_;
    SdfPath path_;
};

// A list as the file has it, but with changes.
template <class List> class Changed : public HdTypedSampledDataSource<List> {
  public:
    HD_DECLARE_DATASOURCE(Changed<List>);

    using Time = HdSampledDataSource::Time;
    using LookUp = std::function<typename HdTypedSampledDataSource<List>::Handle()>;
    using Change = std::function<void(List &, Time)>;

    VtValue GetValue(const Time time) override { return VtValue(GetTypedValue(time)); }

    List GetTypedValue(const Time time) override {
        List list = ValueOr(look_up_(), List(), time);
        change_(list, time);
        return list;
    }

    bool GetContributingSampleTimesForInterval(const Time start, const Time end, std::vector<Time> *times) override {
        const auto now = look_up_();
        return now && now->GetContributingSampleTimesForInterval(start, end, times);
    }

  private:
    Changed(const LookUp &look_up, const Change &change) : look_up_(look_up), change_(change) {}

    LookUp look_up_;
    Change change_;
};

HdContainerDataSourceHandle With(const TfToken &name, const HdContainerDataSourceHandle &ours,
                                 const HdContainerDataSourceHandle &prim) {
    return HdOverlayContainerDataSource::New(HdRetainedContainerDataSource::New(name, ours), prim);
}

// An animation that has at least as many names of blend shapes as weights for them. Those that the file does
// not have are empty.
HdContainerDataSourceHandle WithNames(const HdContainerDataSourceHandle &prim) {
    const auto animation = UsdSkelImagingAnimationSchema::GetFromParent(prim);
    const auto fill_up = [=](VtTokenArray &names, float time) {
        const auto weights = ValueOr(animation.GetBlendShapeWeights(), VtFloatArray(), time);
        names.resize(std::max(names.size(), weights.size()));
    };
    const auto names = Changed<VtTokenArray>::New([=] { return animation.GetBlendShapes(); }, fill_up);
    return With(UsdSkelImagingAnimationSchema::GetSchemaToken(),
                UsdSkelImagingAnimationSchema::Builder().SetBlendShapes(names).Build(), prim);
}

// A blend shape that moves no point with a number that is far too large.
HdContainerDataSourceHandle WithoutFarPoints(const HdContainerDataSourceHandle &prim) {
    const auto shape = UsdSkelImagingBlendShapeSchema::GetFromParent(prim);
    const auto leave_out = [](VtIntArray &points, float) {
        const auto is_far = [](int point) { return point >= MOST_POINTS; };
        if (std::any_of(points.cbegin(), points.cend(), is_far)) {
            std::replace_if(points.begin(), points.end(), is_far, -1); // OpenUSD skips these
        }
    };
    const auto near = Changed<VtIntArray>::New([=] { return shape.GetPointIndices(); }, leave_out);
    return With(UsdSkelImagingBlendShapeSchema::GetSchemaToken(),
                UsdSkelImagingBlendShapeSchema::Builder().SetPointIndices(near).Build(), prim);
}

} // namespace

Mended::Mended(const HdSceneIndexBaseRefPtr &scene, const UsdStageRefPtr &stage)
    : HdSingleInputFilteringSceneIndexBase(scene), stage_(stage) {
    key_ = TfNotice::Register(TfCreateWeakPtr(this), &Mended::note, UsdStagePtr(stage));
}

Mended::~Mended() { TfNotice::Revoke(key_); }

void Mended::note(const UsdNotice::ObjectsChanged &notice) {
    const auto look = [&](const UsdNotice::ObjectsChanged::PathRange &paths, std::set<SdfPath> &things) {
        for (const SdfPath &path : paths) {
            things.insert(path.GetPrimPath());
            if (path.GetNameToken() == UsdTokens->colorSpaceName) {
                recolored_.insert(path.GetPrimPath());
            }
        }
    };
    look(notice.GetResyncedPaths(), come_or_gone_);
    look(notice.GetChangedInfoOnlyPaths(), changed_);
}

void Mended::say_the_rest() {
    const HdSceneIndexBaseRefPtr &scene = _GetInputSceneIndex();
    Observer::DirtiedPrimEntries entries;
    Observer::AddedPrimEntries bones;
    std::set<SdfPath> materials;
    const auto read_material_again = [&](const UsdPrim &prim) {
        for (const UsdShadeMaterial &material : MaterialsAround(prim)) {
            materials.insert(material.GetPath());
        }
    };
    // Whatever these move is read again when they come again.
    const auto read_bones_again = [&](const SdfPath &path) {
        const TfToken kind = scene->GetPrim(path).primType;
        if (kind == UsdSkelImagingPrimTypeTokens->skeleton || kind == UsdSkelImagingPrimTypeTokens->skelAnimation ||
            kind == UsdSkelImagingPrimTypeTokens->skelBlendShape) {
            bones.push_back({path, kind});
        }
    };
    for (const SdfPath &path : std::exchange(recolored_, {})) {
        if (const UsdPrim prim = stage_->GetPrimAtPath(path)) {
            // Hydra also describes lights as materials.
            static const HdDataSourceLocatorSet colors{HdPrimvarsSchema::GetDefaultLocator(),
                                                       HdMaterialSchema::GetDefaultLocator()};
            for (const SdfPath &below : HdSceneIndexPrimView(scene, path)) {
                entries.push_back({below, colors});
            }
            read_material_again(prim);
        }
    }
    for (const SdfPath &path : std::exchange(come_or_gone_, {})) {
        // What is gone is only missed by what is above it.
        for (const SdfPath &above : path.GetAncestorsRange()) {
            if (const UsdPrim prim = stage_->GetPrimAtPath(above)) {
                read_material_again(prim);
                break;
            }
        }
        read_bones_again(path);
    }
    for (const SdfPath &path : std::exchange(changed_, {})) {
        const UsdPrim prim = stage_->GetPrimAtPath(path);
        const bool is_shader = prim && prim.IsA<UsdShadeShader>();
        const bool is_known = is_shader && prim.GetParent().IsA<UsdShadeMaterial>();
        if (!is_known && (is_shader || (prim && prim.IsA<UsdShadeNodeGraph>()))) {
            read_material_again(prim);
        }
        read_bones_again(path);
    }
    _SendPrimsAdded(bones);
    for (const SdfPath &path : materials) {
        entries.push_back({path, HdMaterialSchema::GetDefaultLocator()});
    }
    if (!entries.empty()) {
        scene->SystemMessage(HdSystemMessageTokens->dropCaches, nullptr);
        _SendPrimsDirtied(entries);
    }
}

void Mended::looks_at_part(const SdfPath &path) const {
    const UsdGeomSubset part(stage_->GetPrimAtPath(path));
    if (part && part.GetIndicesAttr().ValueMightBeTimeVarying()) {
        const std::lock_guard<std::mutex> alone(lock_);
        animated_parts_.insert(path);
    }
}

void Mended::say_the_rest_of_a_frame() {
    Observer::DirtiedPrimEntries entries;
    // Whoever looks again is noted again.
    for (const SdfPath &path : std::exchange(animated_parts_, {})) {
        entries.push_back({path, HdGeomSubsetSchema::GetDefaultLocator()});
    }
    _SendPrimsDirtied(entries);
}

HdSceneIndexPrim Mended::GetPrim(const SdfPath &path) const {
    HdSceneIndexPrim prim = _GetInputSceneIndex()->GetPrim(path);
    if (prim.primType == HdPrimTypeTokens->geomSubset) {
        prim.dataSource = Part::New(_GetInputSceneIndex(), TfCreateWeakPtr(this), path);
    } else if (prim.primType == HdPrimTypeTokens->material && prim.dataSource) {
        prim.dataSource = Material::New(prim.dataSource, stage_, path);
    } else if (prim.primType == UsdSkelImagingPrimTypeTokens->skelAnimation && prim.dataSource) {
        prim.dataSource = WithNames(prim.dataSource);
    } else if (prim.primType == UsdSkelImagingPrimTypeTokens->skelBlendShape && prim.dataSource) {
        prim.dataSource = WithoutFarPoints(prim.dataSource);
    }
    return prim;
}

SdfPathVector Mended::GetChildPrimPaths(const SdfPath &path) const {
    return _GetInputSceneIndex()->GetChildPrimPaths(path);
}

void Mended::_PrimsAdded(const HdSceneIndexBase &, const Observer::AddedPrimEntries &entries) {
    _SendPrimsAdded(entries);
}

void Mended::_PrimsRemoved(const HdSceneIndexBase &, const Observer::RemovedPrimEntries &entries) {
    _SendPrimsRemoved(entries);
}

void Mended::_PrimsDirtied(const HdSceneIndexBase &, const Observer::DirtiedPrimEntries &entries) {
    _SendPrimsDirtied(entries);
}

} // namespace n3::hydra
